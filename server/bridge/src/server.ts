// 本地/自托管 Node Bridge HTTP 服务主入口：装配插件运行时、认证会话与全部业务路由模块。

import http from 'node:http';
import path from 'node:path';
import { URL } from 'node:url';
import { SourceError } from '@coda-omni/core';
import { readJson, sendCorsPreflight, sendJson } from './http/requestUtils.js';
import { LxCustomSourceManager } from './lx/lxRuntime.js';
import { NodeAuthSessionStore, restoreNodeSavedSessions, tryHandleAuthRoutes } from './routes/authRoutes.js';
import { tryHandleBootstrapRoutes } from './routes/bootstrapRoutes.js';
import { NodePluginForceUpdater } from './routes/pluginForceUpdate.js';
import { tryHandleMediaRoutes } from './routes/mediaRoutes.js';
import { tryHandlePluginRoutes } from './routes/pluginRoutes.js';
import { tryHandleProxySyncRoutes } from './routes/proxySyncRoutes.js';
import { tryHandleUpdateRoutes } from './routes/updateRoutes.js';
import { PluginHostManager } from './runtime/pluginHost.js';

export interface BridgeServerOptions {
  port?: number;
  host?: string;
  dataDir?: string;
  allowLoopbackCatalog?: boolean;
}

export async function createBridgeServer(options: BridgeServerOptions = {}) {
  const dataDir = options.dataDir ?? path.resolve(process.cwd(), '.coda-omni-data');
  const syncPath = path.join(dataDir, 'sync-snapshot.json');
  const pluginManager = new PluginHostManager(dataDir, {
    allowLoopbackCatalog: Boolean(options.allowLoopbackCatalog),
  });
  const lxManager = new LxCustomSourceManager(dataDir);
  const authStore = new NodeAuthSessionStore(dataDir);
  const forceUpdater = new NodePluginForceUpdater();

  await pluginManager.initialize();
  await lxManager.initialize();
  await restoreNodeSavedSessions(pluginManager, authStore);

  const server = http.createServer(async (req, res) => {
    if (req.method === 'OPTIONS') {
      sendCorsPreflight(res);
      return;
    }

    const url = new URL(req.url || '/', `http://${req.headers.host || '127.0.0.1'}`);
    const pathname = url.pathname;
    const method = req.method || 'GET';

    try {
      if (method === 'GET' && pathname === '/api/health') {
        return sendJson(res, 200, {
          ok: true,
          name: 'Coda-Omni Bridge',
          version: '0.1.21',
          pluginOnlyMode: true,
          pluginForceUpdateV1: true,
          builtinPlatformCount: 0,
          pluginCount: pluginManager.listPlugins().length,
          sourceCount: pluginManager.listSources().length,
          lxSourceCount: lxManager.list().length,
        });
      }

      if (await tryHandlePluginRoutes(method, pathname, url, req, res, pluginManager, lxManager)) return;
      if (
        await tryHandleBootstrapRoutes(
          method,
          pathname,
          url,
          req,
          res,
          dataDir,
          pluginManager,
          authStore,
          readJson,
          sendJson,
          forceUpdater
        )
      ) {
        return;
      }
      if (await tryHandleAuthRoutes(method, url, req, res, pluginManager, authStore, readJson, sendJson)) return;
      if (await tryHandleMediaRoutes(method, pathname, url, req, res, pluginManager, lxManager, authStore)) return;
      if (await tryHandleProxySyncRoutes(method, pathname, url, req, res, syncPath)) return;
      if (await tryHandleUpdateRoutes(method, pathname, url, res)) return;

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
