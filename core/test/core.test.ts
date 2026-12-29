// 核心共享引擎单元测试：覆盖音质、插件清单、多格式逐字歌词、队列状态机、封面取色与听歌报告。

import test from 'node:test';
import assert from 'node:assert/strict';
import {
  formatArtists,
  formatDuration,
  formatQualityLabel,
  getQualityDisplayName,
  validatePluginManifest,
  parseSemverSegments,
  isNewerSemver,
  evaluatePluginForceUpdate,
  parseLyricsPayload,
  findLyricCursor,
  setQueueTracks,
  advanceQueue,
  enqueueNext,
  setQueueMode,
  extractPaletteFromPixels,
  generateListeningReport,
  getSongKey,
  CODA_ICON_SPECS,
  buildIosSquirclePath,
  computeIosSquircleCorner,
} from '../src/index.js';
import type { Song, ListeningRecord } from '../src/index.js';

const sampleSongs: Song[] = [
  { id: '1', sourceId: 'demo', title: '海浪', artists: [{ name: '落日飞车' }], durationMs: 240_000 },
  { id: '2', sourceId: 'demo', title: '浴室', artists: [{ name: 'deca joins' }], durationMs: 280_000 },
  { id: '3', sourceId: 'demo', title: '太聪明', artists: [{ name: '陈绮贞' }], durationMs: 260_000 },
];

test('音质与时长格式化符合规范', () => {
  assert.equal(formatDuration(245_000), '4:05');
  assert.equal(formatDuration(3661_000), '1:01:01');
  assert.equal(formatQualityLabel('exhigh', { bitrate: 320_000 }), '极高 · 320 kbps');
  assert.equal(formatQualityLabel('lossless', { bitrate: 935_088 }), '无损 · 935.1 kbps');
  assert.equal(
    formatQualityLabel('lossless', { sizeBytes: 28_131_000, durationMs: 240_000 }),
    '无损 · 约937.7 kbps'
  );
  assert.equal(formatQualityLabel('jymaster', { brandName: '母带全景' }), '母带全景');
  assert.equal(formatQualityLabel('custom-studio', { brandName: '母带全景' }), '母带全景');
  assert.equal(formatQualityLabel('higher', { brandName: '官方试听预览' }), '较高');
  assert.equal(formatQualityLabel('higher', { brandName: 'higher' }), '较高');
  assert.equal(formatQualityLabel('custom-raw', { brandName: 'custom-raw' }), '未知音质');
  assert.equal(formatQualityLabel('custom-raw', { brandName: '官方试听预览' }), '未知音质');
  assert.equal(getQualityDisplayName('aac-256'), '高质量');
  assert.equal(getQualityDisplayName('AAC-256'), '高质量');
  assert.equal(getQualityDisplayName('alac'), '无损');
  assert.equal(getQualityDisplayName('trial'), '试听');
  assert.equal(getQualityDisplayName('FLAC24bit'), 'Hi-Res');
  assert.equal(getQualityDisplayName('constructor'), 'constructor');
  assert.equal(getQualityDisplayName('higher'), '较高');
  assert.equal(formatQualityLabel('aac-256', { bitrate: 256_000 }), '高质量 · 256 kbps');
  assert.equal(
    formatQualityLabel('alac', { actualQuality: 'aac-256', bitrate: 256_000, brandName: '无损' }),
    '高质量 · 256 kbps'
  );
  assert.equal(formatQualityLabel('alac', { actualQuality: 'alac', isTrial: true }), '试听');
  assert.equal(formatQualityLabel('higher', { isTrial: true }), '试听');
  assert.equal(formatQualityLabel('higher'), '较高');
  const qualities = [{ id: 'hires', label: '录音室版' }, { id: 'Mix', label: '现场版' }];
  assert.equal(formatQualityLabel(' HIRES ', { qualities, qualityLabel: '旧名' }), '录音室版');
  assert.equal(formatQualityLabel('mix', { qualities }), '现场版');
  assert.equal(formatQualityLabel('extra', { qualities, qualityLabel: '加长版' }), '加长版');
  assert.equal(formatQualityLabel('Mix', { qualities, actualQuality: 'hires' }), '录音室版');
});

