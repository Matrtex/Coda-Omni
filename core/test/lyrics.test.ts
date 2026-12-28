// 歌词引擎专项回归测试：覆盖偏移标签、逐字单调规整、TTML 嵌套和声与 dur、QRC/KRC/Enhanced LRC 边界及译文清理。

import test from 'node:test';
import assert from 'node:assert/strict';
import {
  findLyricCursor,
  parseKrc,
  parseLrc,
  parseLyricsPayload,
  parseQrc,
  parseTtml,
  parseYrc,
} from '../src/index.js';

test('标准 [offset:±ms] 全局偏移在 LRC/QRC/KRC/Enhanced LRC 上生效且不产生负时间戳', () => {
  const lrcAhead = parseLrc('[offset:500]\n[00:00.30]开头\n[00:02.00]第二句');
  assert.equal(lrcAhead.length, 2);
  assert.equal(lrcAhead[0]!.startMs, 0);
  assert.equal(lrcAhead[1]!.startMs, 1500);

  const lrcDelay = parseLrc('[offset:-600]\n[00:01.00]<00:01.00>星<00:01.50>光<00:02.00>');
  assert.equal(lrcDelay.length, 1);
  assert.equal(lrcDelay[0]!.startMs, 1600);
  assert.equal(lrcDelay[0]!.text, '星光');
  assert.equal(lrcDelay[0]!.words?.[0]?.startMs, 1600);
  assert.equal(lrcDelay[0]!.words?.[1]?.startMs, 2100);

  const qrcOffset = parseQrc('[offset:200]\n[1000,1000]风(1000,500)吹(1500,500)');
  assert.equal(qrcOffset[0]!.startMs, 800);
  assert.equal(qrcOffset[0]!.words?.[0]?.startMs, 800);
  assert.equal(qrcOffset[0]!.words?.[1]?.startMs, 1300);
});

test('逐字时间戳倒挂或重叠时保持字序并单调修正，游标可平滑推进全句', () => {
  const yrc = parseYrc('[1000,2000](1000,600,-1)你(1500,500,0)好(1400,800,0)呀');
  assert.equal(yrc.length, 1);
  assert.equal(yrc[0]!.text, '你好呀');
  const words = yrc[0]!.words!;
  assert.equal(words.length, 3);
  assert.equal(words[0]!.startMs, 1000);
  assert.equal(words[0]!.endMs, 1500);
  assert.equal(words[1]!.startMs, 1500);
  assert.equal(words[1]!.endMs, 2000);
  assert.equal(words[2]!.startMs, 2000);
  assert.equal(words[2]!.endMs, 2200);

  const c1 = findLyricCursor(yrc, 1250);
  assert.equal(c1.wordIndex, 0);
  const c2 = findLyricCursor(yrc, 1750);
  assert.equal(c2.wordIndex, 1);
  const c3 = findLyricCursor(yrc, 2100);
  assert.equal(c3.wordIndex, 2);
});

test('TTML 栈式解析彻底隔离嵌套 x-bg 和声、保留 span 间空格、支持 dur 与缺省 p@begin、拦截 DTD', () => {
  const ttml = `<tt><body>
    <p begin="0s" dur="6s" ttm:agent="v2"><span begin="1s" dur="500ms">Hello</span> <span begin="2s" end="3s">Coda&amp;Co</span><span ttm:role="x-bg"><span begin="3s" end="4s">和</span><span begin="4s" end="5s">声</span></span><span ttm:role="x-translation">你好 Coda</span><span ttm:role="x-romanization">ni hao</span></p>
    <p ttm:agent="v20"><span begin="7s" dur="1s">缺省段首</span></p>
  </body></tt>`;
  const lines = parseTtml(ttml);
  assert.equal(lines.length, 2);
  assert.equal(lines[0]!.text, 'Hello Coda&Co');
  assert.equal(lines[0]!.words?.map((w) => w.text).join(''), 'Hello Coda&Co');
  assert.equal(lines[0]!.endMs, 6000);
  assert.equal(lines[0]!.agent, 'secondary');
  assert.equal(lines[0]!.translation, '你好 Coda');
  assert.equal(lines[0]!.romanization, 'ni hao');

  assert.equal(lines[1]!.startMs, 7000);
  assert.equal(lines[1]!.text, '缺省段首');
  assert.equal(lines[1]!.agent, 'primary');

  const unsafe = `<!DOCTYPE tt [<!ENTITY x "bad">]><tt><p begin="1s">&x;</p></tt>`;
  assert.equal(parseTtml(unsafe).length, 0);
});

test('QRC XML 包装解包与尾部标点保留、KRC 字面小于号与内嵌 [language:] 双语提取', () => {
  const qrcXml = `<QrcInfos><Lyric_1 LyricContent="[1000,500](甲(1000,500))&#10;[2000,500]乙(2000,500)！"/></QrcInfos>`;
  const qrcLines = parseLyricsPayload({ lrc: qrcXml }).lines;
  assert.equal(qrcLines.length, 2);
  assert.equal(qrcLines[0]!.text, '(甲)');
  assert.equal(qrcLines[1]!.text, '乙！');

  const langJson = JSON.stringify({
    content: [
      { type: 1, lyricContent: [['Hello World'], ['//'], ['星河万里']] },
      { type: 0, lyricContent: [['he', 'llo'], ['//'], ['xing', 'he']] },
    ],
  });
  const langB64 = Buffer.from(langJson, 'utf8').toString('base64');
  const krc = `[language:${langB64}]\n[1000,1000]<0,500,0>Hello <500,500,-1>World\n[2500,1000]<0,500,0>a &lt; b\n[4000,1000]<0,500,0>星<500,500,0>河`;
  const krcLines = parseKrc(krc);
  assert.equal(krcLines.length, 3);
  // 首行译文与原文完全一致，应自动抑制冗余翻译
  assert.equal(krcLines[0]!.translation, undefined);
  assert.equal(krcLines[0]!.romanization, 'he llo');
  assert.equal(krcLines[1]!.text, 'a < b');
  assert.equal(krcLines[1]!.translation, undefined);
  assert.equal(krcLines[2]!.translation, '星河万里');
  assert.equal(krcLines[2]!.romanization, 'xing he');
});

test('双轨对齐抑制与原文一致的冗余译文并保留有效双语', () => {
  const parsed = parseLyricsPayload({
    lrc: '[00:01.00]Hello World\n[00:05.00]Good Night',
    translation: '[00:01.00]  hello   world \n[00:05.00]晚安',
  });
  assert.equal(parsed.lines[0]!.translation, undefined);
  assert.equal(parsed.lines[1]!.translation, '晚安');
});
