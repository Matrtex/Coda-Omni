// 本地/自托管 Bridge HTTP 服务（提供插件调用、聚合搜索、音频与封面流代理、跨端同步）

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { URL } from 'node:url';
import type { AudioSource, LyricsPayload, Quality, Song, SyncSnapshot } from '@coda-omni/core';
import { formatArtists, QUALITY_ORDER, SourceError } from '@coda-omni/core';
import { PluginHostManager } from './runtime/pluginHost.js';
import { LxCustomSourceManager } from './lx/lxRuntime.js';

export interface BridgeServerOptions {
  port?: number;
  host?: string;
  dataDir?: string;
}

/** 拦截明显的内网/环回 SSRF 地址 */
function isSafeExternalUrl(raw: string): boolean {
  try {
    const u = new URL(raw);
    if (u.protocol !== 'http:' && u.protocol !== 'https:') return false;
    const h = u.hostname.toLowerCase();
    if (
      h === 'localhost' ||
      h === '127.0.0.1' ||
      h === '::1' ||
      h.startsWith('127.') ||
      h.startsWith('10.') ||
      h.startsWith('169.254.') ||
      h.startsWith('192.168.') ||
      /^172\.(1[6-9]|2\d|3[01])\./.test(h)
    ) {
      return false;
    }
    return true;
  } catch {
    return false;
  }
}

async function readBody(req: http.IncomingMessage, maxBytes = 25 * 1024 * 1024): Promise<Buffer> {
  const chunks: Buffer[] = [];
  let total = 0;
  for await (const chunk of req) {
    const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    total += buf.length;
    if (total > maxBytes) throw new Error('请求体超过大小限制');
    chunks.push(buf);
  }
  return Buffer.concat(chunks);
}

async function readJson<T = Record<string, unknown>>(req: http.IncomingMessage): Promise<T> {
  const buf = await readBody(req);
  if (buf.length === 0) return {} as T;
  return JSON.parse(buf.toString('utf8')) as T;
}

function sendJson(res: http.ServerResponse, status: number, payload: unknown): void {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'access-control-allow-origin': '*',
    'access-control-allow-methods': 'GET, POST, PUT, PATCH, DELETE, OPTIONS',
    'access-control-allow-headers': 'Content-Type, Range',
  });
  res.end(body);
}

/** 从公开免鉴权的 LRCLIB 社区歌词库回退检索歌词 */
async function fetchCommunityLyrics(song: Song): Promise<LyricsPayload | null> {
  try {
    const params = new URLSearchParams({
      track_name: song.title,
      artist_name: formatArtists(song.artists).split('/')[0]?.trim() || '',
    });
    if (song.durationMs) params.set('duration', String(Math.round(song.durationMs / 1000)));
    const res = await fetch(`https://lrclib.net/api/get?${params.toString()}`, {
      headers: { 'user-agent': 'Coda-Omni/0.1 (Noncommercial)' },
      signal: AbortSignal.timeout(8000),
    });
    if (!res.ok) return null;
    const data = (await res.json()) as {
      instrumental?: boolean;
      syncedLyrics?: string;
      plainLyrics?: string;
    };
    if (data.instrumental) return { instrumental: true, provider: 'LRCLIB' };
    if (data.syncedLyrics) return { lrc: data.syncedLyrics, provider: 'LRCLIB' };
    if (data.plainLyrics) return { lrc: data.plainLyrics, provider: 'LRCLIB' };
    return null;
  } catch {
    return null;
  }
}