test('plugin.json 清单校验准确拦截非法字段', () => {
  const ok = validatePluginManifest({
    coda: 1,
    id: 'my-music',
    name: { 'zh-Hans': '测试平台' },
    version: '1.0.0',
    main: 'index.js',
    sources: [{ id: 'my-music', name: '测试', requires: ['search@1'] }],
  });
  assert.equal(ok.valid, true);

  const bad = validatePluginManifest({
    coda: 2,
    id: 'Invalid ID!',
    main: '../escape.js',
    sources: [],
  });
  assert.equal(bad.valid, false);
  assert.ok(bad.errors.length >= 3);
});

test('插件强制更新策略准确判定版本落后、minVersion 与缓存目录边界', () => {
  assert.deepEqual(parseSemverSegments('v1.4.2'), [1, 4, 2]);
  assert.equal(parseSemverSegments('1.abc.0'), null);
  assert.equal(isNewerSemver('1.4.2', '1.4.1'), true);
  assert.equal(isNewerSemver('1.4.2', '1.4.2'), false);
  assert.equal(isNewerSemver('1.4.0', '1.4.2'), false);

  // 无显式标志但目录存在更高版本：默认触发自动强制更新
  const newer = evaluatePluginForceUpdate({ version: '1.2.0' }, '1.1.0', false);
  assert.deepEqual(newer, {
    updateAvailable: true,
    belowMinVersion: false,
    required: true,
    forceUpdate: true,
  });

  // 低于 minVersion 时明确标记 belowMinVersion + forceUpdate
  const belowMin = evaluatePluginForceUpdate({ version: '1.5.0', minVersion: '1.3.0' }, '1.2.0', false);
  assert.equal(belowMin.belowMinVersion, true);
  assert.equal(belowMin.forceUpdate, true);
  assert.equal(belowMin.required, true);

  // 已是最新版本不触发更新
  const upToDate = evaluatePluginForceUpdate({ version: '1.5.0', forceUpdate: true, required: true }, '1.5.0', false);
  assert.equal(upToDate.forceUpdate, false);
  assert.equal(upToDate.updateAvailable, false);

  // 离线过期缓存目录不触发误判更新
  const stale = evaluatePluginForceUpdate({ version: '2.0.0', forceUpdate: true }, '1.0.0', true);
  assert.equal(stale.forceUpdate, false);
});

test('歌词解析支持 LRC、YRC、TTML、翻译对齐及制作人员过滤', () => {
  const lrcParsed = parseLyricsPayload(
    {
      lrc: `[00:00.00]作词：张三\n[00:01.00]作曲：李四\n[00:10.00]第一句歌词\n[00:15.50]第二句歌词\n[00:20.00]第三句歌词\n[00:25.00]第四句歌词`,
      translation: `[00:10.05]First line\n[00:15.40]Second line`,
    },
    { filterMetadata: true }
  );
  assert.equal(lrcParsed.lines.length, 4);
  assert.equal(lrcParsed.lines[0]!.text, '第一句歌词');
  assert.equal(lrcParsed.lines[0]!.translation, 'First line');

  const yrcParsed = parseLyricsPayload({
    main: {
      format: 'yrc',
      text: '[1000,2000](1000,500,0)你(1500,500,0)好(2000,1000,0)世界',
    },
  });
  assert.equal(yrcParsed.isWordTimed, true);
  assert.equal(yrcParsed.lines[0]!.words?.length, 3);
  const cursor = findLyricCursor(yrcParsed.lines, 1750);
  assert.equal(cursor.lineIndex, 0);
  assert.equal(cursor.wordIndex, 1);
  assert.ok(cursor.wordProgress >= 0.49 && cursor.wordProgress <= 0.51);

  const ttmlParsed = parseLyricsPayload({
    main: {
      format: 'ttml',
      text: `<tt><body><div><p begin="00:02.000" end="00:04.000" ttm:agent="v2"><span begin="00:02.000" end="00:03.000">Hello </span><span begin="00:03.000" end="00:04.000">Coda</span><span ttm:role="x-translation">你好 Coda</span></p></div></body></tt>`,
    },
  });
  assert.equal(ttmlParsed.isWordTimed, true);
  assert.equal(ttmlParsed.lines[0]!.agent, 'secondary');
  assert.equal(ttmlParsed.lines[0]!.translation, '你好 Coda');

  const krcParsed = parseLyricsPayload({ lrc: '[1000,2500]<0,500,0>红<500,800,0>豆' });
  assert.equal(krcParsed.isWordTimed, true);
  assert.equal(krcParsed.lines[0]!.text, '红豆');
  assert.equal(krcParsed.lines[0]!.words?.[1]?.startMs, 1500);

  const lrcxParsed = parseLyricsPayload({ lrc: '[00:01.00]如<0,400>愿<400,600>' });
  assert.equal(lrcxParsed.isWordTimed, true);
  assert.equal(lrcxParsed.lines[0]!.text, '如愿');
  assert.equal(lrcxParsed.lines[0]!.words?.length, 2);
});

