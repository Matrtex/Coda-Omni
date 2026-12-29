// 使用隔离的本机模拟目录验证更新提示、过期缓存、版本保护与升级回执。

import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { once } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createZipBuffer } from '../src/installer/zip.js';
import { isSafeExternalUrl } from '../src/http/requestUtils.js';
import { deriveFallbackDownloadUrls, PluginHostManager } from '../src/runtime/pluginHost.js';
import { createBridgeServer } from '../src/server.js';

test('刷新失败保留目录并明确过期，强制重装仍须核对真实版本', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-bootstrap-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir, allowLoopbackCatalog: true });
  const { port } = await bridge.start();
  const base = `http://127.0.0.1:${port}/api`;
  const id = 'sample-plugin';
  const manifest = {
    coda: 1,
    id,
    name: { 'zh-Hans': '模拟插件' },
    main: 'index.js',
    sources: [{ id: 'single', name: { 'zh-Hans': '模拟音源' }, requires: ['search@1'] }],
  };
  const script = `
    module.exports.activate = function (coda) {
      coda.sources.register({ id: 'single', capabilities: {
        'search@1': { searchSongs() { return { items: [] }; } }
      } });
    };
  `;
  let packageVersion = '1.0.0';
  let available = true;
  let version = '1.0.0';
  let downloads = 0;
  const buildPkg = () =>
    createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify({ ...manifest, version: packageVersion }) },
      { name: 'index.js', data: script },
    ]);
  let omitSha = false;
  const catalog = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      if (!available) res.writeHead(502).end();
      else {
        const sha256 = crypto.createHash('sha256').update(buildPkg()).digest('hex');
        const entry = omitSha
          ? { id, version, url: 'mock.codaplugin' }
          : { id, version, url: 'mock.codaplugin', sha256 };
        res.end(JSON.stringify({ plugins: [entry] }));
      }
    } else {
      downloads++;
      res.end(buildPkg());
    }
  });
  catalog.listen(0, '127.0.0.1');
  await once(catalog, 'listening');
  try {
    const address = catalog.address();
    assert.ok(address && typeof address !== 'string');
    const repoUrl = `http://127.0.0.1:${address.port}/catalog.json`;
    const post = (body: unknown) => ({
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
    const bootstrap = async (route = '', body?: unknown) => {
      const response = await fetch(`${base}/bootstrap${route}`, body ? post(body) : {});
      assert.equal(response.status, 200);
      return (await response.json()) as {
        stale: boolean;
        availablePlatforms: { id: string; updateAvailable: boolean; installedVersion: string }[];
        installed: string[];
        failed: { id: string; error: string }[];
        ok: boolean;
      };
    };
    const connect = (ids = [id]) => bootstrap('/connect', { ids, force: true });
    assert.equal((await bootstrap('/config', { repoUrl })).stale, false);
    const first = await connect();
    assert.deepEqual(first.failed, []);
    assert.deepEqual(first.installed, [id]);
    const mixed = await connect([id, 'missing']);
    assert.deepEqual(mixed.installed, [id]);
    assert.equal(mixed.failed[0]?.id, 'missing');
    assert.equal(mixed.ok, false);
    assert.equal(downloads, 2);

    version = '0.9.0';
    const old = await bootstrap('?refresh=true');
    assert.equal(old.availablePlatforms[0]?.updateAvailable, false);
    available = false;
    assert.equal((await bootstrap()).stale, false);
    const fallback = await bootstrap('?refresh=true');
    assert.equal(fallback.stale, true);
    assert.deepEqual(fallback.availablePlatforms, old.availablePlatforms);
    const blocked = await connect();
    assert.deepEqual(blocked.installed, []);
    assert.equal(blocked.failed[0]?.id, id);
    assert.equal(downloads, 2);

    version = '1.1.0';
    available = true;
    const next = await bootstrap('?refresh=true');
    assert.equal(next.stale, false);
    assert.equal(next.availablePlatforms[0]?.updateAvailable, true);
    const mismatch = await connect();
    assert.equal(mismatch.failed[0]?.id, id);
    assert.deepEqual(mismatch.installed, []);
    assert.equal((await bootstrap()).availablePlatforms[0]?.installedVersion, '1.0.0');

    packageVersion = version;
    const upgraded = await bootstrap('/connect', { ids: [id], force: false });
    assert.deepEqual(upgraded.installed, [id]);
    assert.deepEqual(upgraded.failed, []);
    const current = (await bootstrap()).availablePlatforms[0];
    assert.equal(current?.installedVersion, '1.1.0');
    assert.equal(current?.updateAvailable, false);

    // 缺失 SHA-256 时必须 fail-closed 拒绝安装。
    omitSha = true;
    const noSha = await connect();
    assert.deepEqual(noSha.installed, []);
    assert.match(noSha.failed[0]?.error ?? '', /SHA-256/);
    await assert.rejects(() => bridge.pluginManager.installFromUrl(`http://127.0.0.1:${address.port}/mock.codaplugin`, undefined), /SHA-256/);
    await assert.rejects(() => bridge.pluginManager.installFromUrl(`http://127.0.0.1:${address.port}/mock.codaplugin`, 'bad-sha'), /SHA-256/);

    // 含 query/userinfo 的 URL 禁止派生第三方镜像。
    assert.deepEqual(
      deriveFallbackDownloadUrls('https://cdn.jsdelivr.net/gh/demo/pack@main/dist/a.codaplugin?sig=secret'),
      []
    );
    assert.deepEqual(
      deriveFallbackDownloadUrls('https://user:pass@raw.githubusercontent.com/demo/pack/main/dist/a.codaplugin'),
      []
    );
  } finally {
    catalog.close();
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});

test('Node Bridge 默认阻断本地回环目录并返回 local_repo_blocked 引导', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-bootstrap-ssrf-'));
  fs.writeFileSync(
    path.join(dataDir, 'bootstrap.json'),
    JSON.stringify({ repoUrl: 'http://127.0.0.1:47900/catalog.json', disclaimerAccepted: true })
  );
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir });
  const { port } = await bridge.start();
  try {
    const res = await fetch(`http://127.0.0.1:${port}/api/bootstrap?refresh=1`);
    const body = (await res.json()) as { errorCode?: string; error?: string; stale?: boolean };
    assert.equal(body.stale, false);
    assert.equal(body.errorCode, 'local_repo_blocked');
    assert.match(body.error ?? '', /本地或内网地址/);
  } finally {
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});

