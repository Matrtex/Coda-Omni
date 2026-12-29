// 核对播放回执和插件档位匹配，大小写歧义与未声明档位不得生成可切换能力。
import assert from 'node:assert/strict';
import test from 'node:test';
import { alignAudioQuality, normalizeQualities } from '../src/routes/mediaQuality.js';

test('声明标签优先，扩展档位保留插件回执，大小写歧义只接受精确匹配', () => {
  const rows = normalizeQualities([{ id: 'Mix', label: ' 现场 ' }, 'basic']);
  const audio = { url: 'mock:ok', quality: ' MIX ', qualityLabel: '旧名称' };
  assert.deepEqual(alignAudioQuality(audio, 'basic', rows), { ...audio, quality: 'Mix', qualityLabel: '现场' });
  const extra = { ...audio, quality: 'studio', qualityLabel: '录音室' };
  assert.deepEqual(alignAudioQuality(extra, 'basic', rows), extra);
  assert.deepEqual(rows.map((row) => row.id), ['Mix', 'basic']);
  rows.push({ id: 'mix', label: '混音', available: false });
  assert.equal(alignAudioQuality(audio, 'basic', rows).quality, 'MIX');
  assert.equal(alignAudioQuality({ ...audio, quality: 'mix' }, 'basic', rows).qualityLabel, '混音');
});
