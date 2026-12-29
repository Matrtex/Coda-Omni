// Node Bridge 去中心化社区插件自动发现与引导路由（与 Rust Bridge /api/bootstrap* 协议完全对齐）。

import fs from 'node:fs';
import path from 'node:path';
import type http from 'node:http';
import { URL } from 'node:url';
import { isNewerSemver } from '../installer/pluginVersion.js';
import { isValidSha256Hex, type PluginHostManager } from '../runtime/pluginHost.js';
import { type NodeAuthSessionStore, restoreNodeSavedSessions } from './authRoutes.js';
import {
  annotatePlatformForceUpdate,
  type CatalogPlatformCandidate,
  type NodePluginForceUpdater,
} from './pluginForceUpdate.js';

const COMMUNITY_PLUGIN_TOPIC = 'coda-omni-plugin';
const COMMUNITY_DISCOVERY_API =
  'https://api.github.com/search/repositories?q=topic:coda-omni-plugin&sort=stars&order=desc&per_page=10';
const JSDELIVR_MIRROR_HOSTS = ['cdn.jsdelivr.net', 'fastly.jsdelivr.net', 'gcore.jsdelivr.net'] as const;
const DISCOVERED_REPOS_FILE = 'discovered-repos.json';
const CACHE_TTL_MS = 10 * 60 * 1000;

interface DiscoveredRepo {
  fullName: string;
  branch: string;
}

function readPersistedRepos(dataDir: string): DiscoveredRepo[] {
  const filePath = path.join(dataDir, DISCOVERED_REPOS_FILE);
  try {
    if (fs.existsSync(filePath)) {
      const parsed = JSON.parse(fs.readFileSync(filePath, 'utf-8')) as DiscoveredRepo[];
      if (Array.isArray(parsed)) {
        const valid = parsed
          .filter((r) => r && typeof r.fullName === 'string' && r.fullName.includes('/'))
          .map((r) => ({ fullName: r.fullName.trim(), branch: (r.branch || 'main').trim() || 'main' }))
          .slice(0, 6);
        if (valid.length > 0) return valid;
      }
    }
  } catch {
    // 忽略损坏的仓库缓存
  }
  const cached = readCache(dataDir, 'community');
  if (!cached) return [];
  const seen = new Set<string>();
  const out: DiscoveredRepo[] = [];
  for (const item of cached.plugins) {
    const repo = typeof item.sourceRepo === 'string' ? item.sourceRepo.trim() : '';
    if (repo && repo.includes('/') && !seen.has(repo)) {
      seen.add(repo);
      out.push({ fullName: repo, branch: 'main' });
    }
  }
  return out.slice(0, 6);
}

function savePersistedRepos(dataDir: string, repos: DiscoveredRepo[]): void {
  if (repos.length === 0) return;
  try {
    fs.writeFileSync(path.join(dataDir, DISCOVERED_REPOS_FILE), JSON.stringify(repos, null, 2), 'utf-8');
  } catch {
    // 忽略写入失败
  }
}

async function resolveBranchHeadSha(fullName: string, branch: string): Promise<string | null> {
  try {
    const res = await fetch(`https://api.github.com/repos/${fullName}/commits/${branch}`, {
      headers: {
        Accept: 'application/vnd.github.sha',
        'User-Agent': 'Coda-Omni-Extension-Discovery/1.0',
      },
      signal: AbortSignal.timeout(5_000),
    });
    if (!res.ok) return null;
    const sha = (await res.text()).trim();
    return /^[0-9a-f]{40}$/i.test(sha) ? sha : null;
  } catch {
    return null;
  }
}

interface BootstrapCfg {
  repoUrl?: string;
  disclaimerAccepted?: boolean;
}

interface CachedFeed {
  name: string;
  url?: string;
  discoveryMode?: 'community' | 'custom';
  plugins: Array<Record<string, unknown>>;
  fetchedAt: number;
}

function readConfig(dataDir: string): BootstrapCfg {
  const cfgPath = path.join(dataDir, 'bootstrap.json');
  try {
    if (fs.existsSync(cfgPath)) {
      return JSON.parse(fs.readFileSync(cfgPath, 'utf-8')) as BootstrapCfg;
    }
  } catch {
    // 忽略损坏配置
  }
  return {};
}

function writeConfig(dataDir: string, cfg: BootstrapCfg): void {
  fs.writeFileSync(path.join(dataDir, 'bootstrap.json'), JSON.stringify(cfg, null, 2), 'utf-8');
}

