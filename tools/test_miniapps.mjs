// 全平台小程序（微信/支付宝/抖音）与安卓快应用运行时逻辑及真实 Bridge 联调集成测试

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createZipBuffer } from '../server/bridge/dist/src/installer/zip.js';
import { createBridgeServer } from '../server/bridge/dist/src/server.js';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(import.meta.url);

function createMockWechatRuntime(bridgeBaseUrl) {
  const storage = new Map();
  const audioListeners = {};
  const audioDriver = {
    title: '',
    singer: '',
    epname: '',
    coverImgUrl: '',
    _src: '',
    currentTime: 0,
    duration: 210,
    set src(val) { this._src = val; },
    get src() { return this._src; },
    play() { if (audioListeners.play) audioListeners.play(); },
    pause() { if (audioListeners.pause) audioListeners.pause(); },
    seek(s) { this.currentTime = s; },
    onPlay(cb) { audioListeners.play = cb; },
    onPause(cb) { audioListeners.pause = cb; },
    onStop(cb) { audioListeners.stop = cb; },
    onEnded(cb) { audioListeners.ended = cb; },
    onNext(cb) { audioListeners.next = cb; },
    onPrev(cb) { audioListeners.prev = cb; },
    onTimeUpdate(cb) { audioListeners.timeUpdate = cb; },
    onError(cb) { audioListeners.error = cb; },
  };

  const wxMock = {
    getStorageSync(key) { return storage.has(key) ? storage.get(key) : ''; },
    setStorageSync(key, val) { storage.set(key, val); },
    showToast() {},
    switchTab() {},
    getBackgroundAudioManager() { return audioDriver; },
    request(opts) {
      fetch(opts.url, {
        method: opts.method || 'GET',
        headers: opts.header,
        body: opts.data ? JSON.stringify(opts.data) : undefined,
      })
        .then(async (res) => {
          const data = await res.json().catch(() => ({}));
          opts.success?.({ statusCode: res.status, data });
        })
        .catch((err) => opts.fail?.({ errMsg: err.message }));
    },
  };
  return { wxMock, audioDriver, triggerTimeUpdate: (t) => { audioDriver.currentTime = t; audioListeners.timeUpdate?.(); } };
}

