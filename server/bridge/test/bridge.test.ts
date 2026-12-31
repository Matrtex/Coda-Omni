// 桥接服务与 .codaplugin / 洛雪脚本 / 跨端同步全链路集成测试（仅使用纯内存 Mock 插件，绝不请求任何商业音乐接口）

import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createZipBuffer } from '../src/installer/zip.js';
import { createBridgeServer } from '../src/server.js';

function createTempBridge() {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'coda-omni-bridge-test-'));
  return {
    tmpDir,
    async boot() {
      const bridge = await createBridgeServer({ port: 0, host: '127.0.0.1', dataDir: tmpDir });
      const { port } = await bridge.start();
      return { bridge, baseUrl: `http://127.0.0.1:${port}` };
    },
    cleanup() {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    },
  };
}

test('1. .codaplugin ZIP 安装、沙盒能力、推荐/搜索/音质降级/歌词/评论与卸载全链路验证', async () => {
  const ctx = createTempBridge();
  const { bridge, baseUrl } = await ctx.boot();

  try {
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
          requires: ['recommend@1', 'search@1', 'playback.audio@1', 'lyrics@1', 'comments@1'],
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
            'library@1': {
              getUserPlaylists() {
                return [{ id: 'pl-1', name: '测试歌单', tracks: [1], items: [2], songs: [3] }];
              },
              getUserLibrary() {
                coda.storage.set('fullCalls', coda.storage.get('fullCalls', 0) + 1);
                return {
                  playlists: [{ id: 'pl-1', name: '测试歌单', trackCount: 506 }],
                  likedSongs: Array.from({ length: 506 }, (_, i) => ({ id: String(i + 1), title: '模拟曲目' })),
                  albums: [{ id: String(coda.storage.get('fullCalls')) }]
                };
              }
            },
            'recommend@1': {
              async getHome() {
                return {
                  songs: [{ id: 'rec-1', title: '今日推荐测试曲', artists: [{ name: '测试歌手' }], durationMs: 210000 }],
                  playlists: [{ id: 'pl-1', title: '测试精选歌单', trackCount: 1 }]
                };
              }
            },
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
              qualities: ['high', 'exhigh'],
              prefetchTrack: req => req.quality === 'high',
              async getAudioSource(song, quality) {
                if (quality === 'lossless') throw new Error('无损暂不可用');
                return { url: 'https://example.invalid/' + song.id + '-' + quality + '.mp3', quality, bitrate: 320000 };
              }
            },
            'lyrics@1': {
              async getLyrics() {
                return { lrc: '[00:01.00]测试歌词第一行\\n[00:05.00]测试歌词第二行' };
              }
            },
            'comments@1': {
              async getSongComments() {
                return {
                  items: [{ id: 'c1', content: '旋律真好听', time: 1700000000000, likedCount: 42, user: { nickname: '听友甲' } }],
                  total: 1,
                  hasMore: false
                };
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
    // 安装插件
    const installRes = await fetch(`${baseUrl}/api/plugins/install-zip`, {
      method: 'POST',
      body: new Uint8Array(zipBuf),
    });
    assert.equal(installRes.status, 200);
    const installJson = (await installRes.json()) as { plugin: { id: string; active: boolean } };
    assert.equal(installJson.plugin.id, 'unit-test-mock');
    assert.equal(installJson.plugin.active, true);

    const libraryUrl = `${baseUrl}/api/sources/mock-source/library`;
    const summary = (await (await fetch(libraryUrl + '?summary=true')).json()) as Record<string, unknown>;
    assert.equal('likedSongs' in summary, false);
    const rows = summary.playlists as Record<string, unknown>[];
    assert.equal(rows[0]?.id, 'pl-1');
    assert.ok(['tracks', 'items', 'songs'].every((key) => !(key in rows[0]!)));
    const library = (await (await fetch(libraryUrl)).json()) as {
      likedSongs: Array<{ id: string; sourceId: string }>;
      albums: Array<{ id: string }>;
    };
    assert.equal(library.albums[0]?.id, '1');
    assert.equal(library.likedSongs.length, 506);
    assert.equal(library.likedSongs[505]?.id, '506');
    assert.equal(library.likedSongs[505]?.sourceId, 'mock-source');
    // 推荐聚合验证
    const recRes = await fetch(`${baseUrl}/api/recommend`);
    assert.equal(recRes.status, 200);
    const recJson = (await recRes.json()) as { tracks: Array<{ id: string }>; playlists: Array<{ id: string }> };
    assert.equal(recJson.tracks.length, 1);
    assert.equal(recJson.tracks[0]!.id, 'rec-1');
    assert.equal(recJson.playlists.length, 1);
    // 聚合搜索验证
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

    // 请求 lossless 自动平滑降级到 exhigh
    const song = searchJson.results[0]!.items[0]!;
    const warm = (sourceId: string) => fetch(`${baseUrl}/api/playback/prefetch`, { method: 'POST',
      body: JSON.stringify({ song: { ...song, sourceId }, quality: 'high' }) }).then(r => r.json());
    assert.deepEqual(await warm('mock-source'), { prefetched: true });
    assert.deepEqual(await warm('missing'), { prefetched: false });
    const playRes = await fetch(`${baseUrl}/api/playback/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song: { ...song, sourceId: 'mock-source' }, quality: 'lossless' }),
    });
    assert.equal(playRes.status, 200);
    const playJson = (await playRes.json()) as { audio: { url: string; quality: string } };
    assert.equal(playJson.audio.quality, 'exhigh');
    assert.ok(playJson.audio.url.endsWith('-exhigh.mp3'));

    // 歌词与评论转发验证
    const lyrRes = await fetch(`${baseUrl}/api/lyrics/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song: { ...song, sourceId: 'mock-source' }, allowCommunityFallback: false }),
    });
    const lyrJson = (await lyrRes.json()) as { lyrics: { lrc: string } };
    assert.ok(lyrJson.lyrics.lrc.includes('测试歌词第一行'));

    const cmtRes = await fetch(`${baseUrl}/api/comments`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song: { ...song, sourceId: 'mock-source' } }),
    });
    const cmtJson = (await cmtRes.json()) as { items: Array<{ content: string }> };
    assert.equal(cmtJson.items[0]!.content, '旋律真好听');

    // 模式切换为 match-only 后应从聚合搜索过滤
    const modeRes = await fetch(`${baseUrl}/api/plugins/unit-test-mock/mode`, {
      method: 'PATCH',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ mode: 'match-only' }),
    });
    assert.equal(modeRes.status, 200);

    const searchAfterMode = await fetch(`${baseUrl}/api/aggregate/search`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ keyword: '晴天', type: 'songs' }),
    });
    const searchAfterJson = (await searchAfterMode.json()) as { results: unknown[] };
    assert.equal(searchAfterJson.results.length, 0);

    // 卸载插件
    const delRes = await fetch(`${baseUrl}/api/plugins/unit-test-mock`, { method: 'DELETE' });
    assert.equal(delRes.status, 200);
  } finally {
    await bridge.close();
    ctx.cleanup();
  }
});

