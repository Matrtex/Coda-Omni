// .codaplugin 独立沙盒上下文构建器：为单个插件注入隔离的 coda 宿主 API。

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import crypto from 'node:crypto';
import { URL, URLSearchParams } from 'node:url';
import { resolveLocalizedText, SourceError } from '@coda-omni/core';
import type {
  InstalledPluginRecord,
  PluginLogEntry,
  PluginManifest,
  SourceProfile,
} from '@coda-omni/core';
import {
  createHostCodec,
  createHostCrypto,
  isHostAllowed,
  PluginCookieJar,
  toBuffer,
} from './hostApi.js';
import type { BytesLike, PluginCookie } from './hostApi.js';

export interface RegisteredSourceRuntime {
  pluginId: string;
  sourceId: string;
  name: string;
  shortName: string;
  palette?: [string, string, string, string];
  glyph?: string;
  profile?: SourceProfile;
  capabilities: Record<string, Record<string, unknown>>;
  getAvailability?: () => Promise<{ configured: boolean; message?: string }>;
}

const MAX_STORAGE_BYTES = 4 * 1024 * 1024;
const DEFAULT_CALL_TIMEOUT_MS = 20_000;

export interface SandboxHostDirs {
  storageDir: string;
  secretsDir: string;
  cookiesDir: string;
}

export interface ActivatePluginOptions {
  manifest: PluginManifest;
  directory: string;
  record: InstalledPluginRecord;
  dirs: SandboxHostDirs;
  onLog: (pluginId: string, level: PluginLogEntry['level'], args: unknown[]) => void;
  onRegisterSource: (runtime: RegisteredSourceRuntime) => void;
  isDisposed?: () => boolean;
  abortSignal?: AbortSignal;
}

function loadLocales(dir: string, manifest: PluginManifest): Record<string, string> {
  if (!manifest.locales) return {};
  const localesPath = path.resolve(dir, manifest.locales);
  for (const candidate of ['zh-Hans.json', 'zh.json', 'en.json']) {
    const p = path.join(localesPath, candidate);
    if (fs.existsSync(p)) {
      try {
        return JSON.parse(fs.readFileSync(p, 'utf8')) as Record<string, string>;
      } catch {
        return {};
      }
    }
  }
  return {};
}

