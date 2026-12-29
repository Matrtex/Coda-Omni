// 验证播放器尊重单曲声明、只读策略及插件自定义档位标识。

import assert from 'node:assert/strict';
import test from 'node:test';
import {
  findQualityOption,
  formatResolvedAudioQualityLabel,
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

test('统一音质文案优先试听标志，其次可识别 actualQuality，再回退回执档与目录', () => {
  const catalog = [
    { id: 'alac', label: '无损', available: true },
    { id: 'aac-256', label: '高质量', available: true },
    { id: 'higher', label: '较高', available: true },
  ];
  assert.equal(
    formatResolvedAudioQualityLabel(
      { url: 'http://x', quality: 'alac', actualQuality: 'aac-256', bitrate: 256_000 },
      catalog
    ),
    '高质量 · 256 kbps'
  );
  assert.equal(
    formatResolvedAudioQualityLabel(
      { url: 'http://x', quality: 'alac', actualQuality: 'alac', isTrial: true },
      catalog
    ),
    '试听'
  );
  assert.equal(
    formatResolvedAudioQualityLabel({ url: 'http://x', quality: 'higher', isTrial: true }, catalog),
    '试听'
  );
  assert.equal(
    formatResolvedAudioQualityLabel({ url: 'http://x', quality: 'higher', isTrial: false }, catalog),
    '较高'
  );
  assert.equal(
    formatResolvedAudioQualityLabel({ url: 'http://x', quality: 'alac', actualQuality: 'alac' }, catalog),
    '无损'
  );
});