test('歌词解析支持 QRC、YRC 括号保留、LRC 空时间戳截断、KRC 前导文本、邻域双轨对齐与纯音乐判定', () => {
  // 1. QRC 逐字解析（含词内括号、HTML 实体与头部元标签跳过）
  const qrcParsed = parseLyricsPayload({
    main: {
      format: 'qrc',
      text: `[ti:测试曲]\n[offset:0]\n[kana:0]\n[1000,2500]夜(1000,400)色(1400,600)(合)(2000,500) &amp; 风(2500,1000)\n[4000,1500]晴(4000,700)天(4700,800)`,
    },
    translation: '[1080,2500]Night(1080,500) &amp; Wind(1580,500)\n[4100,1500]Sunny(4100,800)',
  });
  assert.equal(qrcParsed.isWordTimed, true);
  assert.equal(qrcParsed.lines.length, 2);
  assert.equal(qrcParsed.lines[0]!.text, '夜色(合) & 风');
  assert.equal(qrcParsed.lines[0]!.words?.map((w) => w.text).join(''), qrcParsed.lines[0]!.text);
  assert.equal(qrcParsed.lines[0]!.translation, 'Night & Wind');
  assert.equal(qrcParsed.lines[1]!.translation, 'Sunny');

  // 2. YRC 保留词内括号与首尾空白规整
  const yrcParen = parseLyricsPayload({
    main: { format: 'yrc', text: '[1000,2000](1000,500,0) 合(1500,500,0)(唱)(2000,500,0)吧 ' },
  });
  assert.equal(yrcParen.lines[0]!.text, '合(唱)吧');
  assert.equal(yrcParen.lines[0]!.words?.map((w) => w.text).join(''), '合(唱)吧');

  // 3. LRC 空时间戳截断上一句时长
  const lrcBarrier = parseLyricsPayload({
    lrc: '[01:20.00]第一句\n[01:25.00]\n[01:35.00]第二句',
  });
  assert.equal(lrcBarrier.lines.length, 2);
  assert.equal(lrcBarrier.lines[0]!.endMs, 85_000);

  // 4. KRC 首标签前导文本兼容
  const krcLead = parseLyricsPayload({
    main: { format: 'krc', text: '[1000,2000]男：<200,500,0>星<700,600,0>河' },
  });
  assert.equal(krcLead.lines[0]!.text, '男：星河');
  assert.equal(krcLead.lines[0]!.words?.[0]?.startMs, 1000);
  assert.equal(krcLead.lines[0]!.words?.[0]?.endMs, 1200);

  // 5. 两阶段消费双轨对齐：同译文绝不重复贴给邻近无译文行，且受邻域边界约束
  const aligned = parseLyricsPayload({
    lrc: '[00:10.00]第一句\n[00:10.25]插句无译文\n[00:15.00]第二句',
    translation: '[00:10.00]Line One\n[00:15.12]Line Two',
  });
  assert.equal(aligned.lines[0]!.translation, 'Line One');
  assert.equal(aligned.lines[1]!.translation, undefined);
  assert.equal(aligned.lines[2]!.translation, 'Line Two');

  // 6. 纯音乐占位文本自动识别为 instrumental
  const inst = parseLyricsPayload({ lrc: '[00:00.00]纯音乐，请欣赏' });
  assert.equal(inst.instrumental, true);
  assert.equal(inst.lines.length, 0);
});

test('极简矢量图标规范全端一致且为纯 iOS 实心填充剪影', () => {
  const keys = Object.keys(CODA_ICON_SPECS) as Array<keyof typeof CODA_ICON_SPECS>;
  assert.ok(keys.length >= 15);
  for (const key of keys) {
    const spec = CODA_ICON_SPECS[key];
    assert.equal(spec.duotonePaths.length, 0);
    assert.equal(spec.strokePaths.length, 0);
    assert.ok(spec.filledPaths.length > 0);
  }
});