test('Node Bridge 拦截 IPv4-mapped IPv6 与 30x 私网/超限重定向 SSRF', async () => {
  // 1. IPv4-mapped IPv6（点分与 hex 归一化形态）全部拦截，公网正常放行。
  for (const blocked of [
    'http://[::ffff:192.168.1.1]/catalog.json',
    'http://[::ffff:127.0.0.1]:47900/catalog.json',
    'http://[::ffff:10.0.0.1]/a.codaplugin',
    'http://[::ffff:169.254.169.254]/latest/meta-data/',
    'http://[::ffff:172.16.0.5]/internal',
    'http://[::ffff:100.64.0.1]/cgnat',
    'http://[::ffff:c0a8:101]/hex-mapped',
  ]) {
    assert.equal(isSafeExternalUrl(blocked), false, `应拦截 ${blocked}`);
  }
  assert.equal(isSafeExternalUrl('https://cdn.jsdelivr.net/gh/demo/pack@main/dist/catalog.json'), true);

  // 2. 30x 重定向跳往私网、IPv4-mapped IPv6、含凭据地址或超过最大跳数时全部 fail-closed。
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-bootstrap-redir-'));
  const pm = new PluginHostManager(dataDir, { allowLoopbackCatalog: true });
  const redirServer = http.createServer((req, res) => {
    if (req.url === '/to-private') {
      res.writeHead(302, { Location: 'http://192.168.1.10/secret.codaplugin' }).end();
    } else if (req.url === '/to-mapped') {
      res.writeHead(302, { Location: 'http://[::ffff:10.0.0.1]/secret.codaplugin' }).end();
    } else if (req.url === '/to-userinfo') {
      res.writeHead(302, { Location: 'https://user:pass@example.com/a.codaplugin' }).end();
    } else if (req.url === '/loop') {
      res.writeHead(302, { Location: '/loop' }).end();
    } else {
      res.writeHead(404).end();
    }
  });
  redirServer.listen(0, '127.0.0.1');
  await once(redirServer, 'listening');
  try {
    const addr = redirServer.address();
    assert.ok(addr && typeof addr !== 'string');
    const base = `http://127.0.0.1:${addr.port}`;
    const validSha = 'a'.repeat(64);
    await assert.rejects(() => pm.fetchRepoFeed(`${base}/to-private`), /SSRF/);
    await assert.rejects(() => pm.fetchRepoFeed(`${base}/to-mapped`), /SSRF/);
    await assert.rejects(() => pm.installFromUrl(`${base}/to-private`, validSha), /SSRF/);
    await assert.rejects(() => pm.installFromUrl(`${base}/to-userinfo`, validSha), /SSRF/);
    await assert.rejects(() => pm.fetchRepoFeed(`${base}/loop`), /重定向次数过多/);
  } finally {
    redirServer.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});

test('Node Bridge 强制更新支持 SHA-256 fail-closed 保留旧版、重试恢复与并发去重', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-force-'));
  let downloads = 0;
  let serveGoodSha = false;
  const makeZip = (version: string) =>
    createZipBuffer([
      {
        name: 'plugin.json',
        data: JSON.stringify({
          coda: 1,
          id: 'force-node',
          name: '强制更新测试插件',
          version,
          main: 'main.js',
          sources: [{ id: 'force-node', name: '强制更新测试插件', requires: ['search@1'] }],
        }),
      },
      {
        name: 'main.js',
        data: `module.exports.activate = (coda) => coda.sources.register({ id: 'force-node', capabilities: { 'search@1': { search: async () => ({ items: [] }) } } });`,
      },
    ]);
  const v1 = makeZip('1.0.0');
  const v2 = makeZip('1.2.0');
  const sha1 = crypto.createHash('sha256').update(v1).digest('hex');
  const sha2 = crypto.createHash('sha256').update(v2).digest('hex');
  let mode: 'v1' | 'v2' = 'v1';

  const hub = http.createServer(async (req, res) => {
    if (req.url === '/catalog.json') {
      const payload =
        mode === 'v1'
          ? { name: '测试目录', plugins: [{ id: 'force-node', name: '强制更新测试插件', version: '1.0.0', url: '/pkg.codaplugin', sha256: sha1 }] }
          : {
              name: '测试目录',
              plugins: [
                {
                  id: 'force-node',
                  name: '强制更新测试插件',
                  version: '1.2.0',
                  minVersion: '1.1.0',
                  required: true,
                  forceUpdate: true,
                  url: '/pkg.codaplugin',
                  sha256: serveGoodSha ? sha2 : '0'.repeat(64),
                },
              ],
            };
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify(payload));
      return;
    }
    downloads += 1;
    if (mode === 'v2' && serveGoodSha) {
      await new Promise((r) => setTimeout(r, 80));
    }
    res.writeHead(200, { 'content-type': 'application/zip' });
    res.end(mode === 'v1' ? v1 : v2);
  });
  hub.listen(0, '127.0.0.1');
  await once(hub, 'listening');
  const hubAddr = hub.address();
  assert.ok(hubAddr && typeof hubAddr !== 'string');

  const bridge = await createBridgeServer({ port: 0, dataDir: dir, allowLoopbackCatalog: true });
  const { port } = await bridge.start();
  const base = `http://127.0.0.1:${port}`;
  try {
    await fetch(`${base}/api/bootstrap/config`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ repoUrl: `http://127.0.0.1:${hubAddr.port}/catalog.json` }),
    });
    const conn = await (
      await fetch(`${base}/api/bootstrap/connect`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ ids: ['force-node'] }),
      })
    ).json();
    assert.equal(conn.ok, true);

    // 1. SHA-256 校验失败：fail-closed，保留旧版 v1.0.0
    mode = 'v2';
    serveGoodSha = false;
    const failed = await (
      await fetch(`${base}/api/plugins/force-update`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ refresh: true }),
      })
    ).json();
    assert.equal(failed.state, 'failed');
    assert.equal(failed.blocking, true);
    assert.equal(bridge.pluginManager.listPlugins()[0]?.manifest.version, '1.0.0');

    // 2. 修复摘要后并发 3 路重试：严格去重为单次下载并成功升至 v1.2.0
    serveGoodSha = true;
    downloads = 0;
    const results = await Promise.all(
      [0, 1, 2].map(() =>
        fetch(`${base}/api/plugins/force-update`, {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ refresh: true }),
        }).then((r) => r.json())
      )
    );
    for (const r of results) assert.equal(r.state, 'up_to_date');
    assert.equal(downloads, 1);
    assert.equal(bridge.pluginManager.listPlugins()[0]?.manifest.version, '1.2.0');

    // 3. 包内版本 (1.5.0) 高于目录声明 (1.3.0) 必须拒装，保留 v1.2.0
    const vHigher = makeZip('1.5.0');
    const shaHigher = crypto.createHash('sha256').update(vHigher).digest('hex');
    await assert.rejects(
      () =>
        bridge.pluginManager.installFromZip(vHigher, shaHigher, {
          id: 'force-node',
          version: '1.3.0',
          requireInstalled: true,
          preserveMode: true,
        }),
      /不一致/
    );
    assert.equal(bridge.pluginManager.listPlugins()[0]?.manifest.version, '1.2.0');

    // 4. 卸载后再次以 requireInstalled 提交强制更新绝不可复活插件
    await bridge.pluginManager.uninstallPlugin('force-node');
    await assert.rejects(
      () =>
        bridge.pluginManager.installFromZip(v2, sha2, {
          id: 'force-node',
          version: '1.2.0',
          requireInstalled: true,
          preserveMode: true,
        }),
      /被卸载/
    );
    assert.equal(bridge.pluginManager.listPlugins().length, 0);
  } finally {
    await bridge.close();
    hub.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