function resolveRepoUrl(dataDir: string, pluginManager: PluginHostManager): string | null {
  const cfg = readConfig(dataDir);
  if (cfg.repoUrl?.trim()) return cfg.repoUrl.trim();
  const envUrl = process.env.CODA_BOOTSTRAP_REPO_URL?.trim();
  if (envUrl) return envUrl;
  return pluginManager.listRepoUrls()[0] ?? null;
}

function normalizeHubOrDeepLink(raw: string): string {
  let candidate = raw.trim();
  if (/^codaomni:\/\//i.test(candidate)) {
    const parsedDeep = new URL(candidate);
    const extracted =
      parsedDeep.searchParams.get('url') ||
      parsedDeep.searchParams.get('repo') ||
      parsedDeep.searchParams.get('source') ||
      '';
    if (!extracted.trim()) throw new Error('深链中缺少有效的 url 参数');
    candidate = extracted.trim();
  }
  const parsed = new URL(candidate);
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    throw new Error('仅支持 http/https 插件中心地址');
  }
  if (!parsed.pathname || parsed.pathname === '/') {
    parsed.pathname = '/catalog.json';
    return parsed.toString();
  }
  return candidate;
}

function readCache(dataDir: string, expectedMode: 'community' | 'custom', expectedUrl?: string): CachedFeed | null {
  const cachePath = path.join(dataDir, 'bootstrap-cache.json');
  if (!fs.existsSync(cachePath)) return null;
  try {
    const cached = JSON.parse(fs.readFileSync(cachePath, 'utf-8')) as CachedFeed;
    const mode = cached.discoveryMode ?? 'custom';
    if (mode !== expectedMode) return null;
    if (expectedUrl && cached.url !== expectedUrl) return null;
    if (!Array.isArray(cached.plugins)) return null;
    return cached;
  } catch {
    return null;
  }
}

function isCacheFresh(feed: CachedFeed): boolean {
  return Array.isArray(feed.plugins) && feed.plugins.length > 0 && Date.now() - (feed.fetchedAt || 0) < CACHE_TTL_MS;
}

function saveCache(dataDir: string, feed: CachedFeed): void {
  fs.writeFileSync(path.join(dataDir, 'bootstrap-cache.json'), JSON.stringify(feed, null, 2), 'utf-8');
}

async function discoverCommunityFeed(dataDir: string, pluginManager: PluginHostManager): Promise<CachedFeed> {
  const apiUrl = process.env.CODA_DISCOVERY_API_URL?.trim() || COMMUNITY_DISCOVERY_API;
  let repos: DiscoveredRepo[] = [];
  let githubApiOk = false;
  let discoveryErr: Error | null = null;
  try {
    const res = await fetch(apiUrl, {
      headers: {
        Accept: 'application/vnd.github+json',
        'User-Agent': 'Coda-Omni-Extension-Discovery/1.0',
      },
      signal: AbortSignal.timeout(10_000),
    });
    if (!res.ok) throw new Error(`社区扩展发现接口响应异常: HTTP ${res.status}`);
    const payload = (await res.json()) as {
      items?: Array<{ full_name?: string; default_branch?: string; archived?: boolean; disabled?: boolean }>;
    };
    repos = (payload.items ?? [])
      .filter((r) => !r.archived && !r.disabled && r.full_name && r.full_name.includes('/'))
      .slice(0, 6)
      .map((r) => ({ fullName: r.full_name!.trim(), branch: (r.default_branch || 'main').trim() || 'main' }));
    savePersistedRepos(dataDir, repos);
    githubApiOk = true;
  } catch (err) {
    discoveryErr = err instanceof Error ? err : new Error(String(err));
    repos = readPersistedRepos(dataDir);
    if (repos.length === 0) throw discoveryErr;
  }

  const seenIds = new Set<string>();
  const merged: Array<Record<string, unknown>> = [];
  let catalogName = '社区扩展目录';

  for (const repo of repos) {
    const { fullName, branch } = repo;
    const headSha = githubApiOk ? await resolveBranchHeadSha(fullName, branch) : null;
    const candidates = [
      ...(headSha
        ? [
            ...JSDELIVR_MIRROR_HOSTS.map((h) => `https://${h}/gh/${fullName}@${headSha}/dist/catalog.json`),
            `https://raw.githubusercontent.com/${fullName}/${headSha}/dist/catalog.json`,
          ]
        : []),
      ...JSDELIVR_MIRROR_HOSTS.map((h) => `https://${h}/gh/${fullName}@${branch}/dist/catalog.json`),
      `https://cdn.jsdelivr.net/gh/${fullName}@${branch}/catalog.json`,
      `https://fastly.jsdelivr.net/gh/${fullName}@${branch}/catalog.json`,
      `https://raw.githubusercontent.com/${fullName}/${branch}/dist/catalog.json`,
      `https://raw.githubusercontent.com/${fullName}/${branch}/catalog.json`,
    ];
    for (const url of candidates) {
      try {
        const feed = await pluginManager.fetchRepoFeed(url);
        const list = (feed.plugins ?? []) as unknown as Array<Record<string, unknown>>;
        if (list.length === 0) continue;
        if (feed.name && catalogName === '社区扩展目录') catalogName = feed.name;
        for (const item of list) {
          const id = String(item.id || '');
          if (!id || seenIds.has(id)) continue;
          seenIds.add(id);
          merged.push({ ...item, sourceRepo: fullName, catalogUrl: url });
        }
        break;
      } catch {
        // 尝试下一个候选通道
      }
    }
  }

  if (!githubApiOk && merged.length === 0) {
    throw discoveryErr ?? new Error('社区扩展发现与镜像目录均暂不可达');
  }

  merged.sort((a, b) => Number(a.order ?? 100) - Number(b.order ?? 100) || String(a.id).localeCompare(String(b.id)));
  return { name: catalogName, discoveryMode: 'community', plugins: merged, fetchedAt: Date.now() };
}

