// 使用隔离的本机模拟目录验证更新提示、过期缓存、版本保护与资料库失败语义。

import assert from 'node:assert/strict';
import { once } from 'node:events';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

test('刷新失败保留目录并明确过期，强制重装仍须核对真实版本', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-bootstrap-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir });
  const { port } = await bridge.start();
  const base = `http://127.0.0.1:${port}/api`;
  const id = 'sample-plugin';
  const manifest = {
    coda: 1,
    id,
    version: '1.0.0',
    name: { 'zh-Hans': '模拟插件' },
    main: 'index.js',
    sources: ['single', 'offline'].map((key) => ({ id: key, name: { 'zh-Hans': key }, requires: ['library@1'] })),
  };
  const script = `
    module.exports.activate = function (coda) {
      coda.sources.register({ id: 'single', capabilities: {
        'library@1': { getLikedSongs() { return { items: [] }; } }
      } });
      coda.sources.register({ id: 'offline', capabilities: {
        'library@1': {
          getUserLibrary() { throw new Error('模拟上游不可用'); },
          getUserPlaylists() { return { error: '无效响应' }; },
          getLikedSongs() { throw new Error('模拟上游不可用'); }
        }
      } });
    };
  `;
  const zip = createZipBuffer([
    { name: 'plugin.json', data: JSON.stringify(manifest) },
    { name: 'index.js', data: script },
  ]);
  let available = true;
  let version = '1.0.0';
  let downloads = 0;
  const catalog = http.createServer((req, res) => {
    if (req.url === '/catalog.json') {
      if (!available) res.writeHead(502).end();
      else res.end(JSON.stringify({ plugins: [{ id, version, url: 'mock.codaplugin' }] }));
    } else {
      downloads++;
      res.end(zip);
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

    const single = await fetch(`${base}/sources/single/library`);
    assert.equal(single.status, 200);
    assert.deepEqual(((await single.json()) as { likedSongs: unknown[] }).likedSongs, []);
    assert.equal((await fetch(`${base}/sources/offline/library`)).status, 502);
  } finally {
    catalog.close();
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});
