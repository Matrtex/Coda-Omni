// 核心共享引擎单元测试：覆盖音质、插件清单、多格式逐字歌词、队列状态机、封面取色与听歌报告。

import test from 'node:test';
import assert from 'node:assert/strict';
import {
  formatDuration,
  formatQualityLabel,
  validatePluginManifest,
  parseLyricsPayload,
  findLyricCursor,
  setQueueTracks,
  advanceQueue,
  enqueueNext,
  setQueueMode,
  extractPaletteFromPixels,
  generateListeningReport,
  getSongKey,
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
  assert.equal(formatQualityLabel('jymaster', { brandName: '母带全景' }), '母带（母带全景）');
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
});
