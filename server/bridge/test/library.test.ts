// 用独立插件验证资料库接口区分有效空列表和平台故障。

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

test('资料库兼容只有单项接口的旧插件，所有接口失败时保留错误状态', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-library-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir });
  try {
    const { port } = await bridge.start();
    const base = `http://127.0.0.1:${port}/api`;
    const manifest = {
      coda: 1,
      id: 'library-sample',
      version: '1.0.0',
      name: { 'zh-Hans': '模拟资料库' },
      main: 'index.js',
      sources: ['single', 'offline'].map((id) => ({ id, name: { 'zh-Hans': id }, requires: ['library@1'] })),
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
    const install = await fetch(`${base}/plugins/install-zip`, { method: 'POST', body: new Uint8Array(zip) });
    assert.equal(install.status, 200, await install.text());
    const single = await fetch(`${base}/sources/single/library`);
    assert.equal(single.status, 200);
    assert.deepEqual(((await single.json()) as { likedSongs: unknown[] }).likedSongs, []);
    for (const suffix of ['', '?summary=true']) {
      const offline = await fetch(`${base}/sources/offline/library${suffix}`);
      assert.equal(offline.status, 502);
      assert.ok(((await offline.json()) as { error?: string }).error);
    }
  } finally {
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});
