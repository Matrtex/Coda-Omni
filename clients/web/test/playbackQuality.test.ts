// 验证播放器尊重单曲声明、只读策略及插件自定义档位标识。

import assert from 'node:assert/strict';
import test from 'node:test';
import {
  findQualityOption,
  qualityOptionsForTrack,
  resolveQualityDisplayLabel,
} from '../src/state/playbackQuality.js';

const profile = [{ id: 'original', label: '原版', available: true }];
const song = {
  sourceId: 'demo',
  supportsQualitySwitch: true,
  qualities: [
    { id: 'Mix', label: '录音室', available: true },
    { id: 'mix', label: '现场', available: false, reason: '未授权' },
  ],
};

test('单曲优先于静态目录，保留独立标识、顺序和不可用原因', () => {
  const options = qualityOptionsForTrack(song, profile);
  assert.deepEqual(options.map((q) => q.id), ['Mix', 'mix']);
  assert.equal(resolveQualityDisplayLabel('Mix', options), '录音室');
  assert.equal(findQualityOption(options, 'mix')?.reason, '未授权');
  assert.equal(findQualityOption(options, 'lossless'), undefined);
});

test('空目录不会出现通用档位，只有查询失败时才回到静态目录', () => {
  assert.deepEqual(qualityOptionsForTrack(), []);
  assert.deepEqual(qualityOptionsForTrack({ ...song, qualities: [] }, profile), []);
  assert.deepEqual(qualityOptionsForTrack(undefined, profile), profile);
});

test('关闭切换时仅允许查看，不修改插件返回的原始对象', () => {
  const options = qualityOptionsForTrack({ ...song, supportsQualitySwitch: false });
  assert.ok(options.every((option) => option.selectable === false));
  assert.equal(options[1]?.reason, '未授权');
  assert.equal('selectable' in song.qualities[0]!, false);
});
