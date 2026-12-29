// Node Bridge 强制更新停机顺序、单例停机 Promise、在途任务隔离、防旧回调写状态与防重复 cleanup 回归测试。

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
    sources: [{ id, name: `停机测试-${id}`, requires: ['recommendations@1', 'auth@1'] }],
  };
  const buf = createZipBuffer([
    { name: 'plugin.json', data: Buffer.from(JSON.stringify(manifest), 'utf8') },
    { name: 'main.js', data: Buffer.from(mainJs, 'utf8') },
  ]);
  const sha = crypto.createHash('sha256').update(buf).digest('hex');
  return { buf, sha };
}

function createGate<T = void>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((r) => {
    resolve = r;
  });
  return { promise, resolve };
}

test('Node Bridge 强制更新严格先 await 旧实例 cleanup 完成再替换目录', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-order-'));
  const v1 = makePluginZip(
    'node-order',
    '1.0.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-order',
        capabilities: {
          'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版曲目', artists: ['测'] }] }; } },
          'auth@1': {}
        }
      });
      return async () => {
        await new Promise(r => setTimeout(r, 80));
        coda.log.info('__CLEANUP_FINISHED__');
      };
    };`
  );
  const v2 = makePluginZip(
    'node-order',
    '1.2.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-order',
        capabilities: {
          'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '新版曲目', artists: ['测'] }] }; } },
          'auth@1': {}
        }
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
      cleanedBeforeSwap = bridge.pluginManager.getLogs('node-order').some((l) => l.message.includes('__CLEANUP_FINISHED__'));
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

test('Node Bridge 固定在途任务与单例停机：多次重试不重入 cleanup、拦截新调用与旧回调写状态，退出后才允许切换', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-pinned-'));
  const v1 = makePluginZip(
    'node-pinned',
    '1.0.0',
    `module.exports.activate = coda => {
      let hooks = null;
      coda.sources.register({
        id: 'node-pinned',
        capabilities: {
          'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版内容', artists: ['测'] }] }; } },
          'auth@1': {
            configure(h) { hooks = h; return { ok: true }; },
            async holdCall(h) {
              h.onEnter();
              await h.waitRelease();
              try {
                coda.storage.set('staleKey', 'polluted');
                h.onStaleWriteResult('WROTE');
              } catch (e) {
                h.onStaleWriteResult(String(e && e.message ? e.message : e));
              }
              return { done: true };
            }
          }
        }
      });
      return async () => {
        if (hooks) {
          hooks.onCleanupCall();
          await hooks.waitCleanup();
        }
      };
    };`
  );
  const v2 = makePluginZip(
    'node-pinned',
    '1.2.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-pinned',
        capabilities: {
          'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '新版内容', artists: ['测'] }] }; } },
          'auth@1': {}
        }
      });
    };`
  );

  let current = { version: '1.0.0', pkg: v1 };
  const hub = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ name: '目录', plugins: [{ id: 'node-pinned', version: current.version, url: '/pkg.zip', sha256: current.pkg.sha }] }));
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
  bridge.pluginManager.setUnloadTimeoutForTest(120);
  const base = `http://127.0.0.1:${port}`;

  try {
    await fetch(`${base}/api/bootstrap/config`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ repoUrl: `${hubBase}/catalog.json` }) });
    const conn = await (
      await fetch(`${base}/api/bootstrap/connect`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ids: ['node-pinned'] }) })
    ).json();
    assert.equal(conn.ok, true);

    let cleanupCalls = 0;
    let staleWriteResult = '';
    const enterGate = createGate();
    const callGate = createGate();
    const cleanupGate = createGate();

    await bridge.pluginManager.invokeCapability('node-pinned', 'auth@1', 'configure', [
      {
        onCleanupCall: () => { cleanupCalls += 1; },
        waitCleanup: () => cleanupGate.promise,
      },
    ]);

    // 1. 同步信号固定旧在途调用处于运行中
    const inFlight = bridge.pluginManager.invokeCapability('node-pinned', 'auth@1', 'holdCall', [
      {
        onEnter: () => enterGate.resolve(),
        waitRelease: () => callGate.promise,
        onStaleWriteResult: (r: string) => { staleWriteResult = r; },
      },
    ]);
    await enterGate.promise;

    let swapAttempted = false;
    bridge.pluginManager.onBeforeSwapForTest = () => { swapAttempted = true; };

    // 2. 连续触发第 1 次与第 2 次更新：旧调用仍在途，均必须超时失败、保留旧目录、不重入 cleanup
    current = { version: '1.2.0', pkg: v2 };
    for (const round of [1, 2]) {
      const upd = await (
        await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
      ).json();
      assert.equal(upd.state, 'failed', `第 ${round} 次更新在旧在途任务未退出时必须失败`);
      assert.match(String(upd.items?.[0]?.error ?? ''), /超时/);
      assert.equal(swapAttempted, false, `第 ${round} 次更新绝不可替换目录`);
      assert.equal(cleanupCalls, 1, `第 ${round} 次重试必须共享同一停机 Promise，禁止重复调用 cleanup`);
      const diskManifest = JSON.parse(fs.readFileSync(path.join(dir, 'plugins', 'node-pinned', 'plugin.json'), 'utf8')) as { version: string };
      assert.equal(diskManifest.version, '1.0.0');
      assert.ok(fs.readFileSync(path.join(dir, 'plugins', 'node-pinned', 'main.js'), 'utf8').includes('旧版内容'));
    }

    // 停机开始后新调用与停用/卸载/重启均被阻断
    await assert.rejects(() => bridge.pluginManager.invokeCapability('node-pinned', 'recommendations@1', 'getRecommendations'));
    await assert.rejects(() => bridge.pluginManager.setPluginMode('node-pinned', 'disabled'), /超时/);
    await assert.rejects(() => bridge.pluginManager.uninstallPlugin('node-pinned'), /超时/);
    assert.equal(cleanupCalls, 1, '停用/卸载重试同样不得重入 cleanup');

    // 3. 放行在途调用但暂不放行 cleanup：验证旧回调写 storage 被阻断，且第 3 次更新仍不切换目录
    callGate.resolve();
    await inFlight;
    assert.match(staleWriteResult, /停机/, '停机后的旧回调绝不可写入持久化 storage');
    const storageFile = path.join(dir, 'plugin-storage', 'node-pinned.json');
    if (fs.existsSync(storageFile)) {
      const stored = JSON.parse(fs.readFileSync(storageFile, 'utf8')) as Record<string, unknown>;
      assert.equal(stored.staleKey, undefined, '旧回调污染键值不得落盘');
    }

    const upd3 = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(upd3.state, 'failed');
    assert.equal(cleanupCalls, 1);
    assert.equal(swapAttempted, false);

    // 4. 放行 cleanup 完成：全部旧任务与清理真正结束后，第 4 次更新成功切换并生效 v1.2.0
    cleanupGate.resolve();
    await new Promise((r) => setTimeout(r, 20));
    const upd4 = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(upd4.state, 'up_to_date');
    assert.equal(swapAttempted, true);
    assert.equal(cleanupCalls, 1, '整个生命周期旧 cleanup 至多执行一次');

    const rec = (await bridge.pluginManager.invokeCapability('node-pinned', 'recommendations@1', 'getRecommendations')) as {
      songs: Array<{ title: string }>;
    };
    assert.equal(rec.songs[0]?.title, '新版内容');
  } finally {
    await bridge.close();
    hub.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('Node Bridge 调用跨过 3s 超时后底层 Promise 仍在途：即使 cleanup 已完成仍阻止替换目录', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-call-timeout-'));
  const v1 = makePluginZip(
    'node-call-to',
    '1.0.0',
    `module.exports.activate = coda => {
      let onCleanup = null;
      coda.sources.register({
        id: 'node-call-to',
        capabilities: {
          'recommendations@1': { async getRecommendations() { return { songs: [{ id: '1', title: '旧版', artists: ['测'] }] }; } },
          'auth@1': {
            configure(fn) { onCleanup = fn; return { ok: true }; },
            async holdCall(h) {
              h.onEnter();
              await h.waitRelease();
              return { ok: true };
            }
          }
        }
      });
      return () => { if (onCleanup) onCleanup(); };
    };`
  );
  const v2 = makePluginZip(
    'node-call-to',
    '1.2.0',
    `module.exports.activate = coda => {
      coda.sources.register({
        id: 'node-call-to',
        capabilities: {
          'recommendations@1': { async getRecommendations() { return { songs: [{ id: '2', title: '新版', artists: ['测'] }] }; } },
          'auth@1': {}
        }
      });
    };`
  );

  let current = { version: '1.0.0', pkg: v1 };
  const hub = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(JSON.stringify({ name: '目录', plugins: [{ id: 'node-call-to', version: current.version, url: '/pkg.zip', sha256: current.pkg.sha }] }));
      return;
    }
    res.writeHead(200, { 'content-type': 'application/zip' });
    res.end(current.pkg.buf);
  });
  await new Promise<void>((resolve) => hub.listen(0, '127.0.0.1', resolve));
  const hubBase = `http://127.0.0.1:${(hub.address() as { port: number }).port}`;
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: dir, allowLoopbackCatalog: true });
  const { port } = await bridge.start();
  bridge.pluginManager.setUnloadTimeoutForTest(120);
  const base = `http://127.0.0.1:${port}`;

  try {
    await fetch(`${base}/api/bootstrap/config`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ repoUrl: `${hubBase}/catalog.json` }) });
    const conn = await (
      await fetch(`${base}/api/bootstrap/connect`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ids: ['node-call-to'] }) })
    ).json();
    assert.equal(conn.ok, true);

    let cleanupCalls = 0;
    const enterGate = createGate();
    const callGate = createGate();
    await bridge.pluginManager.invokeCapability('node-call-to', 'auth@1', 'configure', [() => { cleanupCalls += 1; }]);

    // 底层 Promise 阻塞并跨过 3s 调用超时：调用方虽超时拒错，但底层 Promise 仍在追踪集合中。
    const callProm = bridge.pluginManager.invokeCapability(
      'node-call-to',
      'auth@1',
      'holdCall',
      [{ onEnter: () => enterGate.resolve(), waitRelease: () => callGate.promise }],
      3_000
    );
    await enterGate.promise;
    await assert.rejects(() => callProm, /超时/);

    let swapAttempted = false;
    bridge.pluginManager.onBeforeSwapForTest = () => { swapAttempted = true; };
    current = { version: '1.2.0', pkg: v2 };

    // cleanup 立即完成，但底层旧调用仍阻塞：第 1 次与第 2 次重试均必须失败且保留旧目录 v1.0.0。
    for (const round of [1, 2]) {
      const upd = await (
        await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
      ).json();
      assert.equal(upd.state, 'failed', `跨过 3s 超时后第 ${round} 次重试仍必须失败`);
      assert.equal(swapAttempted, false);
      assert.equal(cleanupCalls, 1);
      const diskManifest = JSON.parse(fs.readFileSync(path.join(dir, 'plugins', 'node-call-to', 'plugin.json'), 'utf8')) as { version: string };
      assert.equal(diskManifest.version, '1.0.0');
    }

    // 释放底层 Promise 真正 settled 后重试才允许切换目录。
    callGate.resolve();
    await new Promise((r) => setTimeout(r, 30));
    const okUpd = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(okUpd.state, 'up_to_date');
    assert.equal(swapAttempted, true);
  } finally {
    await bridge.close();
    hub.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('Node Bridge cleanup 立即拒绝、超时后拒绝（含空字符串 reject）均保留失败态不误返成功，且激活抛错撤销已注册来源', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-node-cleanup-rej-'));
  const makeRej = (id: string, delayed: boolean, emptyReason = false) =>
    makePluginZip(
      id,
      '1.0.0',
      `module.exports.activate = coda => {
        let gate = null;
        let onCall = null;
        coda.sources.register({
          id: '${id}',
          capabilities: {
            'recommendations@1': { async getRecommendations() { return { songs: [] }; } },
            'auth@1': { configure(cfg) { gate = cfg.gate; onCall = cfg.onCall; return { ok: true }; } }
          }
        });
        return async () => {
          if (onCall) onCall();
          ${delayed ? 'if (gate) await gate;' : ''}
          ${emptyReason ? 'return Promise.reject("");' : `throw new Error('cleanup 拒绝-${id}');`}
        };
      };`
    );

  const immV1 = makeRej('rej-imm', false, false);
  const immV2 = makePluginZip('rej-imm', '1.2.0', `module.exports.activate = coda => { coda.sources.register({ id: 'rej-imm', capabilities: { 'recommendations@1': {}, 'auth@1': {} } }); };`);
  const delV1 = makeRej('rej-del', true, false);
  const delV2 = makePluginZip('rej-del', '1.2.0', `module.exports.activate = coda => { coda.sources.register({ id: 'rej-del', capabilities: { 'recommendations@1': {}, 'auth@1': {} } }); };`);
  const emptyImmV1 = makeRej('rej-empty-imm', false, true);
  const emptyImmV2 = makePluginZip('rej-empty-imm', '1.2.0', `module.exports.activate = coda => { coda.sources.register({ id: 'rej-empty-imm', capabilities: { 'recommendations@1': {}, 'auth@1': {} } }); };`);
  const emptyDelV1 = makeRej('rej-empty-del', true, true);
  const emptyDelV2 = makePluginZip('rej-empty-del', '1.2.0', `module.exports.activate = coda => { coda.sources.register({ id: 'rej-empty-del', capabilities: { 'recommendations@1': {}, 'auth@1': {} } }); };`);

  let pkgs: Record<string, { version: string; pkg: { buf: Buffer; sha: string } }> = {
    'rej-imm': { version: '1.0.0', pkg: immV1 },
    'rej-del': { version: '1.0.0', pkg: delV1 },
    'rej-empty-imm': { version: '1.0.0', pkg: emptyImmV1 },
    'rej-empty-del': { version: '1.0.0', pkg: emptyDelV1 },
  };
  const hub = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(
        JSON.stringify({
          name: '目录',
          plugins: Object.entries(pkgs).map(([id, v]) => ({ id, version: v.version, url: `/${id}.zip`, sha256: v.pkg.sha })),
        })
      );
      return;
    }
    const id = (req.url || '').replace(/^\//, '').replace(/\.zip$/, '');
    const entry = pkgs[id];
    if (!entry) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'content-type': 'application/zip' });
    res.end(entry.pkg.buf);
  });
  await new Promise<void>((resolve) => hub.listen(0, '127.0.0.1', resolve));
  const hubBase = `http://127.0.0.1:${(hub.address() as { port: number }).port}`;
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: dir, allowLoopbackCatalog: true });
  const { port } = await bridge.start();
  bridge.pluginManager.setUnloadTimeoutForTest(120);
  const base = `http://127.0.0.1:${port}`;

  try {
    await fetch(`${base}/api/bootstrap/config`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ repoUrl: `${hubBase}/catalog.json` }) });
    const conn = await (
      await fetch(`${base}/api/bootstrap/connect`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ids: ['rej-imm', 'rej-del', 'rej-empty-imm', 'rej-empty-del'] }) })
    ).json();
    assert.equal(conn.ok, true);

    let immCalls = 0, delCalls = 0, emptyImmCalls = 0, emptyDelCalls = 0;
    const delGate = createGate();
    const emptyDelGate = createGate();
    await bridge.pluginManager.invokeCapability('rej-imm', 'auth@1', 'configure', [{ onCall: () => { immCalls += 1; } }]);
    await bridge.pluginManager.invokeCapability('rej-del', 'auth@1', 'configure', [{ onCall: () => { delCalls += 1; }, gate: delGate.promise }]);
    await bridge.pluginManager.invokeCapability('rej-empty-imm', 'auth@1', 'configure', [{ onCall: () => { emptyImmCalls += 1; } }]);
    await bridge.pluginManager.invokeCapability('rej-empty-del', 'auth@1', 'configure', [{ onCall: () => { emptyDelCalls += 1; }, gate: emptyDelGate.promise }]);

    let swapAttempted = false;
    bridge.pluginManager.onBeforeSwapForTest = () => { swapAttempted = true; };

    // 1. 立即拒绝（含空字符串 reject）：第 1 次和第 2 次重试均必须失败且保留旧目录 v1.0.0
    pkgs['rej-imm'] = { version: '1.2.0', pkg: immV2 };
    pkgs['rej-empty-imm'] = { version: '1.2.0', pkg: emptyImmV2 };
    for (const round of [1, 2]) {
      const upd = await (
        await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
      ).json();
      assert.equal(upd.state, 'failed', `立即拒绝第 ${round} 次必须失败`);
      assert.equal(swapAttempted, false);
      assert.equal(immCalls, 1);
      assert.equal(emptyImmCalls, 1);
      for (const pid of ['rej-imm', 'rej-empty-imm']) {
        const dm = JSON.parse(fs.readFileSync(path.join(dir, 'plugins', pid, 'plugin.json'), 'utf8')) as { version: string };
        assert.equal(dm.version, '1.0.0');
      }
      const emptyItem = (upd.items as Array<{ id: string; error?: string }>).find((i) => i.id === 'rej-empty-imm');
      assert.match(String(emptyItem?.error ?? ''), /未知清理异常/);
    }

    // 2. 超时后延迟拒绝（含空字符串 reject）：首次超时 -> 随后 cleanup 拒绝 -> 再次重试仍必须失败且不替换目录
    pkgs['rej-del'] = { version: '1.2.0', pkg: delV2 };
    pkgs['rej-empty-del'] = { version: '1.2.0', pkg: emptyDelV2 };
    const delFirst = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(delFirst.state, 'failed');
    assert.equal(delCalls, 1);
    assert.equal(emptyDelCalls, 1);
    delGate.resolve();
    emptyDelGate.resolve();
    await new Promise((r) => setTimeout(r, 40));
    const delRetry = await (
      await fetch(`${base}/api/plugins/force-update`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ refresh: true }) })
    ).json();
    assert.equal(delRetry.state, 'failed', '超时后 cleanup 拒绝（含空字符串）后的重试绝不可误返成功');
    assert.equal(swapAttempted, false);
    assert.equal(delCalls, 1);
    assert.equal(emptyDelCalls, 1);
    for (const pid of ['rej-del', 'rej-empty-del']) {
      const dmDel = JSON.parse(fs.readFileSync(path.join(dir, 'plugins', pid, 'plugin.json'), 'utf8')) as { version: string };
      assert.equal(dmDel.version, '1.0.0');
    }
    const emptyDelItem = (delRetry.items as Array<{ id: string; error?: string }>).find((i) => i.id === 'rej-empty-del');
    assert.match(String(emptyDelItem?.error ?? ''), /未知清理异常/);

    // 3. 激活在注册来源后抛错：必须撤销本次已注册来源
    const halfReg = makePluginZip(
      'half-reg',
      '1.0.0',
      `module.exports.activate = coda => {
        coda.sources.register({ id: 'half-reg', capabilities: { 'recommendations@1': {}, 'auth@1': {} } });
        throw new Error('注册后抛错');
      };`
    );
    await assert.rejects(bridge.pluginManager.installFromZip(halfReg.buf, halfReg.sha), /激活失败/);
    assert.equal(bridge.pluginManager.listPlugins().some((p) => p.id === 'half-reg'), false);
    assert.equal(fs.existsSync(path.join(dir, 'plugins', 'half-reg')), false);
    assert.equal(bridge.pluginManager.listSources().some((s) => s.id === 'half-reg'), false, '激活失败必须撤销宿主 sources 注册');
  } finally {
    await bridge.close();
    hub.close();
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