test('2. 洛雪脚本 globalThis.lx 安装、md5 工具调用与跨源音源解析验证', async () => {
  const ctx = createTempBridge();
  const { bridge, baseUrl } = await ctx.boot();

  try {
    const lxCode = `
      /*!
       * @name 测试洛雪源
       * @version 2.1.0
       * @author CodaOmniTest
       */
      const { EVENT_NAMES, on, send, utils } = globalThis.lx;
      on(EVENT_NAMES.request, async ({ source, action, info }) => {
        if (action === 'musicUrl') {
          const sig = utils.crypto.md5(source + ':' + info.musicInfo.id);
          return 'https://lx.example.invalid/' + sig + '.flac';
        }
      });
      send(EVENT_NAMES.inited, {
        sources: { wy: { name: '模拟源', type: 'music', actions: ['musicUrl'], qualitys: ['320k', 'flac'] } }
      });
    `;

    const installRes = await fetch(`${baseUrl}/api/lx-sources`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code: lxCode, filename: 'test-lx.js' }),
    });
    assert.equal(installRes.status, 200);
    const installData = (await installRes.json()) as { source: { id: string; supportedPlatforms: string[] } };
    assert.deepEqual(installData.source.supportedPlatforms, ['wy']);

    const resolveRes = await fetch(`${baseUrl}/api/playback/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        song: { id: '888', sourceId: 'wy', title: 'LX 测试曲', artists: 'Tester' },
        quality: 'lossless',
      }),
    });
    assert.equal(resolveRes.status, 200);
    const resolveData = (await resolveRes.json()) as { audio: { url: string; resolvedBy: string } };
    assert.equal(resolveData.audio.resolvedBy, '测试洛雪源');
    assert.ok(resolveData.audio.url.startsWith('https://lx.example.invalid/'));
  } finally {
    await bridge.close();
    ctx.cleanup();
  }
});

test('3. SSRF 安全拦截与跨端同步快照 /api/sync 读写验证', async () => {
  const ctx = createTempBridge();
  const { bridge, baseUrl } = await ctx.boot();

  try {
    // 验证内网与云元数据地址必须被代理拦截
    for (const forbidden of [
      'http://127.0.0.1:4318/api/health',
      'http://169.254.169.254/latest/meta-data/',
      'http://192.168.1.1/secret',
      'file:///etc/passwd',
    ]) {
      const res = await fetch(`${baseUrl}/api/proxy/audio?url=${encodeURIComponent(forbidden)}`);
      assert.equal(res.status, 400);
    }

    // 验证同步快照上传与拉取
    const emptySync = await fetch(`${baseUrl}/api/sync`);
    assert.equal(((await emptySync.json()) as { snapshot: unknown }).snapshot, null);

    const snapshot = {
      version: 1,
      updatedAt: Date.now(),
      deviceId: 'test-device',
      likedSongs: [{ id: 's1', sourceId: 'local', title: '测试歌', artists: '测试者' }],
      playlists: [],
      history: [],
      preferences: {
        preferredQuality: 'lossless',
        alwaysHighestQuality: false,
        preferSpatialAudio: false,
        autoMixEnabled: true,
        crossfadeSeconds: 4,
        lyricsShowTranslation: true,
        lyricsShowRomanization: true,
        lyricsFilterMetadata: true,
        lyricsFontScale: 1,
        themeMode: 'dark',
        volume: 0.85,
      },
      pluginSources: [],
    };
    const putRes = await fetch(`${baseUrl}/api/sync`, {
      method: 'PUT',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ snapshot }),
    });
    assert.equal(putRes.status, 200);

    const getRes = await fetch(`${baseUrl}/api/sync`);
    const loaded = (await getRes.json()) as { snapshot: typeof snapshot };
    assert.equal(loaded.snapshot.likedSongs[0]!.title, '测试歌');
  } finally {
    await bridge.close();
    ctx.cleanup();
  }
});

test('4. 独立网页登录授权与手动登录兼容，校验失败保持沙盒和持久会话不变', async () => {
  const ctx = createTempBridge();
  const { bridge, baseUrl } = await ctx.boot();
  const authorizeUrl = 'https://auth.example.invalid/grant';
  const authPath = `${baseUrl}/api/sources/grant/auth`;
  const getState = async () =>
    (await (await fetch(`${authPath}/state`)).json()) as {
      pluginId: string;
      webLoginAuthorizeUrl: string;
      loggedIn: boolean;
    };
  const login = (sourceId: string, cookie: string) =>
    fetch(`${baseUrl}/api/sources/${sourceId}/auth/cookie`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ cookie }),
    });
  try {
    const manifest = {
      coda: 1,
      id: 'mock-auth',
      name: '授权测试',
      version: '1.0.0',
      main: 'index.js',
      sources: [
        { id: 'grant', name: '直接授权', requires: ['auth@1'] },
        { id: 'manual', name: '手动授权', requires: ['auth@1'] },
        { id: 'incomplete', name: '校验缺失', requires: ['auth@1'] },
      ],
    };
    const script = `
      module.exports.activate = function (coda) {
        let restored = false;
        coda.sources.register({
          id: 'grant',
          capabilities: {
            'auth@1': {
              webLoginAuthorizeUrl: '${authorizeUrl}',
              async validate(creds) {
                if (restored) throw new Error('重复恢复');
                if (creds.cookie === 'throw') throw new Error('模拟校验失败');
                if (creds.cookie === 'null') return null;
                return creds.cookie === 'opaque+/=' || creds.cookie === 'restore-rejected';
              },
              restoreSession(creds) {
                if (creds.cookie === 'restore-rejected') return { ok: false };
                restored = true;
              },
              getProfile() { return restored ? { nickname: '已授权' } : null; }
            }
          }
        });
        coda.sources.register({
          id: 'manual',
          capabilities: { 'auth@1': { webLoginUrl: 'https://example.invalid/login', restoreSession() {} } }
        });
        coda.sources.register({
          id: 'incomplete',
          capabilities: { 'auth@1': { webLoginAuthorizeUrl: '${authorizeUrl}', restoreSession() {} } }
        });
      };
    `;
    const zip = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(manifest) },
      { name: 'index.js', data: script },
    ]);
    const install = await fetch(`${baseUrl}/api/plugins/install-zip`, { method: 'POST', body: new Uint8Array(zip) });
    assert.equal(install.status, 200, await install.text());
    const { platforms } = (await (await fetch(`${baseUrl}/api/auth/summary`)).json()) as {
      platforms: { auth: { sourceId: string; webLogin: boolean; webLoginAuthorizeUrl: string | null } }[];
    };
    const direct = platforms.find(({ auth }) => auth.sourceId === 'grant')?.auth;
    const manual = platforms.find(({ auth }) => auth.sourceId === 'manual')?.auth;
    assert.equal(direct?.webLogin, true);
    assert.equal(direct?.webLoginAuthorizeUrl, authorizeUrl);
    assert.equal(manual?.webLogin, true);
    assert.equal(manual?.webLoginAuthorizeUrl, null);
    const initial = await getState();
    assert.equal(initial.pluginId, 'mock-auth');
    assert.equal(initial.webLoginAuthorizeUrl, authorizeUrl);
    assert.equal((await login('incomplete', 'fixture')).status, 400);
    for (const cookie of ['throw', 'false', 'null', 'restore-rejected']) {
      assert.equal((await login('grant', cookie)).status, 401);
      assert.equal((await getState()).loggedIn, false);
    }
    const response = await login('grant', 'opaque+/=');
    assert.equal(response.status, 200);
    assert.equal(((await response.json()) as { profile: { nickname: string } }).profile.nickname, '已授权');
    const state = await getState();
    assert.equal(state.loggedIn, true);
    assert.ok(!JSON.stringify(state).includes('opaque+/='));
    assert.equal((await login('manual', 'fixture')).status, 200);
  } finally {
    await bridge.close();
    ctx.cleanup();
  }
});

test('5. 平台能力声明 profile、单曲音质查询 /api/playback/qualities 与默认严格单源不可播契约验证', async () => {
  const ctx = createTempBridge();
  const { bridge, baseUrl } = await ctx.boot();
  try {
    const manifest = {
      coda: 1,
      id: 'mock-profile-suite',
      name: { 'zh-Hans': '能力档案测试插件' },
      version: '1.0.0',
      main: 'index.js',
      sources: [
        {
          id: 'src-alpha',
          name: { 'zh-Hans': '甲平台' },
          shortName: '甲',
          requires: ['playback.audio@1'],
          profile: {
            defaultQuality: 'exhigh',
            supportsQualitySwitch: true,
            qualities: [
              { id: 'lossless', label: '无损 FLAC', badge: 'FLAC', requiresVip: true },
              { id: 'exhigh', label: '极高 320k', badge: '320k' },
              { id: 'standard', label: '标准 128k', badge: '128k' },
            ],
            playback: { strictSourceOnly: true, mayReturnTrial: true },
          },
        },
        {
          id: 'src-beta',
          name: { 'zh-Hans': '乙平台' },
          shortName: '乙',
          requires: ['search@1', 'playback.audio@1'],
        },
      ],
    };

    const script = `
      module.exports.activate = function (coda) {
        coda.sources.register({
          id: 'src-alpha',
          capabilities: {
            'playback.audio@1': {
              async getTrackQualities(song) {
                if (song.id === 'static') return [];
                if (song.id === 'custom') return {
                  items: [{ quality: 'StudioMix', title: '录音室' }, { id: 'guest', available: false }]
                };
                return [
                  { id: 'lossless', label: '无损 FLAC', badge: 'FLAC', available: song.id !== 'vip-only', reason: song.id === 'vip-only' ? '需会员' : undefined },
                  { id: 'exhigh', label: '极高 320k', badge: '320k', available: true }
                ];
              },
              async getAudioSource(song, quality) {
                if (song.id === 'vip-only') {
                  return { unavailable: true, reason: 'vip_required', message: '甲平台会员专享曲目' };
                }
                if (quality === 'lossless') {
                  return { unavailable: true, reason: 'quality_unsupported', message: '当前曲目暂无无损档位' };
                }
                return { url: 'https://alpha.example.invalid/' + song.id + '-' + quality + '.mp3', quality };
              }
            }
          }
        });
        coda.sources.register({
          id: 'src-beta',
          capabilities: {
            'search@1': {
              async searchSongs() {
                return { items: [{ id: 'beta-1', sourceId: 'src-beta', title: '测试歌曲', artists: '测试歌手' }] };
              }
            },
            'playback.audio@1': {
              async getAudioSource(song, quality) {
                return { url: 'https://beta.example.invalid/' + song.id + '-' + quality + '.mp3', quality };
              }
            }
          }
        });
      };
    `;

    const zip = createZipBuffer([
      { name: 'plugin.json', data: JSON.stringify(manifest) },
      { name: 'index.js', data: script },
    ]);
    const install = await fetch(`${baseUrl}/api/plugins/install-zip`, { method: 'POST', body: new Uint8Array(zip) });
    assert.equal(install.status, 200);

    // 1) /api/sources 透出 profile
    const sourcesRes = await fetch(`${baseUrl}/api/sources`);
    const sourcesJson = (await sourcesRes.json()) as {
      sources: Array<{ id: string; profile?: { defaultQuality?: string; qualities?: unknown[] } }>;
    };
    const alpha = sourcesJson.sources.find((s) => s.id === 'src-alpha');
    assert.equal(alpha?.profile?.defaultQuality, 'exhigh');
    assert.equal(alpha?.profile?.qualities?.length, 3);

    // 2) /api/playback/qualities 优先返回单曲动态档位
    const catalog = async (sourceId: string, id: string) => {
      const res = await fetch(`${baseUrl}/api/playback/qualities`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ song: { sourceId, id, title: '测试歌曲', artists: '测试歌手' } }),
      });
      assert.equal(res.status, 200);
      return (await res.json()) as {
        sourceName: string;
        supportsQualitySwitch: boolean;
        qualities: Array<{ id: string; label: string; available: boolean; reason?: string }>;
      };
    };
    const qJson = await catalog('src-alpha', 'vip-only');
    assert.equal(qJson.sourceName, '甲平台');
    assert.equal(qJson.qualities.length, 2);
    assert.equal(qJson.qualities[0]!.available, false);
    assert.equal(qJson.qualities[0]!.reason, '需会员');

    const empty = await catalog('src-beta', 'no-profile');
    assert.deepEqual(empty.qualities, []);
    assert.equal(empty.supportsQualitySwitch, false);
    assert.equal((await catalog('src-alpha', 'static')).qualities.length, 3);
    const custom = await catalog('src-alpha', 'custom');
    assert.deepEqual(custom.qualities.map((q) => q.label), ['录音室', 'guest']);
    const exact = await fetch(`${baseUrl}/api/playback/resolve`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        song: { sourceId: 'src-alpha', id: 'custom' }, quality: 'StudioMix', allowQualityDowngrade: false,
      }),
    });
    const played = (await exact.json()) as { audio: { quality: string; qualityLabel: string } };
    assert.equal(played.audio.quality, 'StudioMix');
    assert.equal(played.audio.qualityLabel, '录音室');

    // 3) 默认严格单源：绝不自动切换到 src-beta，而是返回结构化 404 unavailable
    const strictRes = await fetch(`${baseUrl}/api/playback/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        song: { id: 'vip-only', sourceId: 'src-alpha', title: '测试歌曲', artists: '测试歌手' },
        quality: 'exhigh',
      }),
    });
    assert.equal(strictRes.status, 404);
    const strictJson = (await strictRes.json()) as { status: string; reason: string; message: string; sourceId: string };
    assert.equal(strictJson.status, 'unavailable');
    assert.equal(strictJson.reason, 'vip_required');
    assert.equal(strictJson.sourceId, 'src-alpha');
    assert.ok(strictJson.message.includes('甲平台会员专享'));

    // 4) 显式切音质 allowQualityDowngrade=false 时不静默降级
    const noDowngradeRes = await fetch(`${baseUrl}/api/playback/resolve`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        song: { id: 'normal-1', sourceId: 'src-alpha', title: '测试歌曲', artists: '测试歌手' },
        quality: 'lossless',
        allowQualityDowngrade: false,
      }),
    });
    assert.equal(noDowngradeRes.status, 404);
    const noDowngradeJson = (await noDowngradeRes.json()) as { status: string; reason: string };
    assert.equal(noDowngradeJson.status, 'unavailable');
    assert.equal(noDowngradeJson.reason, 'quality_unsupported');
  } finally {
    await bridge.close();
    ctx.cleanup();
  }
});