function buildCodaHostObject(opts: ActivatePluginOptions, locales: Record<string, string>) {
  const { manifest, record, dirs, onLog, onRegisterSource } = opts;
  const ensureActive = () => {
    if (opts.isDisposed?.()) {
      throw new SourceError('disposed', '插件实例已停机，禁止写入或注册状态');
    }
  };
  const permissions = new Set(manifest.permissions ?? []);
  const storageFile = path.join(dirs.storageDir, `${manifest.id}.json`);
  const secretsFile = path.join(dirs.secretsDir, `${manifest.id}.json`);
  const cookiesFile = path.join(dirs.cookiesDir, `${manifest.id}.json`);

  const storageData: Record<string, unknown> = fs.existsSync(storageFile)
    ? (JSON.parse(fs.readFileSync(storageFile, 'utf8')) as Record<string, unknown>)
    : {};
  const secretsData: Record<string, string> = fs.existsSync(secretsFile)
    ? (JSON.parse(fs.readFileSync(secretsFile, 'utf8')) as Record<string, string>)
    : {};
  const initialCookies: PluginCookie[] = fs.existsSync(cookiesFile)
    ? (JSON.parse(fs.readFileSync(cookiesFile, 'utf8')) as PluginCookie[])
    : [];
  const cookieJar = new PluginCookieJar(initialCookies);

  const persistCookies = () => fs.writeFileSync(cookiesFile, JSON.stringify(cookieJar.dump(), null, 2), 'utf8');
  const persistStorage = () => {
    const serialized = JSON.stringify(storageData);
    if (Buffer.byteLength(serialized, 'utf8') > MAX_STORAGE_BYTES) {
      throw new Error('插件 storage 超过 4MB 配额上限');
    }
    fs.writeFileSync(storageFile, serialized, 'utf8');
  };
  const persistSecrets = () => fs.writeFileSync(secretsFile, JSON.stringify(secretsData, null, 2), 'utf8');

  if (typeof storageData.__coda_device_id !== 'string') {
    storageData.__coda_device_id = crypto.randomUUID();
    try {
      persistStorage();
    } catch {
      // 忽略首次设备号持久化异常
    }
  }
  const deviceId = String(storageData.__coda_device_id);

  return {
    version: '0.2.0',
    plugin: { id: manifest.id, version: manifest.version },
    sources: {
      register: (definition: {
        id: string;
        capabilities: Record<string, Record<string, unknown>>;
        getAvailability?: () => Promise<{ configured: boolean; message?: string }>;
      }) => {
        ensureActive();
        const declared = manifest.sources.find((s) => s.id === definition.id);
        if (!declared) throw new Error(`未在 plugin.json 中声明音源 id: ${definition.id}`);
        const name = resolveLocalizedText(declared.name);
        const shortName = resolveLocalizedText(declared.shortName) || name;
        const rt: RegisteredSourceRuntime = {
          pluginId: manifest.id,
          sourceId: definition.id,
          name,
          shortName,
          palette: declared.mark?.palette,
          glyph: declared.mark?.glyph,
          profile: declared.profile,
          capabilities: definition.capabilities ?? {},
          getAvailability: definition.getAvailability,
        };
        onRegisterSource(rt);
        record.registeredSources = record.registeredSources.filter((s) => s.id !== definition.id);
        record.registeredSources.push({
          id: definition.id,
          name,
          shortName,
          capabilities: Object.keys(rt.capabilities),
          palette: rt.palette,
          glyph: rt.glyph,
          profile: rt.profile,
        });
        return {
          id: definition.id,
          changed: () => {
            const target = record.registeredSources.find((s) => s.id === definition.id);
            if (target) target.capabilities = Object.keys(rt.capabilities);
          },
        };
      },
      error: (code: string, message?: string, details?: unknown) => new SourceError(code, message, details),
    },
    net: {
      fetch: async (rawUrl: string | URL, init?: Record<string, unknown>) => {
        ensureActive();
        if (!permissions.has('net')) throw new SourceError('permission-denied', '插件未声明 net 权限');
        const urlObj = new URL(typeof rawUrl === 'string' ? rawUrl : rawUrl.toString());
        if (init?.query) {
          const q =
            init.query instanceof URLSearchParams
              ? init.query
              : new URLSearchParams(init.query as Record<string, string>);
          q.forEach((v, k) => urlObj.searchParams.set(k, v));
        }
        const finalUrl = urlObj.toString();
        if (!isHostAllowed(finalUrl, manifest.hosts)) {
          throw new SourceError('host-denied', `目标主机不在 plugin.json 白名单中: ${urlObj.hostname}`);
        }

        const headers = new Headers();
        if (init?.headers) {
          const h =
            init.headers instanceof Headers
              ? init.headers
              : new Headers(init.headers as Record<string, string>);
          h.forEach((v, k) => headers.set(k, v));
        }
        if (typeof init?.userAgent === 'string') headers.set('user-agent', init.userAgent);

        const useCookies = init?.cookies !== false;
        if (useCookies && !headers.has('cookie')) {
          const cookieHeader = cookieJar.headerForUrl(finalUrl);
          if (cookieHeader) headers.set('cookie', cookieHeader);
        }

        let body: BodyInit | undefined;
        if (init?.json !== undefined) {
          if (!headers.has('content-type')) headers.set('content-type', 'application/json');
          body = JSON.stringify(init.json);
        } else if (init?.form !== undefined) {
          if (!headers.has('content-type')) {
            headers.set('content-type', 'application/x-www-form-urlencoded');
          }
          const params =
            init.form instanceof URLSearchParams
              ? init.form
              : new URLSearchParams(init.form as Record<string, string>);
          body = params.toString();
        } else if (init?.body !== undefined && init.body !== null) {
          body =
            init.body instanceof URLSearchParams
              ? init.body.toString()
              : new Uint8Array(toBuffer(init.body as BytesLike));
        }

        const timeoutMs = Math.min(60_000, Math.max(1000, Number(init?.timeout) || DEFAULT_CALL_TIMEOUT_MS));
        const timeoutSignal = AbortSignal.timeout(timeoutMs);
        const signal = opts.abortSignal ? AbortSignal.any([timeoutSignal, opts.abortSignal]) : timeoutSignal;
        const res = await fetch(finalUrl, {
          method: (typeof init?.method === 'string' ? init.method : 'GET').toUpperCase(),
          headers,
          body,
          redirect: (init?.redirect as RequestRedirect | undefined) ?? 'follow',
          signal,
        });

        const setCookies = typeof res.headers.getSetCookie === 'function' ? res.headers.getSetCookie() : [];
        if (useCookies && setCookies.length > 0 && !opts.isDisposed?.()) {
          cookieJar.ingestSetCookieHeaders(res.url || finalUrl, setCookies);
          persistCookies();
        }

        const rawBuf = Buffer.from(await res.arrayBuffer());
        const contentType = res.headers.get('content-type') || '';
        const charsetMatch = /charset=([^\s;]+)/i.exec(contentType);
        const charset = charsetMatch ? charsetMatch[1]!.toLowerCase() : 'utf-8';

        return {
          status: res.status,
          statusText: res.statusText,
          ok: res.ok,
          url: res.url || finalUrl,
          redirected: res.redirected,
          headers: res.headers,
          setCookies,
          bytes: async () => new Uint8Array(rawBuf),
          arrayBuffer: async () => rawBuf.buffer.slice(rawBuf.byteOffset, rawBuf.byteOffset + rawBuf.byteLength),
          text: async () => {
            try {
              return new TextDecoder(charset).decode(rawBuf);
            } catch {
              return rawBuf.toString('utf8');
            }
          },
          json: async () => JSON.parse(rawBuf.toString('utf8')),
        };
      },
      cookies: {
        list: (domain?: string) => cookieJar.list(domain),
        get: (name: string, domain?: string) => cookieJar.get(name, domain),
        set: (cookie: PluginCookie) => {
          ensureActive();
          cookieJar.set(cookie);
          persistCookies();
        },
        remove: (name?: string, domain?: string) => {
          ensureActive();
          cookieJar.remove(name, domain);
          persistCookies();
        },
        clear: () => {
          ensureActive();
          cookieJar.clear();
          persistCookies();
        },
      },
      multipart: (fields: Array<{ name: string; value: BytesLike; filename?: string; contentType?: string }>) => {
        const boundary = '----CodaOmniBoundary' + crypto.randomBytes(8).toString('hex');
        const chunks: Buffer[] = [];
        for (const f of fields) {
          chunks.push(Buffer.from(`--${boundary}\r\n`));
          const disp = f.filename
            ? `Content-Disposition: form-data; name="${f.name}"; filename="${f.filename}"\r\n`
            : `Content-Disposition: form-data; name="${f.name}"\r\n`;
          chunks.push(Buffer.from(disp));
          if (f.contentType) chunks.push(Buffer.from(`Content-Type: ${f.contentType}\r\n`));
          chunks.push(Buffer.from('\r\n'));
          chunks.push(toBuffer(f.value));
          chunks.push(Buffer.from('\r\n'));
        }
        chunks.push(Buffer.from(`--${boundary}--\r\n`));
        return Buffer.concat(chunks);
      },
    },
    crypto: createHostCrypto(),
    codec: createHostCodec(),
    decrypt: {
      schemes: () => ({ audio: [], lyrics: [] }),
      lyrics: () => {
        throw new SourceError('unsupported', '当前桥接宿主暂未启用专有加密歌词解码');
      },
      lrcxTiming: () => () => null,
    },
    storage: {
      get: <T = unknown>(key: string, fallback?: T): T =>
        key in storageData ? (storageData[key] as T) : (fallback as T),
      set: (key: string, value: unknown) => {
        ensureActive();
        if (!permissions.has('storage')) throw new SourceError('permission-denied', '插件未声明 storage 权限');
        storageData[key] = value;
        persistStorage();
      },
      remove: (key: string) => {
        ensureActive();
        delete storageData[key];
        persistStorage();
      },
      keys: () => Object.keys(storageData).filter((k) => !k.startsWith('__coda_')),
    },
    secrets: {
      get: (slot: string) => secretsData[slot] ?? null,
      set: (slot: string, value: string | null) => {
        ensureActive();
        if (!permissions.has('secrets')) throw new SourceError('permission-denied', '插件未声明 secrets 权限');
        if (manifest.secrets && !manifest.secrets.includes(slot)) {
          throw new SourceError('permission-denied', `未声明的密钥槽位: ${slot}`);
        }
        if (value === null) delete secretsData[slot];
        else secretsData[slot] = value;
        persistSecrets();
      },
      remove: (slot: string) => {
        ensureActive();
        delete secretsData[slot];
        persistSecrets();
      },
      legacy: () => null,
    },
    ui: {
      openWebSession: async () => {
        throw new SourceError('unsupported', 'Web 端暂不支持嵌入式隔离登录窗，请使用扫码或原生桌面端登录');
      },
      openPage: async () => {
        throw new SourceError('unsupported', 'Web 端暂不支持后台 WebView 页面');
      },
      openExternal: async () => undefined,
      toast: (text: string) => onLog(manifest.id, 'info', [`[Toast] ${text}`]),
    },
    device: {
      platform: process.platform === 'win32' ? 'windows' : process.platform,
      osVersion: `Coda-Omni-Bridge/${process.version}`,
      appVersion: '0.2.0',
      language: 'zh-Hans',
      deviceId,
    },
    i18n: {
      language: () => 'zh-Hans',
      text: (key: string, values?: Record<string, string | number>) => {
        let tpl = locales[key] ?? key;
        if (values) {
          for (const [k, v] of Object.entries(values)) tpl = tpl.replaceAll(`{${k}}`, String(v));
        }
        return tpl;
      },
    },
    log: {
      debug: (...a: unknown[]) => onLog(manifest.id, 'debug', a),
      info: (...a: unknown[]) => onLog(manifest.id, 'info', a),
      warn: (...a: unknown[]) => onLog(manifest.id, 'warn', a),
      error: (...a: unknown[]) => onLog(manifest.id, 'error', a),
    },
  };
}

