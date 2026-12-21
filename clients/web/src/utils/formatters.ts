// Web 端通用紧凑数字格式化与 6 档音质选择清单（与 Windows 旗舰版 1:1 统一）。

import type { Quality } from '@coda-omni/core';

export interface QualityPickerOption {
  quality: Quality;
  title: string;
  tag: string;
}

/** 正在播放页 6 档弹性音质切换清单（从高到低） */
export const QUALITY_PICKER_OPTIONS: readonly QualityPickerOption[] = [
  { quality: 'jymaster', title: '超清母带', tag: 'Master' },
  { quality: 'hires', title: 'Hi-Res 臻音', tag: '24bit' },
  { quality: 'lossless', title: '无损音质', tag: 'FLAC' },
  { quality: 'exhigh', title: '极高音质', tag: '320k' },
  { quality: 'higher', title: '较高音质', tag: '192k' },
  { quality: 'standard', title: '标准音质', tag: '128k' },
];

/** 将评论总数格式化为紧凑角标（999 / 999+ / 2.2万 / 10万+） */
export function formatCommentCountCompact(total?: number | null): string {
  if (!total || !Number.isFinite(total) || total <= 0) return '';
  if (total >= 100_000) return '10万+';
  if (total >= 10_000) {
    const val = Math.round((total / 10_000) * 10) / 10;
    return `${Number.isInteger(val) ? String(val) : val.toFixed(1)}万`;
  }
  if (total > 999) return '999+';
  return String(Math.floor(total));
}

/** 归一化音质标识用于 6 档菜单高亮比对 */
export function normalizePickerQuality(quality?: string | null): Quality {
  const q = (quality ?? 'lossless').trim().toLowerCase();
  if (q === 'high') return 'exhigh';
  if (q === 'jymaster' || q === 'hires' || q === 'lossless' || q === 'exhigh' || q === 'higher' || q === 'standard') {
    return q;
  }
  return 'lossless';
}