test('播放队列支持顺序、循环、随机与下一首插队', () => {
  let q = setQueueTracks(sampleSongs, 0, 'repeat-all');
  const next1 = advanceQueue(q);
  assert.equal(next1.track?.id, '2');

  q = enqueueNext(q, sampleSongs[2]!);
  const next2 = advanceQueue(q);
  assert.equal(next2.track?.id, '3');

  const shuffled = setQueueMode(q, 'shuffle', () => 0.1);
  assert.equal(shuffled.order[0], shuffled.order[shuffled.cursor]);
});

test('封面取色算法能提取暖色调流光色板', () => {
  // 构造 16x16 橙红暖色图像
  const pixels = new Uint8ClampedArray(16 * 16 * 4);
  for (let i = 0; i < pixels.length; i += 4) {
    pixels[i] = 220;
    pixels[i + 1] = 88;
    pixels[i + 2] = 45;
    pixels[i + 3] = 255;
  }
  const palette = extractPaletteFromPixels(pixels);
  assert.equal(palette.blobs.length, 4);
  assert.equal(palette.isLight, false);
  assert.match(palette.accent, /^#[0-9a-f]{6}$/i);
});

test('听歌报告聚合统计准确', () => {
  const now = Date.now();
  const records: ListeningRecord[] = [
    { id: 'r1', songKey: getSongKey(sampleSongs[0]!), song: sampleSongs[0]!, playedAt: now - 3600_000, listenedMs: 200_000, completed: true },
    { id: 'r2', songKey: getSongKey(sampleSongs[0]!), song: sampleSongs[0]!, playedAt: now - 1800_000, listenedMs: 240_000, completed: true },
    { id: 'r3', songKey: getSongKey(sampleSongs[1]!), song: sampleSongs[1]!, playedAt: now - 900_000, listenedMs: 120_000, completed: false },
  ];
  const summary = generateListeningReport(records, 'week', now);
  assert.equal(summary.totalPlays, 3);
  assert.equal(summary.totalMs, 560_000);
  assert.equal(summary.topSongs[0]!.song.id, '1');
  assert.equal(summary.topSongs[0]!.playCount, 2);

  // 兼容 Rust Bridge 返回的字符串数组 artists 格式，防止格式化或统计崩溃
  const strArtistsSong = { ...sampleSongs[0]!, artists: ['王菲', '方大同'] as unknown as Song['artists'] };
  assert.equal(formatArtists(strArtistsSong.artists), '王菲 / 方大同');
  const strSummary = generateListeningReport(
    [{ id: 'r4', songKey: 'demo:99', song: strArtistsSong, playedAt: now - 1000, listenedMs: 60_000, completed: true }],
    'week',
    now
  );
  assert.equal(strSummary.topArtists[0]!.name, '王菲');
});

test('iOS 连续曲率圆角（Squircle）算法严格满足 G1/G2 曲率连续与胶囊无折角退化', () => {
  const m = computeIosSquircleCorner(24, 400);
  assert.ok(Math.abs(m.ext - 38.4) < 0.01, '24px 连续曲率圆角应延伸至 38.4px (1.6×r)');
  assert.equal(m.c2y, 0, '标准连续曲率圆角在直边衔接处应保持 κ=0 平滑起弯');
  assert.ok(m.c1 > m.c2x && m.c2x > m.p1x && m.p1x > m.m1x && m.m1x > m.m1y && m.m1y > m.p1y);

  // 校验 B1 终点与 B2 起点严格 G1 切线共线（误差 < 0.01°）
  const ang1 = Math.atan2(m.p1y - m.c2y, m.c2x - m.p1x);
  const ang2 = Math.atan2(m.m1y - m.p1y, m.p1x - m.m1x);
  assert.ok(Math.abs(ang1 - ang2) < 1e-4, 'B1 与 B2 衔接点必须零折角');

  const path = buildIosSquirclePath(300, 120, 20);
  assert.ok(path.startsWith('M 32 0 L 268 0'));
  assert.ok(path.endsWith('Z'));

  // 胶囊全圆约束下严格退化为无折角 3×30° 圆弧，不越界不自交
  const pill = computeIosSquircleCorner(31, 31);
  assert.ok(pill.ext <= 31.001);
  assert.ok(pill.c2y > 0, '胶囊圆弧模式需启用 c2y 保持 30° 零折角衔接');
  const pAng1 = Math.atan2(pill.p1y - pill.c2y, pill.c2x - pill.p1x);
  const pAng2 = Math.atan2(pill.m1y - pill.p1y, pill.p1x - pill.m1x);
  assert.ok(Math.abs(pAng1 - pAng2) < 1e-4, '胶囊模式衔接点同样必须零折角');
});
