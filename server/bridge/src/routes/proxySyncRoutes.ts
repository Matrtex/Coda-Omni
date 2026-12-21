// Bridge 音视频/封面流代理（支持 Range 与 SSRF 阻断）及跨端数据快照同步路由。

import fs from 'node:fs';
import type http from 'node:http';
import type { URL } from 'node:url';
import type { SyncSnapshot } from '@coda-omni/core';
import { isSafeExternalUrl, readJson, sendJson } from '../http/requestUtils.js';

export async function tryHandleProxySyncRoutes(
  method: string,
  pathname: string,
  url: URL,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  syncPath: string
): Promise<boolean> {
  if (method === 'GET' && (pathname === '/api/proxy/audio' || pathname === '/api/proxy/image')) {
    const target = url.searchParams.get('url');
    if (!target || !isSafeExternalUrl(target)) {
      sendJson(res, 400, { error: '无效或不允许的代理地址' });
      return true;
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
      return true;
    }
    const reader = upstream.body.getReader();
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      res.write(value);
    }
    res.end();
    return true;
  }

  if (method === 'GET' && pathname === '/api/sync') {
    if (!fs.existsSync(syncPath)) {
      sendJson(res, 200, { snapshot: null });
      return true;
    }
    const snapshot = JSON.parse(fs.readFileSync(syncPath, 'utf8')) as SyncSnapshot;
    sendJson(res, 200, { snapshot });
    return true;
  }

  if (method === 'PUT' && pathname === '/api/sync') {
    const body = await readJson<{ snapshot: SyncSnapshot }>(req);
    if (!body.snapshot || body.snapshot.version !== 1) {
      sendJson(res, 400, { error: '同步快照格式无效' });
      return true;
    }
    fs.writeFileSync(syncPath, JSON.stringify(body.snapshot, null, 2), 'utf8');
    sendJson(res, 200, { ok: true, updatedAt: body.snapshot.updatedAt });
    return true;
  }

  return false;
}
