// .codaplugin 插件生命周期管理、安装校验、插件源订阅与能力统一调用器。
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { URL } from 'node:url';
import { parseSemverSegments, SourceError, validatePluginManifest } from '@coda-omni/core';
import type {
  InstalledPluginRecord,
  PluginEnableMode,
  PluginLogEntry,
  PluginRepoFeed,
} from '@coda-omni/core';
import { fetchWithSafeRedirects, isLoopbackUrl, isSafeExternalUrl } from '../http/requestUtils.js';
import { extractZipBuffer } from '../installer/zip.js';
import { isNewerSemver } from '../installer/pluginVersion.js';
import {
  deriveFallbackDownloadUrls,
  isValidSha256Hex,
  parsePluginRepoFeed,
} from '../installer/pluginCatalog.js';
import { activatePluginInSandbox, type RegisteredSourceRuntime } from './sandboxBuilder.js';
import { PluginInstallJournal, isPluginMode, readRegistry, writeRegistry, type PluginMetadataFile } from './pluginInstallJournal.js';
import { type InvocationGuard, PluginShutdownCoordinator } from './pluginShutdown.js';
export { deriveFallbackDownloadUrls, isValidSha256Hex };

const DEFAULT_CALL_TIMEOUT_MS = 20_000;

export class PluginHostManager {
  private readonly dataDir: string;
  private readonly pluginsDir: string;
  private readonly storageDir: string;
  private readonly secretsDir: string;
  private readonly cookiesDir: string;
  private readonly metaPath: string;

  private meta: PluginMetadataFile = { plugins: [], repos: [] };
  private registryError?: string;
  private records = new Map<string, InstalledPluginRecord>();
  private sources = new Map<string, RegisteredSourceRuntime>();
  private readonly shutdown = new PluginShutdownCoordinator();
  private lifecycleLocks = new Map<string, Promise<void>>();
  private logs: PluginLogEntry[] = [];
  private readonly allowLoopbackCatalog: boolean;
  private unloadTimeoutMs = 4_000;
  public onBeforeSwapForTest?: (pluginId: string) => void;

  public setUnloadTimeoutForTest(ms: number): void {
    this.unloadTimeoutMs = Math.max(10, Math.trunc(ms));
  }

  /** 按 pluginId 串行化安装提交、启停、卸载与旧实例 cleanup，消除并发 TOCTOU 竞态。 */
  private async withPluginLock<T>(pluginId: string, fn: () => Promise<T>): Promise<T> {
    const prev = this.lifecycleLocks.get(pluginId) ?? Promise.resolve();
    let release!: () => void;
    const next = new Promise<void>((resolve) => {
      release = resolve;
    });
    const tail = prev.then(() => next, () => next);
    this.lifecycleLocks.set(pluginId, tail);
    await prev.catch(() => undefined);
    try {
      this.ensureRegistryReady();
      if (new PluginInstallJournal(this.pluginsDir, pluginId).exists()) throw new Error('插件待恢复，请重启后重试');
      return await fn();
    } finally {
      release();
      if (this.lifecycleLocks.get(pluginId) === tail) {
        this.lifecycleLocks.delete(pluginId);
      }
    }
  }

  constructor(dataDir: string, options: { allowLoopbackCatalog?: boolean } = {}) {
    this.allowLoopbackCatalog = Boolean(options.allowLoopbackCatalog);
    this.dataDir = dataDir;
    this.pluginsDir = path.join(dataDir, 'plugins');
    this.storageDir = path.join(dataDir, 'plugin-storage');
    this.secretsDir = path.join(dataDir, 'plugin-secrets');
    this.cookiesDir = path.join(dataDir, 'plugin-cookies');
    this.metaPath = path.join(dataDir, 'plugins-registry.json');

    for (const dir of [this.dataDir, this.pluginsDir, this.storageDir, this.secretsDir, this.cookiesDir]) {
      fs.mkdirSync(dir, { recursive: true });
    }
    this.loadRegistry();
  }

