// Bridge 插件生命周期、订阅仓库、洛雪兼容脚本、日志与能力调用路由。

import type http from 'node:http';
import type { URL } from 'node:url';
import type { LxCustomSourceManager } from '../lx/lxRuntime.js';
import { isPluginMode } from '../runtime/pluginInstallJournal.js';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import { readBody, readJson, sendJson } from '../http/requestUtils.js';

export async function tryHandlePluginRoutes(
  method: string,
  pathname: string,
  url: URL,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  pluginManager: PluginHostManager,
  lxManager: LxCustomSourceManager
): Promise<boolean> {
  if (method === 'GET' && pathname === '/api/plugins') {
    sendJson(res, 200, { plugins: pluginManager.listPlugins() });
    return true;
  }
  if (method === 'POST' && pathname === '/api/plugins/install-zip') {
    const buf = await readBody(req);
    const expectedSha = url.searchParams.get('sha256') || undefined;
    const installed = await pluginManager.installFromZip(buf, expectedSha);
    sendJson(res, 200, { plugin: installed });
    return true;
  }
  if (method === 'POST' && pathname === '/api/plugins/install-url') {
    const body = await readJson<{ url: string; sha256?: string }>(req);
    const installed = await pluginManager.installFromUrl(body.url, body.sha256);
    sendJson(res, 200, { plugin: installed });
    return true;
  }
  if (method === 'POST' && pathname === '/api/plugins/install-dir') {
    const body = await readJson<{ directory: string }>(req);
    const installed = await pluginManager.installFromDirectory(body.directory, true);
    sendJson(res, 200, { plugin: installed });
    return true;
  }

  const iconMatch = /^\/api\/plugins\/([^/]+)\/icon$/.exec(pathname);
  if (method === 'GET' && iconMatch) {
    const icon = pluginManager.readPluginIcon(decodeURIComponent(iconMatch[1]!));
    if (!icon) {
      sendJson(res, 404, { error: '插件未提供本地图标资源' });
      return true;
    }
    res.writeHead(200, {
      'Access-Control-Allow-Origin': '*',
      'Content-Type': icon.mime,
      'Cache-Control': 'public, max-age=3600',
    });
    res.end(icon.bytes);
    return true;
  }

  const toggleMatch = /^\/api\/platforms\/([^/]+)\/toggle$/.exec(pathname);
  if (method === 'PATCH' && toggleMatch) {
    const id = decodeURIComponent(toggleMatch[1]!);
    const pid = pluginManager.findPluginIdBySource(id);
    if (!pid) {
      sendJson(res, 404, { error: `未找到已安装的平台插件: ${id}` });
      return true;
    }
    const body = await readJson<{ enabled?: unknown } | null>(req);
    if (typeof body?.enabled !== 'boolean') {
      sendJson(res, 400, { error: '插件启用状态无效' });
      return true;
    }
    await pluginManager.setPluginMode(pid, body.enabled ? 'enabled' : 'disabled');
    sendJson(res, 200, { ok: true, id, pluginId: pid, enabled: body.enabled });
    return true;
  }

  const modeMatch = /^\/api\/plugins\/([^/]+)\/mode$/.exec(pathname);
  if (method === 'PATCH' && modeMatch) {
    const body = await readJson<{ mode?: unknown } | null>(req);
    if (!isPluginMode(body?.mode)) {
      sendJson(res, 400, { error: '插件启用模式无效' });
      return true;
    }
    const updated = await pluginManager.setPluginMode(decodeURIComponent(modeMatch[1]!), body.mode);
    sendJson(res, 200, { plugin: updated });
    return true;
  }

  const pluginMatch = /^\/api\/plugins\/([^/]+)$/.exec(pathname);
  if (method === 'DELETE' && pluginMatch) {
    await pluginManager.uninstallPlugin(decodeURIComponent(pluginMatch[1]!));
    sendJson(res, 200, { ok: true });
    return true;
  }

  if (method === 'GET' && pathname === '/api/plugin-repos') {
    sendJson(res, 200, { repos: pluginManager.listRepoUrls() });
    return true;
  }
  if (method === 'POST' && pathname === '/api/plugin-repos') {
    const body = await readJson<{ url: string }>(req);
    sendJson(res, 200, { repos: pluginManager.addRepoUrl(body.url) });
    return true;
  }
  if (method === 'DELETE' && pathname === '/api/plugin-repos') {
    const body = await readJson<{ url: string }>(req);
    sendJson(res, 200, { repos: pluginManager.removeRepoUrl(body.url) });
    return true;
  }
  if (method === 'GET' && pathname === '/api/plugin-repos/fetch') {
    const target = url.searchParams.get('url');
    if (!target) {
      sendJson(res, 400, { error: '缺少 url 参数' });
      return true;
    }
    const feed = await pluginManager.fetchRepoFeed(target);
    sendJson(res, 200, { feed });
    return true;
  }

  if (method === 'GET' && pathname === '/api/lx-sources') {
    sendJson(res, 200, { sources: lxManager.list() });
    return true;
  }
  if (method === 'POST' && pathname === '/api/lx-sources') {
    const body = await readJson<{ code: string; filename?: string }>(req);
    const item = await lxManager.installScript(body.code, body.filename);
    sendJson(res, 200, { source: item });
    return true;
  }
  const lxMatch = /^\/api\/lx-sources\/([^/]+)$/.exec(pathname);
  if (method === 'PATCH' && lxMatch) {
    const body = await readJson<{ enabled: boolean }>(req);
    const item = await lxManager.setEnabled(decodeURIComponent(lxMatch[1]!), body.enabled);
    sendJson(res, 200, { source: item });
    return true;
  }
  if (method === 'DELETE' && lxMatch) {
    lxManager.remove(decodeURIComponent(lxMatch[1]!));
    sendJson(res, 200, { ok: true });
    return true;
  }

  if (method === 'GET' && pathname === '/api/logs') {
    const pid = url.searchParams.get('pluginId') || undefined;
    sendJson(res, 200, { logs: pluginManager.getLogs(pid) });
    return true;
  }

  if (method === 'GET' && pathname === '/api/sources') {
    sendJson(res, 200, { sources: pluginManager.listSources() });
    return true;
  }

  const invokeMatch = /^\/api\/sources\/([^/]+)\/invoke$/.exec(pathname);
  if (method === 'POST' && invokeMatch) {
    const sourceId = decodeURIComponent(invokeMatch[1]!);
    const body = await readJson<{ capability: string; method: string; args?: unknown[] }>(req);
    if (typeof body.capability !== 'string' || body.capability === 'auth@1') {
      sendJson(res, 403, { error: '请使用账号专用接口' });
      return true;
    }
    if (typeof body.method !== 'string' || body.method === 'postComment') {
      sendJson(res, 403, { error: '请使用曲目评论专用接口' });
      return true;
    }
    const result = await pluginManager.invokeCapability(
      sourceId,
      body.capability,
      body.method,
      body.args ?? []
    );
    sendJson(res, 200, { result });
    return true;
  }

  return false;
}
