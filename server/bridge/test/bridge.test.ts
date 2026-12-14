// 桥接服务与 .codaplugin 兼容性单元测试（仅使用纯内存 Mock 插件，绝不请求任何商业音乐接口）

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

test('.codaplugin ZIP 安装、沙盒运行、coda.crypto/storage 与聚合搜索全链路验证', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-omni-bridge-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: tmpDir });
  const { port } = await bridge.start();
  const baseUrl = `http://127.0.0.1:${port}`;

  try {
    // 构造一个符合 .codaplugin 格式 1 的纯本地内存测试插件
    const mockManifest = {
      coda: 1,
      id: 'unit-test-mock',
      name: { 'zh-Hans': '单元测试模拟源' },
      version: '1.0.0',
      main: 'index.js',
      permissions: ['storage'],
      sources: [
        {
          id: 'mock-source',
          name: { 'zh-Hans': '模拟音乐源' },
          shortName: '模拟',
          requires: ['search@1', 'playback.audio@1', 'lyrics@1'],
        },
      ],
    };

    const mockIndexJs = `
      module.exports.activate = function (coda) {
        const digest = coda.crypto.sha256('coda-omni', 'hex');
        coda.storage.set('bootHash', digest);
        coda.sources.register({
          id: 'mock-source',
          capabilities: {
            'search@1': {
              async searchSongs(keyword) {
                return {
                  items: [{
                    id: 'track-101',
                    title: '测试曲目 - ' + keyword,
                    artists: [{ name: '测试歌手' }],
                    durationMs: 180000,
                    data: { hash: coda.storage.get('bootHash') }
                  }],
                  total: 1,
                  hasMore: false
                };
              }
            },
            'playback.audio@1': {
              qualities: ['lossless', 'exhigh'],
              async getAudioSource(song, quality) {
                return { url: 'https://example.invalid/' + song.id + '.flac', quality, bitrate: 920000 };
              }
            },
            'lyrics@1': {
              async getLyrics() {
                return { lrc: '[00:01.00]测试歌词第一行\\n[00:05.00]测试歌词第二行' };
              }
            }
          }
        });
      };
    `;

    const zipBuf = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(mockManifest) },
      { name: 'index.js', data: mockIndexJs },
    ]);

    // 1. 上传 .codaplugin 安装
    const installRes = await fetch(`${baseUrl}/api/plugins/install-zip`, {
      method: 'POST',
      body: new Uint8Array(zipBuf),
    });
    assert.equal(installRes.status, 200);
    const installJson = (await installRes.json()) as { plugin: { id: string; active: boolean } };
    assert.equal(installJson.plugin.id, 'unit-test-mock');
    assert.equal(installJson.plugin.active, true);

    // 2. 聚合搜索验证
    const searchRes = await fetch(`${baseUrl}/api/aggregate/search`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ keyword: '晴天', type: 'songs' }),
    });
    const searchJson = (await searchRes.json()) as {
      results: Array<{ sourceId: string; items: Array<{ id: string; title: string; data?: { hash?: string } }> }>;
    };
    assert.equal(searchJson.results.length, 1);
    assert.equal(searchJson.results[0]!.items[0]!.title, '测试曲目 - 晴天');
    assert.equal(searchJson.results[0]!.items[0]!.data?.hash?.length, 64);

    // 3. 音频解析与歌词解析验证
    const song = searchJson.results[0]!.items[0]!;
    const playRes = await fetch(`${baseUrl}/api/playback/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song: { ...song, sourceId: 'mock-source' }, quality: 'lossless' }),
    });
    const playJson = (await playRes.json()) as { audio: { url: string; quality: string } };
    assert.equal(playJson.audio.url, 'https://example.invalid/track-101.flac');
    assert.equal(playJson.audio.quality, 'lossless');

    const lyrRes = await fetch(`${baseUrl}/api/lyrics/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song: { ...song, sourceId: 'mock-source' }, allowCommunityFallback: false }),
    });
    const lyrJson = (await lyrRes.json()) as { lyrics: { lrc: string } };
    assert.ok(lyrJson.lyrics.lrc.includes('测试歌词第一行'));

    // 4. 卸载插件
    const delRes = await fetch(`${baseUrl}/api/plugins/unit-test-mock`, { method: 'DELETE' });
    assert.equal(delRes.status, 200);
  } finally {
    await bridge.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});