async function resolveEffectiveFeed(
  dataDir: string,
  pluginManager: PluginHostManager,
  customUrl: string | null,
  forceRefresh: boolean
): Promise<{ mode: 'community' | 'custom'; feed: CachedFeed; stale: boolean }> {
  if (customUrl) {
    if (!forceRefresh) {
      const cached = readCache(dataDir, 'custom', customUrl);
      if (cached && isCacheFresh(cached)) return { mode: 'custom', feed: cached, stale: false };
    }
    try {
      const raw = await pluginManager.fetchRepoFeed(customUrl);
      const feed: CachedFeed = {
        name: raw.name || '自定义扩展目录',
        url: customUrl,
        discoveryMode: 'custom',
        plugins: (raw.plugins ?? []) as unknown as Array<Record<string, unknown>>,
        fetchedAt: Date.now(),
      };
      saveCache(dataDir, feed);
      return { mode: 'custom', feed, stale: false };
    } catch (err) {
      const stale = readCache(dataDir, 'custom', customUrl);
      if (stale) return { mode: 'custom', feed: stale, stale: true };
      throw err;
    }
  }

  if (!forceRefresh) {
    const cached = readCache(dataDir, 'community');
    if (cached && isCacheFresh(cached)) return { mode: 'community', feed: cached, stale: false };
  }
  try {
    const feed = await discoverCommunityFeed(dataDir, pluginManager);
    if (feed.plugins.length > 0) {
      saveCache(dataDir, feed);
      return { mode: 'community', feed, stale: false };
    }
    const stale = readCache(dataDir, 'community');
    return { mode: 'community', feed: stale ?? feed, stale: Boolean(stale) };
  } catch (err) {
    const stale = readCache(dataDir, 'community');
    if (stale) return { mode: 'community', feed: stale, stale: true };
    throw err;
  }
}

function enrichPlatforms(
  pluginManager: PluginHostManager,
  plugins: Array<Record<string, unknown>>,
  stale = false
): Array<Record<string, unknown> & CatalogPlatformCandidate> {
  if (!stale) pluginManager.syncOrdersFromCatalog(plugins);
  const installedMap = new Map(
    pluginManager.listPlugins().map((p) => [
      p.id,
      { version: String(p.manifest.version || '1.0.0'), enabled: p.mode !== 'disabled' },
    ])
  );
  const activeIds = new Set(pluginManager.listSources().map((s) => s.id));
  return plugins
    .filter((item) => Boolean(item.id) && Boolean(item.url || item.downloadUrl))
    .map((item) => {
      const id = String(item.id);
      const info = installedMap.get(id);
      const installed = Boolean(info) || activeIds.has(id);
      const policy = annotatePlatformForceUpdate(item, info?.version, stale);
      return {
        ...item,
        id,
        name: String(item.name || id),
        version: String(item.version || '1.0.0'),
        minVersion: typeof item.minVersion === 'string' && item.minVersion.trim() ? item.minVersion.trim() : undefined,
        url: String(item.url || item.downloadUrl),
        sha256: item.sha256 ? String(item.sha256) : undefined,
        order: Number.isFinite(Number(item.order)) ? Number(item.order) : 100,
        installed,
        enabled: info ? info.enabled : installed,
        updateAvailable: policy.updateAvailable,
        belowMinVersion: policy.belowMinVersion,
        required: policy.required || Boolean(item.required),
        forceUpdate: policy.forceUpdate,
        installedVersion: info?.version,
      };
    })
    .sort((a, b) => a.order - b.order || a.id.localeCompare(b.id));
}

