// Node Bridge 二维码登录响应测试。

import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

test('仅返回登录链接的插件也会得到可显示的二维码图片', async () => {
  const dataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-omni-qr-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir });
  try {
    const { port } = await bridge.start();
    const baseUrl = `http://127.0.0.1:${port}`;
    const manifest = {
      coda: 1,
      id: 'qr-login-test',
      name: '二维码测试插件',
      version: '1.0.0',
      main: 'index.js',
      sources: [{ id: 'qr-source', name: '二维码测试音源', requires: ['auth@1'] }],
    };
    const script = `
      module.exports.activate = function (coda) {
        coda.sources.register({
          id: 'qr-source',
          capabilities: {
            'auth@1': {
              async createQr(channel) {
                return { key: 'qr-session', url: 'coda-login://authorize?channel=' + channel };
              },
              async checkLogin() { return { status: 'waiting' }; }
            }
          }
        });
      };
    `;
    const zip = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(manifest) },
      { name: 'index.js', data: script },
    ]);
    const install = await fetch(`${baseUrl}/api/plugins/install-zip`, {
      method: 'POST',
      body: new Uint8Array(zip),
    });
    assert.equal(install.status, 200);

    const response = await fetch(`${baseUrl}/api/sources/qr-source/auth/qr/create`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ channel: 'wechat' }),
    });
    assert.equal(response.status, 200);
    const result = (await response.json()) as {
      key: string;
      url: string;
      imageBase64: string;
      imageDataUrl: string;
      qrSvg: string;
    };
    assert.equal(result.key, 'qr-session');
    assert.equal(result.url, 'coda-login://authorize?channel=wechat');
    assert.match(result.imageDataUrl, /^data:image\/png;base64,/);
    assert.ok(result.imageBase64.length > 100);
    assert.match(result.qrSvg, /^<svg\b/);
  } finally {
    await bridge.close();
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
});