  private addLog(pluginId: string, level: PluginLogEntry['level'], args: unknown[]): void {
    const message = args.map((a) => (typeof a === 'string' ? a : JSON.stringify(a))).join(' ');
    this.logs.unshift({ timestamp: Date.now(), pluginId, level, message });
    if (this.logs.length > 300) this.logs.length = 300;
  }

  public getLogs(pluginId?: string): PluginLogEntry[] {
    return pluginId ? this.logs.filter((l) => l.pluginId === pluginId) : [...this.logs];
  }

  private loadRegistry(): void {
    try {
      // 完整读取并校验后再恢复目录，绝不拿空表覆盖其他插件或仓库。
      const snapshot = readRegistry(this.metaPath);
      for (const journal of PluginInstallJournal.pending(this.pluginsDir)) {
        journal.restore(snapshot);
        writeRegistry(this.metaPath, snapshot);
        journal.finish();
      }
      this.meta = snapshot;
      this.registryError = undefined;
    } catch (err) {
      this.registryError = '插件注册表只读，恢复暂停: ' + String(err);
      this.addLog('system', 'error', [this.registryError]);
    }
  }

  private ensureRegistryReady(): void {
    if (this.registryError) throw new Error(this.registryError);
  }

  private saveRegistry(): void {
    this.ensureRegistryReady();
    writeRegistry(this.metaPath, this.meta);
  }

  /** 启动时加载已安装插件及环境变量指定的本机开发插件目录 */
  public async initialize(): Promise<void> {
    if (this.registryError) this.loadRegistry();
    if (this.registryError) return;
    for (const entry of this.meta.plugins) {
      if (!fs.existsSync(entry.directory)) continue;
      await this.loadPluginFromEntry(entry);
    }
    const devDir = process.env.CODA_PLUGIN_DEV_DIR;
    if (devDir && fs.existsSync(devDir)) {
      await this.scanAndLoadDevDir(devDir);
    }
  }

  private async scanAndLoadDevDir(dir: string): Promise<void> {
    if (fs.existsSync(path.join(dir, 'plugin.json'))) {
      await this.installFromDirectory(dir, true);
      return;
    }
    for (const item of fs.readdirSync(dir, { withFileTypes: true })) {
      if (!item.isDirectory()) continue;
      const sub = path.join(dir, item.name);
      if (fs.existsSync(path.join(sub, 'plugin.json'))) {
        await this.installFromDirectory(sub, true);
      }
    }
  }

  public listPlugins(): InstalledPluginRecord[] {
    return Array.from(this.records.values());
  }

  public commentWriter(sourceId: string): string | undefined {
    const rt = this.getSourceRuntime(sourceId);
    if (!rt || this.records.get(rt.pluginId)?.mode !== 'enabled') return undefined;
    return ['coda.comments@1', 'comments@1'].find((key) => typeof rt.capabilities[key]?.postComment === 'function');
  }