export async function createBridgeServer(options: BridgeServerOptions = {}) {
  const dataDir = options.dataDir ?? path.resolve(process.cwd(), '.coda-omni-data');
  const syncPath = path.join(dataDir, 'sync-snapshot.json');
  const pluginManager = new PluginHostManager(dataDir);
  const lxManager = new LxCustomSourceManager(dataDir);

  await pluginManager.initialize();
  await lxManager.initialize();

  const server = http.createServer(async (req, res) => {
    // 统一 CORS 预检处理
    if (req.method === 'OPTIONS') {
      res.writeHead(204, {
        'access-control-allow-origin': '*',
        'access-control-allow-methods': 'GET, POST, PUT, PATCH, DELETE, OPTIONS',
        'access-control-allow-headers': 'Content-Type, Range',
      });
      res.end();
      return;
    }

    const url = new URL(req.url || '/', `http://${req.headers.host || '127.0.0.1'}`);
    const pathname = url.pathname;
    const method = req.method || 'GET';

    try {
      // 健康检查
      if (method === 'GET' && pathname === '/api/health') {
        return sendJson(res, 200, {
          ok: true,
          name: 'Coda-Omni Bridge',
          version: '0.1.0',
          pluginCount: pluginManager.listPlugins().length,
          sourceCount: pluginManager.listSources().length,
          lxSourceCount: lxManager.list().length,
        });
      }

      // === 插件管理 ===
      if (method === 'GET' && pathname === '/api/plugins') {
        return sendJson(res, 200, { plugins: pluginManager.listPlugins() });
      }
      if (method === 'POST' && pathname === '/api/plugins/install-zip') {
        const buf = await readBody(req);
        const expectedSha = url.searchParams.get('sha256') || undefined;
        const installed = await pluginManager.installFromZip(buf, expectedSha);
        return sendJson(res, 200, { plugin: installed });
      }
      if (method === 'POST' && pathname === '/api/plugins/install-url') {
        const body = await readJson<{ url: string; sha256?: string }>(req);
        const installed = await pluginManager.installFromUrl(body.url, body.sha256);
        return sendJson(res, 200, { plugin: installed });
      }
      if (method === 'POST' && pathname === '/api/plugins/install-dir') {
        const body = await readJson<{ directory: string }>(req);
        const installed = await pluginManager.installFromDirectory(body.directory, true);
        return sendJson(res, 200, { plugin: installed });
      }
      const modeMatch = /^\/api\/plugins\/([^/]+)\/mode$/.exec(pathname);
      if (method === 'PATCH' && modeMatch) {
        const body = await readJson<{ mode: 'enabled' | 'match-only' | 'disabled' }>(req);
        const updated = await pluginManager.setPluginMode(decodeURIComponent(modeMatch[1]!), body.mode);
        return sendJson(res, 200, { plugin: updated });
      }
      const pluginMatch = /^\/api\/plugins\/([^/]+)$/.exec(pathname);
      if (method === 'DELETE' && pluginMatch) {
        pluginManager.uninstallPlugin(decodeURIComponent(pluginMatch[1]!));
        return sendJson(res, 200, { ok: true });
      }

      // === 用户自定义插件源 ===
      if (method === 'GET' && pathname === '/api/plugin-repos') {
        return sendJson(res, 200, { repos: pluginManager.listRepoUrls() });
      }
      if (method === 'POST' && pathname === '/api/plugin-repos') {
        const body = await readJson<{ url: string }>(req);
        return sendJson(res, 200, { repos: pluginManager.addRepoUrl(body.url) });
      }
      if (method === 'DELETE' && pathname === '/api/plugin-repos') {
        const body = await readJson<{ url: string }>(req);
        return sendJson(res, 200, { repos: pluginManager.removeRepoUrl(body.url) });
      }
      if (method === 'GET' && pathname === '/api/plugin-repos/fetch') {
        const target = url.searchParams.get('url');
        if (!target) return sendJson(res, 400, { error: '缺少 url 参数' });
        const feed = await pluginManager.fetchRepoFeed(target);
        return sendJson(res, 200, { feed });
      }

      // === 洛雪自定义音源脚本 ===
      if (method === 'GET' && pathname === '/api/lx-sources') {
        return sendJson(res, 200, { sources: lxManager.list() });
      }
      if (method === 'POST' && pathname === '/api/lx-sources') {
        const body = await readJson<{ code: string; filename?: string }>(req);
        const item = await lxManager.installScript(body.code, body.filename);
        return sendJson(res, 200, { source: item });
      }
      const lxMatch = /^\/api\/lx-sources\/([^/]+)$/.exec(pathname);
      if (method === 'PATCH' && lxMatch) {
        const body = await readJson<{ enabled: boolean }>(req);
        const item = await lxManager.setEnabled(decodeURIComponent(lxMatch[1]!), body.enabled);
        return sendJson(res, 200, { source: item });
      }
      if (method === 'DELETE' && lxMatch) {
        lxManager.remove(decodeURIComponent(lxMatch[1]!));
        return sendJson(res, 200, { ok: true });
      }

      // === 运行日志 ===
      if (method === 'GET' && pathname === '/api/logs') {
        const pid = url.searchParams.get('pluginId') || undefined;
        return sendJson(res, 200, { logs: pluginManager.getLogs(pid) });
      }

      // === 音源与能力调用 ===
      if (method === 'GET' && pathname === '/api/sources') {
        return sendJson(res, 200, { sources: pluginManager.listSources() });
      }
      const invokeMatch = /^\/api\/sources\/([^/]+)\/invoke$/.exec(pathname);
      if (method === 'POST' && invokeMatch) {
        const sourceId = decodeURIComponent(invokeMatch[1]!);
        const body = await readJson<{ capability: string; method: string; args?: unknown[] }>(req);
        const result = await pluginManager.invokeCapability(
          sourceId,
          body.capability,
          body.method,
          body.args ?? []
        );
        return sendJson(res, 200, { result });
      }

      // === 聚合推荐（汇总已启用插件的推荐曲目与歌单，未安装插件时返回空列表） ===
      if (method === 'GET' && pathname === '/api/recommend') {
        const filterPlugin = url.searchParams.get('pluginId') || '';
        const targetSources = pluginManager
          .listSources()
          .filter((s) => s.mode === 'enabled' && s.capabilities.includes('recommend@1'))
          .filter((s) => !filterPlugin || s.id === filterPlugin);

        const tracks: Record<string, unknown>[] = [];
        const playlists: Record<string, unknown>[] = [];
        for (const src of targetSources) {
          try {
            const payload = (await pluginManager.invokeCapability(
              src.id,
              'recommend@1',
              'getHome',
              []
            )) as { songs?: Record<string, unknown>[]; tracks?: Record<string, unknown>[]; playlists?: Record<string, unknown>[] };
            for (const s of payload?.songs ?? payload?.tracks ?? []) {
              tracks.push({ ...s, sourceId: src.id, sourceName: src.name });
            }
            for (const p of payload?.playlists ?? []) {
              playlists.push({ ...p, sourceId: src.id, sourceName: src.name });
            }
          } catch {
            // 单个插件推荐失败不影响其余音源
          }
        }
        return sendJson(res, 200, { tracks, playlists });
      }

      // === 聚合搜索 ===
      if (method === 'POST' && pathname === '/api/aggregate/search') {
        const body = await readJson<{
          keyword: string;
          type?: 'songs' | 'albums' | 'artists' | 'playlists';
          sourceIds?: string[];
          limit?: number;
          offset?: number;
        }>(req);

        const searchType = body.type ?? 'songs';
        const methodMap = {
          songs: 'searchSongs',
          albums: 'searchAlbums',
          artists: 'searchArtists',
          playlists: 'searchPlaylists',
        } as const;
        const limit = body.limit ?? 20;
        const offset = body.offset ?? 0;

        const targetSources = pluginManager
          .listSources()
          .filter((s) => s.mode === 'enabled' && s.capabilities.includes('search@1'))
          .filter((s) => !body.sourceIds || body.sourceIds.length === 0 || body.sourceIds.includes(s.id));

        const results = await Promise.all(
          targetSources.map(async (src) => {
            try {
              const page = (await pluginManager.invokeCapability(
                src.id,
                'search@1',
                methodMap[searchType],
                [body.keyword, limit, offset]
              )) as { items?: Record<string, unknown>[]; total?: number; hasMore?: boolean };

              const items = (page?.items ?? []).map((item) => ({ ...item, sourceId: src.id }));
              return { sourceId: src.id, sourceName: src.name, items, total: page?.total, hasMore: page?.hasMore };
            } catch (err) {
              return {
                sourceId: src.id,
                sourceName: src.name,
                items: [],
                error: err instanceof Error ? err.message : String(err),
              };
            }
          })
        );

        return sendJson(res, 200, { results });
      }

      // === 统一音源解析（支持跨源换源与洛雪脚本回退） ===
      if (method === 'POST' && pathname === '/api/playback/resolve') {
        const body = await readJson<{ song: Song; quality?: Quality }>(req);
        const requestedQuality: Quality = body.quality ?? 'lossless';
        const song = body.song;

        // 1. 优先尝试歌曲原始来源插件
        const primaryRt = pluginManager.getSourceRuntime(song.sourceId);
        if (primaryRt && primaryRt.capabilities['playback.audio@1']) {
          const tiersToTry: Quality[] = [
            requestedQuality,
            ...QUALITY_ORDER.slice(0, QUALITY_ORDER.indexOf(requestedQuality)).reverse(),
          ];
          for (const tier of tiersToTry) {
            try {
              const audio = (await pluginManager.invokeCapability(
                song.sourceId,
                'playback.audio@1',
                'getAudioSource',
                [song, tier]
              )) as AudioSource;
              if (audio?.url) {
                return sendJson(res, 200, {
                  audio: { ...audio, quality: audio.quality ?? tier, resolvedBy: primaryRt.name },
                });
              }
            } catch {
              // 降级或进入回退
            }
          }
        }

        // 2. 尝试支持 foreignSongs 的换源插件
        for (const src of pluginManager.listSources()) {
          if (src.id === song.sourceId || !src.capabilities.includes('playback.audio@1')) continue;
          const rt = pluginManager.getSourceRuntime(src.id);
          const cap = rt?.capabilities['playback.audio@1'];
          if (!cap?.foreignSongs) continue;
          try {
            const audio = (await pluginManager.invokeCapability(src.id, 'playback.audio@1', 'getAudioSource', [
              {
                source: song.sourceId,
                id: song.id,
                data: song.data,
                title: song.title,
                artists: formatArtists(song.artists).split(' / '),
                album: typeof song.album === 'string' ? song.album : (song.album?.name ?? ''),
                durationMs: song.durationMs ?? 0,
              },
              requestedQuality,
            ])) as AudioSource;
            if (audio?.url) {
              return sendJson(res, 200, { audio: { ...audio, resolvedBy: src.name } });
            }
          } catch {
            // 继续尝试
          }
        }

        // 3. 尝试洛雪自定义音源脚本
        const lxAudio = await lxManager.resolveUrl(song, requestedQuality);
        if (lxAudio) {
          return sendJson(res, 200, { audio: lxAudio });
        }

        return sendJson(res, 404, { error: '未能从已启用的插件或自定义音源解析到可用音频流' });
      }

      // === 统一歌词解析（原平台插件 -> LRCLIB 公开社区歌词库回退） ===
      if (method === 'POST' && pathname === '/api/lyrics/resolve') {
        const body = await readJson<{ song: Song; allowCommunityFallback?: boolean }>(req);
        const song = body.song;

        const rt = pluginManager.getSourceRuntime(song.sourceId);
        if (rt && rt.capabilities['lyrics@1']) {
          try {
            const payload = (await pluginManager.invokeCapability(song.sourceId, 'lyrics@1', 'getLyrics', [
              song,
            ])) as LyricsPayload;
            if (payload && (payload.instrumental || payload.lrc || payload.main?.text)) {
              return sendJson(res, 200, { lyrics: { ...payload, provider: rt.name } });
            }
          } catch {
            // 降级回退
          }
        }

        if (body.allowCommunityFallback !== false) {
          const fallback = await fetchCommunityLyrics(song);
          if (fallback) return sendJson(res, 200, { lyrics: fallback });
        }

        return sendJson(res, 200, { lyrics: null });
      }

      // === 音频与封面流代理（支持 HTTP Range 断点拖拽） ===
      if (method === 'GET' && (pathname === '/api/proxy/audio' || pathname === '/api/proxy/image')) {
        const target = url.searchParams.get('url');
        if (!target || !isSafeExternalUrl(target)) {
          return sendJson(res, 400, { error: '无效或不允许的代理地址' });
        }
        const upstreamHeaders: Record<string, string> = {
          'user-agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36',
        };
        if (req.headers.range) upstreamHeaders.range = req.headers.range;
        const referer = url.searchParams.get('referer');
        if (referer && isSafeExternalUrl(referer)) upstreamHeaders.referer = referer;

        const upstream = await fetch(target, {
          headers: upstreamHeaders,
          signal: AbortSignal.timeout(30_000),
        });

        const forwardHeaders: Record<string, string> = {
          'access-control-allow-origin': '*',
          'cache-control': pathname === '/api/proxy/image' ? 'public, max-age=86400' : 'no-store',
        };
        for (const h of ['content-type', 'content-length', 'content-range', 'accept-ranges']) {
          const val = upstream.headers.get(h);
          if (val) forwardHeaders[h] = val;
        }
        res.writeHead(upstream.status, forwardHeaders);
        if (!upstream.body) {
          res.end();
          return;
        }
        const reader = upstream.body.getReader();
        while (true) {
          const { done, value } = await reader.read();
          if (done) break;
          res.write(value);
        }
        res.end();
        return;
      }

      // === 开放跨端数据同步（替代 iCloud） ===
      if (method === 'GET' && pathname === '/api/sync') {
        if (!fs.existsSync(syncPath)) {
          return sendJson(res, 200, { snapshot: null });
        }
        const snapshot = JSON.parse(fs.readFileSync(syncPath, 'utf8')) as SyncSnapshot;
        return sendJson(res, 200, { snapshot });
      }
      if (method === 'PUT' && pathname === '/api/sync') {
        const body = await readJson<{ snapshot: SyncSnapshot }>(req);
        if (!body.snapshot || body.snapshot.version !== 1) {
          return sendJson(res, 400, { error: '同步快照格式无效' });
        }
        fs.writeFileSync(syncPath, JSON.stringify(body.snapshot, null, 2), 'utf8');
        return sendJson(res, 200, { ok: true, updatedAt: body.snapshot.updatedAt });
      }

      sendJson(res, 404, { error: `接口不存在: ${method} ${pathname}` });
    } catch (err) {
      if (err instanceof SourceError) {
        return sendJson(res, 400, { code: err.code, error: err.message, details: err.details });
      }
      const message = err instanceof Error ? err.message : String(err);
      sendJson(res, 500, { error: message });
    }
  });

  const host = options.host ?? '127.0.0.1';
  const port = options.port ?? 4318;

  return {
    server,
    pluginManager,
    lxManager,
    start: () =>
      new Promise<{ host: string; port: number }>((resolve) => {
        server.listen(port, host, () => {
          const addr = server.address();
          const actualPort = typeof addr === 'object' && addr ? addr.port : port;
          resolve({ host, port: actualPort });
        });
      }),
    close: () =>
      new Promise<void>((resolve, reject) => {
        server.close((err) => (err ? reject(err) : resolve()));
      }),
  };
}
