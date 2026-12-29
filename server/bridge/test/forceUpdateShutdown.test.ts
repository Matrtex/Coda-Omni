// Node Bridge 强制更新停机顺序与超时 fail-closed 回归测试：验证先完整 await cleanup 再替换目录，超时中止替换并保留旧目录可用。

import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

function makePluginZip(id: string, version: string, mainJs: string): { buf: Buffer; sha: string } {
  const manifest = {
    coda: 1,
    id,
    name: `停机测试-${id}`,
    version,
    main: 'main.js',
    permissions: ['storage'],
    sources: [{ id, name: `停机测试-${id}`, requires: ['recommendations@1'] }],
  };
  const buf = createZipBuffer([
    { name: 'plugin.json', data: Buffer.from(JSON.stringify(manifest), 'utf8') },
    { name: 'main.js', data: Buffer.from(mainJs, 'utf8') },
  ]);
  const sha = crypto.createHash('sha256').update(buf).digest('hex');
  return { buf, sha };
}

test('Node Bridge 强制更新严格先 await 旧实例 cleanup 完成再替换目录', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-order-'));
  const v1 = makePluginZip(
    'node-order',
    '1.0.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-order',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版曲目', artists: ['测'] }] }; } } }
      });
      return async () => {
        await new Promise(r => setTimeout(r, 80));
        coda.storage.set('cleanupState', 'finished');
      };
    };`
  );
  const v2 = makePluginZip(
    'node-order',
    '1.2.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-order',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '新版曲目', artists: ['测'] }] }; } } }
      });
    };`
  );

  let current = { version: '1.0.0', pkg: v1 };
  const hub = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ name: '目录', plugins: [{ id: 'node-order', version: current.version, url: '/pkg.zip', sha256: current.pkg.sha }] }));
      return;
    }
    if (req.url === '/pkg.zip') {
      res.writeHead(200, { 'content-type': 'application/zip' });
      res.end(current.pkg.buf);
      return;
    }
    res.writeHead(404);
    res.end();
  });
  await new Promise<void>((resolve) => hub.listen(0, '127.0.0.1', resolve));
  const hubBase = `http://127.0.0.1:${(hub.address() as { port: number }).port}`;
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: dir, allowLoopbackCatalog: true });
  const { port } = await bridge.start();
  const base = `http://127.0.0.1:${port}`;

  try {
    await fetch(`${base}/api/bootstrap/config`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ repoUrl: `${hubBase}/catalog.json` }) });
    const conn = await (
      await fetch(`${base}/api/bootstrap/connect`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ids: ['node-order'] }) })
    ).json();
    assert.equal(conn.ok, true);

    let hookFired = false;
    let cleanedBeforeSwap = false;
    let diskVersionBeforeSwap = '';
    bridge.pluginManager.onBeforeSwapForTest = (pid) => {
      if (pid !== 'node-order') return;
      hookFired = true;
      const storageFile = path.join(dir, 'plugin-storage', 'node-order.json');
      const storageData = JSON.parse(fs.readFileSync(storageFile, 'utf8')) as { cleanupState?: string };
      cleanedBeforeSwap = storageData.cleanupState === 'finished';
      const diskManifest = JSON.parse(fs.readFileSync(path.join(dir, 'plugins', 'node-order', 'plugin.json'), 'utf8')) as { version: string };
      diskVersionBeforeSwap = diskManifest.version;
    };

    current = { version: '1.2.0', pkg: v2 };
    const upd = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(upd.state, 'up_to_date');
    assert.equal(hookFired, true);
    assert.equal(cleanedBeforeSwap, true, '目录替换前必须已完整 await 旧实例异步 cleanup');
    assert.equal(diskVersionBeforeSwap, '1.0.0', '停机确认完成时目录尚未切换，磁盘仍为旧版');

    const res = (await bridge.pluginManager.invokeCapability('node-order', 'recommendations@1', 'getRecommendations')) as {
      songs: Array<{ title: string }>;
    };
    assert.equal(res.songs[0]?.title, '新版曲目');
  } finally {
    await bridge.close();
    hub.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('Node Bridge 旧实例 cleanup 超时时中止替换并保留旧目录可用', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-timeout-'));
  const v1 = makePluginZip(
    'node-hang',
    '1.0.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-hang',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版仍可用', artists: ['测'] }] }; } } }
      });
      return () => new Promise(() => {});
    };`
  );
  const v2 = makePluginZip(
    'node-hang',
    '1.2.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-hang',
        capabilities: { 'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '不应生效', artists: ['测'] }] }; } } }
      });
    };`
  );

  let current = { version: '1.0.0', pkg: v1 };
  const hub = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ name: '目录', plugins: [{ id: 'node-hang', version: current.version, url: '/pkg.zip', sha256: current.pkg.sha }] }));
      return;
    }
    if (req.url === '/pkg.zip') {
      res.writeHead(200, { 'content-type': 'application/zip' });
      res.end(current.pkg.buf);
      return;
    }
    res.writeHead(404);
    res.end();
  });
  await new Promise<void>((resolve) => hub.listen(0, '127.0.0.1', resolve));
  const hubBase = `http://127.0.0.1:${(hub.address() as { port: number }).port}`;
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: dir, allowLoopbackCatalog: true });
  const { port } = await bridge.start();
  bridge.pluginManager.setUnloadTimeoutForTest(150);
  const base = `http://127.0.0.1:${port}`;

  try {
    await fetch(`${base}/api/bootstrap/config`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ repoUrl: `${hubBase}/catalog.json` }) });
    const conn = await (
      await fetch(`${base}/api/bootstrap/connect`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ids: ['node-hang'] }) })
    ).json();
    assert.equal(conn.ok, true);

    let swapAttempted = false;
    bridge.pluginManager.onBeforeSwapForTest = () => {
      swapAttempted = true;
    };

    current = { version: '1.2.0', pkg: v2 };
    const upd = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(upd.state, 'failed');
    assert.match(String(upd.items?.[0]?.error ?? ''), /超时/);
    assert.equal(swapAttempted, false, 'cleanup 超时绝不可执行目录改名替换');

    const diskManifest = JSON.parse(fs.readFileSync(path.join(dir, 'plugins', 'node-hang', 'plugin.json'), 'utf8')) as { version: string };
    assert.equal(diskManifest.version, '1.0.0');
    const staleStaging = fs.readdirSync(path.join(dir, 'plugins')).some((n) => n.startsWith('.staging-'));
    assert.equal(staleStaging, false, '超时中止后必须清理暂存目录');

    const res = (await bridge.pluginManager.invokeCapability('node-hang', 'recommendations@1', 'getRecommendations')) as {
      songs: Array<{ title: string }>;
    };
    assert.equal(res.songs[0]?.title, '旧版仍可用', '停机超时后旧目录与旧实例必须保持可用');
  } finally {
    await bridge.close();
    hub.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
