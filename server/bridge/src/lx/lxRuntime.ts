// 洛雪音乐自定义音源脚本（globalThis.lx）兼容沙盒运行时（独立干净室实现）

import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import crypto from 'node:crypto';
import zlib from 'node:zlib';
import type { CustomLxSourceRecord, Quality, Song } from '@coda-omni/core';
import { formatArtists } from '@coda-omni/core';

interface LxScriptMeta {
  id: string;
  name: string;
  description?: string;
  version?: string;
  author?: string;
  enabled: boolean;
  installedAt: number;
  filename: string;
}

interface LoadedLxScript {
  meta: LxScriptMeta;
  supportedPlatforms: string[];
  requestHandler?: (payload: {
    source: string;
    action: string;
    info: { type: string; musicInfo: Record<string, unknown> };
  }) => Promise<string>;
  lastError?: string;
}

const QUALITY_TO_LX: Record<Quality, string> = {
  standard: '128k',
  higher: '192k',
  exhigh: '320k',
  lossless: 'flac',
  hires: 'flac24bit',
  jyeffect: 'flac24bit',
  sky: 'flac24bit',
  jymaster: 'flac24bit',
};

const SOURCE_TO_LX_CODE: Record<string, string> = {
  netease: 'wy',
  qq: 'tx',
  kugou: 'kg',
  kuwo: 'kw',
  migu: 'mg',
};

/** 从脚本头部注释解析 @name / @description / @version / @author */
function parseScriptHeader(code: string, fallbackName: string) {
  const pick = (tag: string) => {
    const m = new RegExp(`@${tag}\\s+([^\\r\\n*]+)`, 'i').exec(code);
    return m ? m[1]!.trim() : undefined;
  };
  return {
    name: pick('name') || fallbackName,
    description: pick('description'),
    version: pick('version') || '1.0.0',
    author: pick('author'),
  };
}

export class LxCustomSourceManager {
  private readonly scriptsDir: string;
  private readonly metaPath: string;
  private metas: LxScriptMeta[] = [];
  private loaded = new Map<string, LoadedLxScript>();

  constructor(dataDir: string) {
    this.scriptsDir = path.join(dataDir, 'lx-sources');
    this.metaPath = path.join(dataDir, 'lx-registry.json');
    fs.mkdirSync(this.scriptsDir, { recursive: true });
    if (fs.existsSync(this.metaPath)) {
      try {
        this.metas = JSON.parse(fs.readFileSync(this.metaPath, 'utf8')) as LxScriptMeta[];
      } catch {
        this.metas = [];
      }
    }
  }

  private save(): void {
    fs.writeFileSync(this.metaPath, JSON.stringify(this.metas, null, 2), 'utf8');
  }

  public async initialize(): Promise<void> {
    for (const meta of this.metas) {
      await this.loadScript(meta);
    }
  }

  public list(): CustomLxSourceRecord[] {
    return this.metas.map((m) => {
      const runtime = this.loaded.get(m.id);
      return {
        id: m.id,
        name: m.name,
        description: m.description,
        version: m.version,
        author: m.author,
        enabled: m.enabled,
        supportedPlatforms: runtime?.supportedPlatforms ?? [],
        installedAt: m.installedAt,
        lastError: runtime?.lastError,
      };
    });
  }

  public async installScript(code: string, filename = 'custom-source.js'): Promise<CustomLxSourceRecord> {
    const parsed = parseScriptHeader(code, filename.replace(/\.js$/i, ''));
    const id = 'lx-' + crypto.createHash('sha1').update(parsed.name + Date.now()).digest('hex').slice(0, 10);
    const savedFile = `${id}.js`;
    fs.writeFileSync(path.join(this.scriptsDir, savedFile), code, 'utf8');

    const meta: LxScriptMeta = {
      id,
      name: parsed.name,
      description: parsed.description,
      version: parsed.version,
      author: parsed.author,
      enabled: true,
      installedAt: Date.now(),
      filename: savedFile,
    };
    this.metas.push(meta);
    this.save();
    await this.loadScript(meta);
    return this.list().find((item) => item.id === id)!;
  }

  public async setEnabled(id: string, enabled: boolean): Promise<CustomLxSourceRecord | undefined> {
    const meta = this.metas.find((m) => m.id === id);
    if (!meta) return undefined;
    meta.enabled = enabled;
    this.save();
    if (enabled) await this.loadScript(meta);
    else this.loaded.delete(id);
    return this.list().find((item) => item.id === id);
  }

  public remove(id: string): void {
    const meta = this.metas.find((m) => m.id === id);
    this.metas = this.metas.filter((m) => m.id !== id);
    this.loaded.delete(id);
    this.save();
    if (meta) {
      const p = path.join(this.scriptsDir, meta.filename);
      if (fs.existsSync(p)) fs.unlinkSync(p);
    }
  }