test('1. 微信小程序 & 派生支付宝/抖音端对齐 server/bridge 全链路联调（搜索、音频、歌词、评论、播放与同步）', async () => {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-miniapp-test-'));
  const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: tmpDir });
  const { port } = await bridge.start();
  const baseUrl = `http://127.0.0.1:${port}`;

  const { wxMock, audioDriver, triggerTimeUpdate } = createMockWechatRuntime(baseUrl);
  globalThis.wx = wxMock;

  try {
    const manifest = {
      coda: 1,
      id: 'miniapp-mock',
      name: { 'zh-Hans': '小程序联调源' },
      version: '1.0.0',
      main: 'index.js',
      sources: [{ id: 'mp-src', name: { 'zh-Hans': '小程序源' }, requires: ['recommend@1', 'search@1', 'playback.audio@1', 'lyrics@1', 'comments@1'] }],
    };
    const indexJs = `
      module.exports.activate = function (coda) {
        coda.sources.register({
          id: 'mp-src',
          capabilities: {
            'recommend@1': { async getHome() { return { songs: [{ id: 'm1', title: '小城夏天', artists: [{ name: '测试歌手' }], durationMs: 210000 }] }; } },
            'search@1': { async searchSongs(kw) { return { items: [{ id: 'm2', title: '搜索命中-' + kw, artists: [{ name: '搜索歌手' }], durationMs: 195000 }] }; } },
            'playback.audio@1': { async getAudioSource(song, q) { return { url: 'https://example.invalid/' + song.id + '.mp3', quality: q }; } },
            'lyrics@1': { async getLyrics() { return { lrc: '[00:00.00]作词：测试\\n[00:02.00]第一句歌词\\n[00:08.00]第二句歌词\\n[00:15.00]第三句歌词' }; } },
            'comments@1': { async getSongComments() { return { items: [{ id: 'c1', content: '微信小程序真跑通啦', likedCount: 99, user: { nickname: '验收官' } }] }; } }
          }
        });
      };
    `;
    const zipBuf = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(manifest) },
      { name: 'index.js', data: indexJs },
    ]);
    await fetch(`${baseUrl}/api/plugins/install-zip`, { method: 'POST', body: new Uint8Array(zipBuf) });

    const api = require(path.join(ROOT, 'miniapps/wechat/utils/api.js'));
    const lyricsUtil = require(path.join(ROOT, 'miniapps/wechat/utils/lyrics.js'));
    const player = require(path.join(ROOT, 'miniapps/wechat/utils/player.js'));

    api.setBridgeUrl(baseUrl);
    const health = await api.checkHealth();
    assert.equal(health.ok, true);

    const pluginsRes = await api.listPlugins();
    assert.equal(pluginsRes.plugins.length, 1);
    assert.equal(pluginsRes.plugins[0].name, '小程序联调源');

    const rec = await api.fetchHomeRecommend('');
    assert.equal(rec.tracks[0].title, '小城夏天');

    const searched = await api.searchTracks('星光', '', 1);
    assert.equal(searched.tracks[0].title, '搜索命中-星光');

    player.init();
    player.playTrack(searched.tracks[0], searched.tracks);

    // 等待异步音频与歌词加载完毕
    await new Promise((r) => setTimeout(r, 120));
    assert.equal(audioDriver.src, 'https://example.invalid/m2.mp3');
    assert.equal(player.getState().isPlaying, true);
    assert.equal(player.getState().comments[0].nickname, '验收官');
    // 默认保留作词/作曲等制作人员行（4 行），9s 时定位到索引 2（「第二句歌词」）。
    assert.equal(player.getState().lyrics.length, 4);

    triggerTimeUpdate(9);
    assert.equal(player.getState().activeLyricIndex, 2);

    player.toggleFavorite();
    assert.equal(player.getState().isCurrentFavorite, true);
    await player.pushSync();

    // 验证派生后的支付宝端也能拉取该跨端快照
    delete globalThis.wx;
    globalThis.my = {
      getStorageSync() { return { data: baseUrl }; },
      setStorageSync() {},
      showToast() {},
      request(opts) { wxMock.request(opts); },
    };
    const alipayApiPath = path.join(ROOT, 'miniapps/alipay/utils/api.js');
    delete require.cache[require.resolve(alipayApiPath)];
    const alipayApi = require(alipayApiPath);
    const pulled = await alipayApi.pullSyncLikedSongs();
    assert.equal(pulled.length, 1);
    assert.equal(pulled[0].title, '搜索命中-星光');

    // 验证 YRC、QRC、KRC 与 TTML 歌词解析及两阶段邻域双语对齐
    const yrcRows = lyricsUtil.parseLrc('[1000,2000](1000,500,0)晴(1500,500,0)(合)(2000,500,0)天');
    assert.equal(yrcRows[0].text, '晴(合)天');
    const qrcRows = lyricsUtil.parseLrc(
      '[ti:测试]\n[1000,2000]夜(1000,500)色(1500,500) &amp; 风(2000,500)',
      '[1080,2000]Night(1080,500) &amp; Wind(1580,500)',
      false
    );
    assert.equal(qrcRows[0].text, '夜色 & 风');
    assert.equal(qrcRows[0].translation, 'Night & Wind');
    const krcRows = lyricsUtil.parseLrc('[1000,2000]男：<200,500,0>星<700,500,0>河', '', false);
    assert.equal(krcRows[0].text, '男：星河');
    const ttmlRows = lyricsUtil.parseLrc('<tt><body><p begin="00:02.000"><span begin="00:02.000">月</span><span begin="00:02.500">光</span><span ttm:role="x-translation">Moonlight</span></p></body></tt>');
    assert.equal(ttmlRows[0].text, '月光');
    assert.equal(ttmlRows[0].translation, 'Moonlight');
  } finally {
    delete globalThis.wx;
    delete globalThis.my;
    await bridge.close();
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('2. 安卓快应用 LRC/YRC/TTML 歌词解析与图标资产完整性验证', async () => {
  const logoPath = path.join(ROOT, 'miniapps/quickapp/src/common/logo.png');
  assert.ok(fs.existsSync(logoPath), '快应用 manifest.json 引用的 logo.png 必须存在');
  const pngHeader = fs.readFileSync(logoPath).subarray(0, 8);
  assert.equal(Buffer.from(pngHeader).toString('hex'), '89504e470d0a1a0a', 'logo.png 必须是合法 PNG 文件');

  const quickLyrics = await import(pathToFileURL(path.join(ROOT, 'miniapps/quickapp/src/common/lyrics.js')).href);
  const parsed = quickLyrics.parseLrc('[00:00.00]作词：A\n[00:03.00]句1\n[00:06.00]句2\n[00:09.00]句3\n[00:12.00]句4', '[00:03.05]Line 1', true);
  assert.equal(parsed.length, 4);
  assert.equal(parsed[0].translation, 'Line 1');
  assert.equal(quickLyrics.findLyricIndex(parsed, 7, 0), 1);

  const ttml = quickLyrics.parseLrc('<tt><body><p begin="00:01.000"><span begin="00:01.000">海</span><span begin="00:01.500">浪</span><span ttm:role="x-translation">Waves</span></p></body></tt>');
  assert.equal(ttml[0].text, '海浪');
  assert.equal(ttml[0].translation, 'Waves');

  const qrc = quickLyrics.parseLrc('[1000,2000]夜(1000,500)色(1500,500)', '[1080,2000]Night(1080,500)', false);
  assert.equal(qrc[0].text, '夜色');
  assert.equal(qrc[0].translation, 'Night');
});