  public listSources() {
    return Array.from(this.sources.values())
      .map((s) => {
        const rec = this.records.get(s.pluginId);
        const order = typeof rec?.manifest.order === 'number' ? rec.manifest.order : 100;
        return {
          id: s.sourceId, pluginId: s.pluginId, name: s.name, shortName: s.shortName,
          canPostComment: Boolean(this.commentWriter(s.sourceId)),
          mode: rec?.mode ?? ('disabled' as PluginEnableMode), capabilities: Object.keys(s.capabilities),
          palette: s.palette, glyph: s.glyph, profile: s.profile, order,
        };
      })
      .filter((s) => s.mode !== 'disabled')
      .sort((a, b) => a.order - b.order || a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
  }

  public listAllSources() {
    const active = this.listSources();
    const seen = new Set(active.map((s) => s.id));
    const out = [...active];
    for (const rec of this.records.values()) {
      if (rec.mode !== 'disabled') continue;
      const order = typeof rec.manifest.order === 'number' ? rec.manifest.order : 100;
      for (const s of rec.manifest.sources ?? []) {
        if (seen.has(s.id)) continue;
        const name = typeof s.name === 'string' ? s.name : (s.name['zh-Hans'] || s.name.en || s.id);
        const shortName = typeof s.shortName === 'string' ? s.shortName : (s.shortName?.['zh-Hans'] || name);
        out.push({
          id: s.id, pluginId: rec.id, name, shortName, mode: rec.mode,
          canPostComment: false, capabilities: [], palette: s.mark?.palette, glyph: s.mark?.glyph, profile: s.profile, order,
        });
      }
    }
    return out.sort((a, b) => a.order - b.order || a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
  }

  /** 按远端目录最新 order 权重同步已安装插件排序（内存与本地清单同步持久化，免重装即生效）。 */
  public syncOrdersFromCatalog(plugins: Array<Record<string, unknown>>): boolean {
    const orderMap = new Map<string, number>();
    for (const item of plugins) {
      const id = String(item.id || '');
      const ord = Number(item.order);
      if (id && Number.isFinite(ord)) orderMap.set(id, Math.trunc(ord));
    }
    if (orderMap.size === 0) return false;
    let changed = false;
    for (const rec of this.records.values()) {
      const nextOrder = orderMap.get(rec.id);
      if (nextOrder === undefined) continue;
      const curOrder = typeof rec.manifest.order === 'number' ? rec.manifest.order : 100;
      if (curOrder !== nextOrder) {
        rec.manifest.order = nextOrder;
        changed = true;
        const manifestPath = path.join(rec.directory, 'plugin.json');
        try {
          if (fs.existsSync(manifestPath)) {
            const raw = JSON.parse(fs.readFileSync(manifestPath, 'utf8')) as Record<string, unknown>;
            raw.order = nextOrder;
            fs.writeFileSync(manifestPath, JSON.stringify(raw, null, 2), 'utf8');
          }
        } catch {
          // 忽略只读或损坏清单写入异常
        }
      }
    }
    return changed;
  }

  public readPluginIcon(idOrSource: string): { bytes: Buffer; mime: string } | null {
    const rec =
      this.records.get(idOrSource) ??
      Array.from(this.records.values()).find((r) => (r.manifest.sources ?? []).some((s) => s.id === idOrSource));
    if (!rec) return null;
    const rel = (rec.manifest.sources ?? []).map((s) => s.mark?.image).find((v) => Boolean(v));
    if (!rel || rel.includes('..') || path.isAbsolute(rel)) return null;
    const abs = path.resolve(rec.directory, rel);
    if (!abs.startsWith(path.resolve(rec.directory)) || !fs.existsSync(abs)) return null;
    const ext = path.extname(rel).toLowerCase();
    const mime = ext === '.svg' ? 'image/svg+xml' : ext === '.webp' ? 'image/webp' : ext === '.jpg' || ext === '.jpeg' ? 'image/jpeg' : 'image/png';
    return { bytes: fs.readFileSync(abs), mime };
  }

  public findPluginIdBySource(idOrPlugin: string): string | null {
    if (this.records.has(idOrPlugin)) return idOrPlugin;
    const rt = this.sources.get(idOrPlugin);
    if (rt) return rt.pluginId;
    const rec = Array.from(this.records.values()).find((r) => (r.manifest.sources ?? []).some((s) => s.id === idOrPlugin));
    return rec ? rec.id : null;
  }

  public getSourceRuntime(sourceId: string): RegisteredSourceRuntime | undefined {
    const rt = this.sources.get(sourceId);
    if (!rt) return undefined;
    const rec = this.records.get(rt.pluginId);
    if (!rec || rec.mode === 'disabled') return undefined;
    return rt;
  }

  public isAllowedCatalogUrl(rawUrl: string): boolean {
    return isSafeExternalUrl(rawUrl) || (this.allowLoopbackCatalog && isLoopbackUrl(rawUrl));
  }

  public async installFromZip(
    zipBuffer: Buffer,
    expectedSha256?: string,
    catalog?: { id: string; version?: string; requireInstalled?: boolean; preserveMode?: boolean }
  ): Promise<InstalledPluginRecord> {
    const sha256 = crypto.createHash('sha256').update(zipBuffer).digest('hex');
    if (catalog?.requireInstalled && !isValidSha256Hex(expectedSha256)) {
      throw new Error('强制更新要求有效的 64 位 SHA-256 摘要，已拒绝安装');
    }
    if (expectedSha256 !== undefined && expectedSha256.trim() !== '') {
      if (!isValidSha256Hex(expectedSha256)) throw new Error('插件包 SHA-256 摘要格式无效，已拒绝安装');
      if (expectedSha256.trim().toLowerCase() !== sha256.toLowerCase()) {
        throw new Error(`插件包 SHA-256 校验失败：期望 ${expectedSha256}，实际 ${sha256}`);
      }
    }

    const entries = extractZipBuffer(zipBuffer);
    const manifestEntry = entries.find((e) => e.name === 'plugin.json' || e.name.endsWith('/plugin.json'));
    if (!manifestEntry) throw new Error('压缩包中未找到 plugin.json');
    const prefix = manifestEntry.name === 'plugin.json' ? '' : manifestEntry.name.slice(0, -'plugin.json'.length);
    let parsedManifest: unknown;
    try {
      parsedManifest = JSON.parse(manifestEntry.data.toString('utf8'));
    } catch {
      throw new Error('plugin.json 不是有效的 JSON');
    }
    const validation = validatePluginManifest(parsedManifest);
    if (!validation.valid || !validation.manifest) {
      throw new Error(`plugin.json 校验失败：${validation.errors.join('；')}`);
    }

    const manifest = validation.manifest;
    if (catalog) {
      if (catalog.id !== manifest.id) throw new Error('插件包标识与目录不符，请刷新目录后重试');
      if (catalog.version) {
        const expSegs = parseSemverSegments(catalog.version);
        const actSegs = parseSemverSegments(manifest.version);
        if (!expSegs || !actSegs || isNewerSemver(catalog.version, manifest.version) || isNewerSemver(manifest.version, catalog.version)) {
          throw new Error(`插件包版本（${manifest.version}）与目录声明版本（${catalog.version}）不一致，已拒绝安装`);
        }
      }
    }
    return this.withPluginLock(manifest.id, async () => {
      const prevMeta = this.meta.plugins.find((p) => p.id === manifest.id);
      if (catalog?.requireInstalled && !prevMeta) throw new Error('插件已在更新途中被卸载，已中止覆盖');
      const local = this.records.get(manifest.id)?.manifest.version;
      if (catalog && local) {
        if (isNewerSemver(local, manifest.version)) throw new Error('插件包版本低于已安装版本，已保留本机插件');
        if (catalog.requireInstalled && !isNewerSemver(manifest.version, local)) {
          throw new Error('插件包版本未高于本机已安装版本，已跳过覆盖');
        }
      }

      const targetDir = path.join(this.pluginsDir, manifest.id);
      const stagingDir = path.join(this.pluginsDir, `.staging-${manifest.id}-${crypto.randomUUID()}`);
      const journal = new PluginInstallJournal(this.pluginsDir, manifest.id);
      fs.mkdirSync(stagingDir, { recursive: true });
      let stopped = false;
      try {
        for (const entry of entries) {
          if (prefix && !entry.name.startsWith(prefix)) continue;
          const rel = prefix ? entry.name.slice(prefix.length) : entry.name;
          if (!rel) continue;
          const dest = path.resolve(stagingDir, rel);
          if (!dest.startsWith(path.resolve(stagingDir))) throw new Error(`非法释放路径: ${rel}`);
          fs.mkdirSync(path.dirname(dest), { recursive: true });
          fs.writeFileSync(dest, entry.data);
        }

        // 目录替换前必须先完整停止并 await 旧实例 cleanup（带超时 fail-closed）；最后一次 await 后再次复核安装态、版本与启停模式再改名。
        await this.unloadPlugin(manifest.id, true);
        stopped = true;
        const stillInstalled = this.meta.plugins.find((p) => p.id === manifest.id);
        if (catalog?.requireInstalled && !stillInstalled) {
          throw new Error('插件已在更新途中被卸载，已中止覆盖');
        }
        const latestLocal = this.records.get(manifest.id)?.manifest.version;
        if (catalog && latestLocal) {
          if (isNewerSemver(latestLocal, manifest.version)) throw new Error('插件包版本低于已安装版本，已保留本机插件');
          if (catalog.requireInstalled && !isNewerSemver(manifest.version, latestLocal)) {
            throw new Error('插件包版本未高于本机已安装版本，已跳过覆盖');
          }
        }
        const modeAfterAwait: PluginEnableMode = catalog?.preserveMode && stillInstalled ? stillInstalled.mode : 'enabled';

        this.onBeforeSwapForTest?.(manifest.id);
        journal.swap(stagingDir, prevMeta);
        const entryMeta = { id: manifest.id, mode: modeAfterAwait, installedAt: Date.now(), sha256, directory: targetDir, isDevFolder: false };
        this.meta.plugins = this.meta.plugins.filter((p) => p.id !== manifest.id);
        this.meta.plugins.push(entryMeta);
        this.saveRegistry();
        const rec = await this.loadPluginFromEntry(entryMeta);
        if (rec.mode !== 'disabled' && !rec.active) {
          throw new Error(`新版本激活失败: ${rec.lastError || '未知错误'}`);
        }
        journal.finish();
        return rec;
      } catch (err) {
        if (!stopped) throw err;
        try {
          await this.unloadPlugin(manifest.id, true);
          this.records.delete(manifest.id);
          if (journal.exists()) {
            journal.restore(this.meta);
            this.saveRegistry();
          }
          if (prevMeta) {
            const restored = await this.loadPluginFromEntry(prevMeta);
            if (restored.mode !== 'disabled' && !restored.active) throw new Error(restored.lastError);
          }
          if (journal.exists()) journal.finish();
        } catch (rollback) {
          this.shutdown.quarantine(manifest.id, String(rollback));
          this.removePluginSources(manifest.id);
          throw new Error(`安装失败且回滚失败，插件已隔离: ${String(err)} / ${String(rollback)}`);
        }
        throw err;
      } finally {
        fs.rmSync(stagingDir, { recursive: true, force: true });
      }
    });
  }

  public async installFromUrl(
    url: string,
    expectedSha256?: string,
    catalog?: { id: string; version?: string; requireInstalled?: boolean; preserveMode?: boolean }
  ): Promise<InstalledPluginRecord> {
    if (!isValidSha256Hex(expectedSha256)) {
      throw new Error('插件包缺少有效的 64 位 SHA-256 摘要，已拒绝安装');
    }
    const primary = url.trim();
    const urls = [primary, ...deriveFallbackDownloadUrls(primary)];
    let lastErr: unknown = new Error('下载插件失败');
    for (const target of urls) {
      if (!this.isAllowedCatalogUrl(target)) {
        throw new Error('不允许从内网或受限地址下载插件（SSRF 防护）');
      }
      let bytes: Buffer;
      try {
        const res = await fetchWithSafeRedirects(target, (u) => this.isAllowedCatalogUrl(u), 30_000);
        if (!res.ok) throw new Error(`下载插件失败: HTTP ${res.status}`);
        bytes = Buffer.from(await res.arrayBuffer());
      } catch (err) {
        lastErr = err;
        continue;
      }
      // 只对传输失败回退镜像，校验和提交失败直接交给调用方处理。
      return this.installFromZip(bytes, expectedSha256, catalog);
    }
    throw lastErr instanceof Error ? lastErr : new Error(String(lastErr));
  }

  public async installFromDirectory(dirPath: string, isDevFolder = true): Promise<InstalledPluginRecord> {
    const resolved = path.resolve(dirPath);
    const manifestPath = path.join(resolved, 'plugin.json');
    if (!fs.existsSync(manifestPath)) throw new Error(`目录下未找到 plugin.json: ${resolved}`);

    const raw = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
    const validation = validatePluginManifest(raw);
    if (!validation.valid || !validation.manifest) {
      throw new Error(`plugin.json 校验失败：${validation.errors.join('；')}`);
    }

    const manifest = validation.manifest;
    return this.withPluginLock(manifest.id, async () => {
      await this.unloadPlugin(manifest.id, true);
      this.shutdown.ensureCanStart(manifest.id);
      const sha256 = crypto.createHash('sha256').update(fs.readFileSync(manifestPath)).digest('hex');
      const entryMeta = {
        id: manifest.id, mode: 'enabled' as PluginEnableMode, installedAt: Date.now(), sha256, directory: resolved, isDevFolder,
      };
      this.meta.plugins = this.meta.plugins.filter((p) => p.id !== manifest.id);
      this.meta.plugins.push(entryMeta);
      this.saveRegistry();
      return this.loadPluginFromEntry(entryMeta);
    });
  }

  public async setPluginMode(pluginId: string, mode: PluginEnableMode): Promise<InstalledPluginRecord> {
    if (!isPluginMode(mode)) throw new Error('插件启用模式无效');
    return this.withPluginLock(pluginId, async () => {
      const metaItem = this.meta.plugins.find((p) => p.id === pluginId);
      if (!metaItem) throw new Error(`插件不存在: ${pluginId}`);
      await this.unloadPlugin(pluginId, true);
      if (mode === 'disabled') {
        metaItem.mode = 'disabled';
        this.saveRegistry();
        const rec = this.records.get(pluginId);
        if (rec) {
          rec.mode = 'disabled';
          rec.active = false;
          return rec;
        }
      } else {
        this.shutdown.ensureCanStart(pluginId);
        metaItem.mode = mode;
        this.saveRegistry();
      }
      return this.loadPluginFromEntry(metaItem);
    });
  }

  public async uninstallPlugin(pluginId: string): Promise<void> {
    return this.withPluginLock(pluginId, async () => {
      const metaItem = this.meta.plugins.find((p) => p.id === pluginId);
      if (!metaItem) return;
      await this.unloadPlugin(pluginId, true);
      if (!metaItem.isDevFolder && fs.existsSync(metaItem.directory)) {
        fs.rmSync(metaItem.directory, { recursive: true, force: true });
      }
      this.meta.plugins = this.meta.plugins.filter((p) => p.id !== pluginId);
      this.saveRegistry();
      this.records.delete(pluginId);
      this.shutdown.clearQuarantine(pluginId);
    });
  }

  public listRepoUrls(): string[] { return [...this.meta.repos]; }

  public addRepoUrl(url: string): string[] {
    this.ensureRegistryReady();
    const normalized = url.trim();
    if (!['http:', 'https:'].includes(new URL(normalized).protocol)) throw new Error('仓库地址无效');
    if (!this.meta.repos.includes(normalized)) {
      this.meta.repos.push(normalized);
      this.saveRegistry();
    }
    return this.listRepoUrls();
  }

  public removeRepoUrl(url: string): string[] {
    this.ensureRegistryReady();
    this.meta.repos = this.meta.repos.filter((r) => r !== url);
    this.saveRegistry();
    return this.listRepoUrls();
  }

  public async fetchRepoFeed(url: string): Promise<PluginRepoFeed> {
    new URL(url);
    if (!this.isAllowedCatalogUrl(url)) {
      throw new Error('当前插件源指向本地或内网地址并被安全规则拦截，请在高级选项留空重置为默认社区源');
    }
    const res = await fetchWithSafeRedirects(url, (u) => this.isAllowedCatalogUrl(u), 15_000);
    if (!res.ok) throw new Error(`拉取插件源失败: HTTP ${res.status}`);
    const data = (await res.json()) as { name?: string; plugins?: Array<Record<string, unknown>> };
    return parsePluginRepoFeed(url, data, (u) => this.isAllowedCatalogUrl(u));
  }

  private removePluginSources(pluginId: string): void {
    for (const [sid, s] of this.sources.entries()) {
      if (s.pluginId === pluginId) this.sources.delete(sid);
    }
  }

  private async unloadPlugin(pluginId: string, failOnError = false): Promise<void> {
    await this.shutdown.waitShutdown(
      pluginId,
      this.unloadTimeoutMs,
      failOnError,
      () => this.removePluginSources(pluginId),
      (msg) => this.addLog(pluginId, 'warn', [msg])
    );
  }

  private async loadPluginFromEntry(entry: PluginMetadataFile['plugins'][number]): Promise<InstalledPluginRecord> {
    if (entry.mode !== 'disabled') {
      this.shutdown.ensureCanStart(entry.id);
    }
    await this.unloadPlugin(entry.id, true);
    const manifestPath = path.join(entry.directory, 'plugin.json');
    const rawManifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
    const validation = validatePluginManifest(rawManifest);
    if (!validation.valid || !validation.manifest) {
      throw new Error(`插件清单无效: ${validation.errors.join('；')}`);
    }

    const manifest = validation.manifest;
    const record: InstalledPluginRecord = {
      id: manifest.id, manifest, mode: entry.mode, installedAt: entry.installedAt,
      sha256: entry.sha256, directory: entry.directory, isDevFolder: entry.isDevFolder,
      active: false, registeredSources: [],
    };
    this.records.set(manifest.id, record);
    if (entry.mode === 'disabled') return record;

    let disposed = false;
    const abortController = new AbortController();
    const dispose = () => { disposed = true; abortController.abort(); };
    try {
      const cleanup = await activatePluginInSandbox({
        manifest, directory: entry.directory, record,
        dirs: { storageDir: this.storageDir, secretsDir: this.secretsDir, cookiesDir: this.cookiesDir },
        onLog: (pid, lv, a) => this.addLog(pid, lv, a),
        onRegisterSource: (rt) => { if (!disposed) this.sources.set(rt.sourceId, rt); },
        isDisposed: () => disposed,
        abortSignal: abortController.signal,
      });
      this.shutdown.registerInstance(manifest.id, dispose, cleanup);
      record.active = true;
      record.lastError = undefined;
      this.addLog(manifest.id, 'info', [`插件激活成功，注册音源数量: ${record.registeredSources.length}`]);
    } catch (err) {
      dispose();
      this.removePluginSources(manifest.id);
      record.registeredSources = [];
      const msg = err instanceof Error ? err.message : String(err);
      record.active = false;
      record.lastError = msg;
      this.addLog(manifest.id, 'error', [`插件激活失败: ${msg}`]);
    }
    return record;
  }

  public async invokeCapability(
    sourceId: string,
    capability: string,
    method: string,
    args: unknown[] = [],
    timeoutMs = DEFAULT_CALL_TIMEOUT_MS,
    guard?: InvocationGuard
  ): Promise<unknown> {
    const rt = this.getSourceRuntime(sourceId);
    if (!rt) throw new SourceError('not-found', `音源未启用或不存在: ${sourceId}`);
    const cap = rt.capabilities[capability];
    if (!cap) throw new SourceError('unsupported', `音源 ${sourceId} 不支持能力 ${capability}`);
    const fn = cap[method];
    if (typeof fn !== 'function') throw new SourceError('unsupported', `能力 ${capability} 未实现方法 ${method}`);
    return this.shutdown.trackCall(
      rt.pluginId,
      () => (fn as (...a: unknown[]) => unknown)(...args),
      timeoutMs,
      () => new SourceError('timeout', `调用 ${sourceId}.${capability}.${method} 超时`),
      guard
    );
  }
}