/** 在独立 VM 沙盒中加载并激活插件，返回可选的同步/异步清理函数 */
export async function activatePluginInSandbox(opts: ActivatePluginOptions): Promise<(() => unknown) | undefined> {
  const { manifest, directory, onLog } = opts;
  const mainPath = path.resolve(directory, manifest.main);
  if (!fs.existsSync(mainPath)) {
    throw new Error(`入口脚本不存在: ${manifest.main}`);
  }

  const code = fs.readFileSync(mainPath, 'utf8');
  const locales = loadLocales(directory, manifest);
  const codaHost = buildCodaHostObject(opts, locales);
  const sandboxModule = { exports: {} as Record<string, unknown> };

  const context = vm.createContext({
    module: sandboxModule,
    exports: sandboxModule.exports,
    console: {
      log: (...a: unknown[]) => onLog(manifest.id, 'info', a),
      info: (...a: unknown[]) => onLog(manifest.id, 'info', a),
      warn: (...a: unknown[]) => onLog(manifest.id, 'warn', a),
      error: (...a: unknown[]) => onLog(manifest.id, 'error', a),
      debug: (...a: unknown[]) => onLog(manifest.id, 'debug', a),
    },
    URL,
    URLSearchParams,
    TextEncoder,
    TextDecoder,
    Uint8Array,
    ArrayBuffer,
    DataView,
    Headers,
    atob: (s: string) => Buffer.from(s, 'base64').toString('binary'),
    btoa: (s: string) => Buffer.from(s, 'binary').toString('base64'),
    setTimeout,
    clearTimeout,
  });

  new vm.Script(code, { filename: `${manifest.id}/${manifest.main}` }).runInContext(context, { timeout: 5000 });

  const activate =
    (sandboxModule.exports.activate as ((coda: unknown) => unknown) | undefined) ??
    (typeof sandboxModule.exports === 'function'
      ? (sandboxModule.exports as unknown as (coda: unknown) => unknown)
      : undefined);

  if (typeof activate !== 'function') {
    throw new Error('插件入口未导出 activate(coda) 函数');
  }

  let timer: NodeJS.Timeout | undefined;
  const cleanup = await Promise.race([
    Promise.resolve(activate(codaHost)),
    new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error('插件 activate 超时（5s）')), 5000);
      timer.unref();
    }),
  ]).finally(() => {
    if (timer) clearTimeout(timer);
  });

  return typeof cleanup === 'function' ? (cleanup as () => unknown) : undefined;
}