  private async loadScript(meta: LxScriptMeta): Promise<void> {
    if (!meta.enabled) return;
    const filePath = path.join(this.scriptsDir, meta.filename);
    if (!fs.existsSync(filePath)) return;

    const code = fs.readFileSync(filePath, 'utf8');
    const entry: LoadedLxScript = { meta, supportedPlatforms: [] };
    this.loaded.set(meta.id, entry);

    const EVENT_NAMES = {
      request: 'request',
      inited: 'inited',
      updateAlert: 'updateAlert',
    };

    const lx = {
      EVENT_NAMES,
      version: '2.0.0',
      env: 'desktop',
      currentScriptInfo: {
        name: meta.name,
        description: meta.description ?? '',
        version: meta.version ?? '1.0.0',
        author: meta.author ?? '',
        rawScript: code,
      },
      on: (event: string, handler: LoadedLxScript['requestHandler']) => {
        if (event === EVENT_NAMES.request) entry.requestHandler = handler;
      },
      send: async (event: string, data: { sources?: Record<string, unknown> }) => {
        if (event === EVENT_NAMES.inited && data?.sources) {
          entry.supportedPlatforms = Object.keys(data.sources);
        }
      },
      request: (
        url: string,
        options: { method?: string; headers?: Record<string, string>; body?: unknown; timeout?: number },
        callback: (err: Error | null, resp: { statusCode: number; headers: Record<string, string>; body: unknown }, body: unknown) => void
      ) => {
        const controller = new AbortController();
        const timer = setTimeout(() => controller.abort(), options?.timeout ?? 15_000);
        fetch(url, {
          method: (options?.method || 'GET').toUpperCase(),
          headers: options?.headers,
          body: typeof options?.body === 'string'
            ? options.body
            : options?.body
              ? JSON.stringify(options.body)
              : undefined,
          signal: controller.signal,
        })
          .then(async (res) => {
            const text = await res.text();
            let parsedBody: unknown = text;
            try {
              parsedBody = JSON.parse(text);
            } catch {
              // 保留纯文本
            }
            const hdrs: Record<string, string> = {};
            res.headers.forEach((v, k) => {
              hdrs[k] = v;
            });
            callback(null, { statusCode: res.status, headers: hdrs, body: parsedBody }, parsedBody);
          })
          .catch((err) => callback(err instanceof Error ? err : new Error(String(err)), { statusCode: 0, headers: {}, body: null }, null))
          .finally(() => clearTimeout(timer));
        return () => controller.abort();
      },
      utils: {
        crypto: {
          md5: (s: string) => crypto.createHash('md5').update(s).digest('hex'),
          randomBytes: (size: number) => crypto.randomBytes(size),
          aesEncrypt: (buf: Buffer | string, mode: string, key: string, iv: string) => {
            const cipher = crypto.createCipheriv(mode, key, iv);
            return Buffer.concat([cipher.update(buf), cipher.final()]);
          },
          rsaEncrypt: (buf: Buffer | string, key: string) =>
            crypto.publicEncrypt({ key, padding: crypto.constants.RSA_NO_PADDING }, Buffer.from(buf)),
        },
        buffer: {
          from: (...args: Parameters<typeof Buffer.from>) => Buffer.from(...args),
          bufToString: (buf: Buffer, enc: BufferEncoding = 'utf8') => buf.toString(enc),
        },
        zlib: {
          inflate: (buf: Buffer) => Promise.resolve(zlib.inflateSync(buf)),
          deflate: (buf: Buffer) => Promise.resolve(zlib.deflateSync(buf)),
        },
      },
    };

    try {
      const ctx = vm.createContext({
        globalThis: {},
        lx,
        console,
        setTimeout,
        clearTimeout,
        URL,
        URLSearchParams,
      });
      (ctx.globalThis as Record<string, unknown>).lx = lx;
      new vm.Script(code, { filename: meta.filename }).runInContext(ctx, { timeout: 5000 });
      entry.lastError = undefined;
    } catch (err) {
      entry.lastError = err instanceof Error ? err.message : String(err);
    }
  }

  /** 尝试通过已启用的洛雪脚本解析指定歌曲播放链接 */
  public async resolveUrl(
    song: Song,
    quality: Quality
  ): Promise<{ url: string; quality: Quality; resolvedBy: string } | null> {
    const lxSource = SOURCE_TO_LX_CODE[song.sourceId] ?? song.sourceId;
    const lxQuality = QUALITY_TO_LX[quality] ?? '320k';

    for (const item of this.loaded.values()) {
      if (!item.meta.enabled || !item.requestHandler) continue;
      if (item.supportedPlatforms.length > 0 && !item.supportedPlatforms.includes(lxSource)) continue;
      try {
        let timeoutId: ReturnType<typeof setTimeout> | undefined;
        const url = await Promise.race([
          item.requestHandler({
            source: lxSource,
            action: 'musicUrl',
            info: {
              type: lxQuality,
              musicInfo: {
                songmid: song.id,
                id: song.id,
                name: song.title,
                singer: formatArtists(song.artists),
                interval: song.durationMs ? Math.round(song.durationMs / 1000) : 0,
                ...(song.data ?? {}),
              },
            },
          }),
          new Promise<string>((_, rej) => {
            timeoutId = setTimeout(() => rej(new Error('自定义音源请求超时')), 12_000);
            timeoutId.unref?.();
          }),
        ]).finally(() => {
          if (timeoutId !== undefined) clearTimeout(timeoutId);
        });
        if (typeof url === 'string' && /^https?:\/\//i.test(url)) {
          return { url, quality, resolvedBy: item.meta.name };
        }
      } catch {
        // 尝试下一个自定义源
      }
    }
    return null;
  }
}