export async function tryHandleBootstrapRoutes(
  method: string,
  pathname: string,
  url: URL,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  dataDir: string,
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore,
  readJson: <T = Record<string, unknown>>(r: http.IncomingMessage) => Promise<T>,
  sendJson: (r: http.ServerResponse, status: number, payload: unknown) => void,
  forceUpdater?: NodePluginForceUpdater
): Promise<boolean> {
  if (method === 'GET' && pathname === '/api/plugins/update-status' && forceUpdater) {
    sendJson(res, 200, forceUpdater.snapshot());
    return true;
  }
  if (method === 'GET' && pathname === '/api/plugins/update-events' && forceUpdater) {
    forceUpdater.handleSse(req, res);
    return true;
  }
  if (method === 'POST' && pathname === '/api/plugins/force-update' && forceUpdater) {
    const body = await readJson<{ ids?: string[]; refresh?: boolean }>(req).catch(() => ({
      ids: undefined,
      refresh: true,
    }));
    const repoUrl = resolveRepoUrl(dataDir, pluginManager);
    try {
      const { feed, stale } = await resolveEffectiveFeed(dataDir, pluginManager, repoUrl, body.refresh !== false);
      const platforms = enrichPlatforms(pluginManager, feed.plugins, stale);
      const filter = Array.isArray(body.ids) && body.ids.length > 0 ? new Set(body.ids) : null;
      const candidates = stale
        ? []
        : platforms.filter(
            (p) => p.installed && (p.forceUpdate || p.updateAvailable || p.belowMinVersion) && (!filter || filter.has(p.id))
          );
      const status = await forceUpdater.runWithCandidates(candidates, pluginManager, authStore);
      sendJson(res, 200, status);
    } catch {
      sendJson(res, 200, forceUpdater.snapshot());
    }
    return true;
  }

  if (method === 'GET' && pathname === '/api/bootstrap') {
    const forceRefresh = ['1', 'true', 'yes'].includes((url.searchParams.get('refresh') || '').toLowerCase());
    const cfg = readConfig(dataDir);
    const repoUrl = resolveRepoUrl(dataDir, pluginManager);
    const connectedCount = pluginManager.listSources().length;
    try {
      const { mode, feed, stale } = await resolveEffectiveFeed(dataDir, pluginManager, repoUrl, forceRefresh);
      const platforms = enrichPlatforms(pluginManager, feed.plugins, stale);
      forceUpdater?.triggerFromCatalog(platforms, stale, pluginManager, authStore);
      sendJson(res, 200, {
        configured: true,
        stale,
        discoveryMode: mode,
        discoveryTopic: COMMUNITY_PLUGIN_TOPIC,
        repoUrl,
        catalogName: feed.name || '社区扩展目录',
        disclaimerAccepted: Boolean(cfg.disclaimerAccepted),
        connectedCount,
        availablePlatforms: platforms,
        ...(forceUpdater ? { pluginUpdateStatus: forceUpdater.snapshot() } : {}),
      });
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      const localBlocked = Boolean(repoUrl && !pluginManager.isAllowedCatalogUrl(repoUrl)) || /SSRF|内网/.test(msg);
      const errorCode = localBlocked ? 'local_repo_blocked' : repoUrl ? 'custom_repo_failed' : 'discovery_failed';
      sendJson(res, 200, {
        configured: Boolean(repoUrl),
        stale: false,
        discoveryMode: repoUrl ? 'custom' : 'community',
        discoveryTopic: COMMUNITY_PLUGIN_TOPIC,
        repoUrl,
        catalogName: '社区扩展目录',
        disclaimerAccepted: Boolean(cfg.disclaimerAccepted),
        connectedCount,
        availablePlatforms: [],
        error: localBlocked
          ? '当前插件源指向本地或内网地址并被安全规则拦截，请在高级选项留空重置为默认社区源'
          : msg,
        errorCode,
      });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/bootstrap/disclaimer') {
    const body = await readJson<{ accepted?: boolean }>(req);
    const cfg = readConfig(dataDir);
    cfg.disclaimerAccepted = body.accepted !== false;
    writeConfig(dataDir, cfg);
    sendJson(res, 200, { ok: true, disclaimerAccepted: cfg.disclaimerAccepted });
    return true;
  }

  if (method === 'POST' && pathname === '/api/bootstrap/config') {
    const body = await readJson<{ repoUrl?: string; reset?: boolean }>(req);
    const cfg = readConfig(dataDir);
    if (body.reset || !(body.repoUrl || '').trim()) {
      delete cfg.repoUrl;
      writeConfig(dataDir, cfg);
      for (const existing of pluginManager.listRepoUrls()) {
        pluginManager.removeRepoUrl(existing);
      }
      const { mode, feed, stale } = await resolveEffectiveFeed(dataDir, pluginManager, null, true);
      sendJson(res, 200, {
        configured: true,
        stale,
        discoveryMode: mode,
        discoveryTopic: COMMUNITY_PLUGIN_TOPIC,
        repoUrl: null,
        catalogName: feed.name || '社区扩展目录',
        disclaimerAccepted: Boolean(cfg.disclaimerAccepted),
        connectedCount: pluginManager.listSources().length,
        availablePlatforms: enrichPlatforms(pluginManager, feed.plugins, stale),
      });
      return true;
    }

    const repoUrl = normalizeHubOrDeepLink(body.repoUrl || '');
    const raw = await pluginManager.fetchRepoFeed(repoUrl);
    const feed: CachedFeed = {
      name: raw.name || '自定义扩展目录',
      url: repoUrl,
      discoveryMode: 'custom',
      plugins: (raw.plugins ?? []) as unknown as Array<Record<string, unknown>>,
      fetchedAt: Date.now(),
    };
    cfg.repoUrl = repoUrl;
    writeConfig(dataDir, cfg);
    saveCache(dataDir, feed);
    pluginManager.addRepoUrl(repoUrl);
    sendJson(res, 200, {
      configured: true,
      stale: false,
      discoveryMode: 'custom',
      discoveryTopic: COMMUNITY_PLUGIN_TOPIC,
      repoUrl,
      catalogName: feed.name,
      disclaimerAccepted: Boolean(cfg.disclaimerAccepted),
      connectedCount: pluginManager.listSources().length,
      availablePlatforms: enrichPlatforms(pluginManager, feed.plugins),
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/bootstrap/connect') {
    const body = await readJson<{ ids?: string[]; repoUrl?: string; force?: boolean; acceptDisclaimer?: boolean }>(req);
    if (body.acceptDisclaimer) {
      const cfg = readConfig(dataDir);
      if (!cfg.disclaimerAccepted) {
        cfg.disclaimerAccepted = true;
        writeConfig(dataDir, cfg);
      }
    }
    const repoUrl = body.repoUrl?.trim() ? normalizeHubOrDeepLink(body.repoUrl) : resolveRepoUrl(dataDir, pluginManager);
    const { feed, stale } = await resolveEffectiveFeed(dataDir, pluginManager, repoUrl, true);
    const list = enrichPlatforms(pluginManager, feed.plugins, stale);
    const wanted = new Set(body.ids ?? []);
    const all = wanted.size === 0;
    const installed: string[] = [];
    const failed: Array<{ id: string; error: string }> = [];

    for (const item of list) {
      const id = String(item.id);
      if (!all && !wanted.delete(id)) continue;
      if (item.installed && !item.updateAvailable && !body.force) {
        installed.push(id);
        continue;
      }
      const version = typeof item.version === 'string' ? item.version : undefined;
      if (version && item.installedVersion && isNewerSemver(String(item.installedVersion), version)) {
        failed.push({ id, error: '目录版本低于已安装版本，已保留本机插件' });
        continue;
      }
      if (!isValidSha256Hex(item.sha256)) {
        failed.push({ id, error: '插件目录条目缺少有效的 64 位 SHA-256 摘要，已拒绝安装' });
        continue;
      }
      try {
        const rec = await pluginManager.installFromUrl(item.url, item.sha256, { id, version });
        if (!rec.active) throw new Error(rec.lastError || '插件激活失败');
        installed.push(rec.id);
      } catch (err) {
        failed.push({ id, error: err instanceof Error ? err.message : String(err) });
      }
    }
    for (const id of wanted) failed.push({ id, error: '当前目录中找不到此插件' });
    await restoreNodeSavedSessions(pluginManager, authStore);
    sendJson(res, 200, { ok: !failed.length, stale, installed, failed, connectedCount: pluginManager.listSources().length });
    return true;
  }

  return false;
}
