// Node Bridge 云端热更平台目录引导路由（与 Rust Bridge /api/bootstrap* 完全协议对齐）。

import fs from 'node:fs';
import path from 'node:path';
import type http from 'node:http';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import { type NodeAuthSessionStore, restoreNodeSavedSessions } from './authRoutes.js';

interface BootstrapCfg {
  repoUrl?: string;
}

function resolveRepoUrl(dataDir: string, pluginManager: PluginHostManager): string | null {
  const cfgPath = path.join(dataDir, 'bootstrap.json');
  try {
    if (fs.existsSync(cfgPath)) {
      const cfg = JSON.parse(fs.readFileSync(cfgPath, 'utf-8')) as BootstrapCfg;
      if (cfg.repoUrl?.trim()) return cfg.repoUrl.trim();
    }
  } catch {
    // 忽略损坏配置
  }
  const envUrl = process.env.CODA_BOOTSTRAP_REPO_URL?.trim();
  if (envUrl) return envUrl;
  return pluginManager.listRepoUrls()[0] ?? null;
}

async function fetchOrCachedFeed(dataDir: string, pluginManager: PluginHostManager, repoUrl: string) {
  const cachePath = path.join(dataDir, 'bootstrap-cache.json');
  try {
    const feed = await pluginManager.fetchRepoFeed(repoUrl);
    fs.writeFileSync(cachePath, JSON.stringify(feed, null, 2), 'utf-8');
    return feed;
  } catch (err) {
    if (fs.existsSync(cachePath)) {
      return JSON.parse(fs.readFileSync(cachePath, 'utf-8')) as Awaited<
        ReturnType<PluginHostManager['fetchRepoFeed']>
      >;
    }
    throw err;
  }
}

function enrichPlatforms(
  pluginManager: PluginHostManager,
  plugins: Array<Record<string, unknown>>
): Array<Record<string, unknown> & { id: string; url: string; installed: boolean; sha256?: string }> {
  const installedIds = new Set(pluginManager.listPlugins().map((p) => p.id));
  const activeIds = new Set(pluginManager.listSources().map((s) => s.id));
  return plugins
    .filter((item) => Boolean(item.id) && Boolean(item.url || item.downloadUrl))
    .map((item) => {
      const id = String(item.id);
      return {
        ...item,
        id,
        url: String(item.url || item.downloadUrl),
        sha256: item.sha256 ? String(item.sha256) : undefined,
        installed: installedIds.has(id) || activeIds.has(id),
      };
    });
}

export async function tryHandleBootstrapRoutes(
  method: string,
  pathname: string,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  dataDir: string,
  pluginManager: PluginHostManager,
  authStore: NodeAuthSessionStore,
  readJson: <T = Record<string, unknown>>(r: http.IncomingMessage) => Promise<T>,
  sendJson: (r: http.ServerResponse, status: number, payload: unknown) => void
): Promise<boolean> {
  if (method === 'GET' && pathname === '/api/bootstrap') {
    const repoUrl = resolveRepoUrl(dataDir, pluginManager);
    const connectedCount = pluginManager.listSources().length;
    if (!repoUrl) {
      sendJson(res, 200, {
        configured: false,
        repoUrl: null,
        catalogName: null,
        connectedCount,
        availablePlatforms: [],
      });
      return true;
    }
    try {
      const feed = await fetchOrCachedFeed(dataDir, pluginManager, repoUrl);
      sendJson(res, 200, {
        configured: true,
        repoUrl,
        catalogName: feed.name || '默认音乐平台目录',
        connectedCount,
        availablePlatforms: enrichPlatforms(pluginManager, (feed.plugins ?? []) as unknown as Array<Record<string, unknown>>),
      });
    } catch (err) {
      sendJson(res, 200, {
        configured: true,
        repoUrl,
        catalogName: '平台目录',
        connectedCount,
        availablePlatforms: [],
        error: err instanceof Error ? err.message : String(err),
      });
    }
    return true;
  }

  if (method === 'POST' && pathname === '/api/bootstrap/config') {
    const body = await readJson<{ repoUrl?: string }>(req);
    const repoUrl = (body.repoUrl || '').trim();
    if (!/^https?:\/\//i.test(repoUrl)) {
      sendJson(res, 400, { error: '请输入有效的 http/https 平台源地址' });
      return true;
    }
    const feed = await pluginManager.fetchRepoFeed(repoUrl);
    fs.writeFileSync(path.join(dataDir, 'bootstrap.json'), JSON.stringify({ repoUrl }, null, 2), 'utf-8');
    fs.writeFileSync(path.join(dataDir, 'bootstrap-cache.json'), JSON.stringify(feed, null, 2), 'utf-8');
    pluginManager.addRepoUrl(repoUrl);
    sendJson(res, 200, {
      configured: true,
      repoUrl,
      catalogName: feed.name || '音乐平台目录',
      connectedCount: pluginManager.listSources().length,
      availablePlatforms: enrichPlatforms(pluginManager, (feed.plugins ?? []) as unknown as Array<Record<string, unknown>>),
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/bootstrap/connect') {
    const body = await readJson<{ ids?: string[]; repoUrl?: string }>(req);
    const repoUrl = body.repoUrl?.trim() || resolveRepoUrl(dataDir, pluginManager);
    if (!repoUrl) {
      sendJson(res, 400, { error: '尚未配置默认平台源地址' });
      return true;
    }
    const feed = await fetchOrCachedFeed(dataDir, pluginManager, repoUrl);
    const list = enrichPlatforms(pluginManager, (feed.plugins ?? []) as unknown as Array<Record<string, unknown>>);
    const wanted = new Set(body.ids ?? []);
    const installed: string[] = [];
    const failed: Array<{ id: string; error: string }> = [];

    for (const item of list) {
      const id = String(item.id);
      if (wanted.size > 0 && !wanted.has(id)) continue;
      if (item.installed) {
        installed.push(id);
        continue;
      }
      try {
        const rec = await pluginManager.installFromUrl(item.url, item.sha256 ? String(item.sha256) : undefined);
        installed.push(rec.id);
      } catch (err) {
        failed.push({ id, error: err instanceof Error ? err.message : String(err) });
      }
    }
    await restoreNodeSavedSessions(pluginManager, authStore);
    sendJson(res, 200, { ok: true, installed, failed, connectedCount: pluginManager.listSources().length });
    return true;
  }

  return false;
}
