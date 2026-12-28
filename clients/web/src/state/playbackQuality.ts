// 播放音质目录辅助工具：本地无损档位构造、档位可用性校验与提示文案归一化。

import { getQualityDisplayName, type Quality, type Song, type TrackQualitiesResult, type TrackQualityOption } from '@coda-omni/core';

export const STANDARD_QUALITY_KEYS = new Set<string>([
  'standard',
  'higher',
  'exhigh',
  'lossless',
  'hires',
  'jyeffect',
  'sky',
  'jymaster',
]);

export function buildLocalTrackQualities(song: Song): TrackQualityOption[] {
  const fmt = String(song.data?.format || 'FLAC').toUpperCase();
  return [
    {
      id: 'lossless',
      label: '本地原声',
      badge: fmt,
      detail: '本地离线音频原始流',
      available: true,
      selectable: true,
    },
  ];
}

/** 只有单曲查询失败时才采用播放响应的静态目录。成功返回空列表也应保持为空。 */
export function qualityOptionsForTrack(
  catalog?: TrackQualitiesResult,
  fallback: TrackQualityOption[] = []
): TrackQualityOption[] {
  if (!catalog) return fallback;
  const options = catalog.qualities ?? [];
  return catalog.supportsQualitySwitch === false
    ? options.map((option) => ({ ...option, selectable: false }))
    : options;
}

export function findQualityOption(
  qualities: readonly TrackQualityOption[],
  qualityId: string
): TrackQualityOption | undefined {
  const target = qualityId.trim();
  return qualities.find((item) => item.id.trim() === target);
}

export function resolveQualityDisplayLabel(
  qualityId: string | undefined,
  qualities: readonly TrackQualityOption[]
): string {
  if (!qualityId) return '高品质';
  const matched = findQualityOption(qualities, qualityId);
  if (matched?.label && matched.label.trim().toLowerCase() !== qualityId.trim().toLowerCase()) {
    return matched.label;
  }
  return getQualityDisplayName(qualityId);
}

export function updateMediaSessionMetadata(song: Song, proxiedCover?: string): void {
  if (!('mediaSession' in navigator)) return;
  const artists = typeof song.artists === 'string'
    ? song.artists
    : song.artists.map((a) => a.name).filter(Boolean).join(' / ');
  navigator.mediaSession.metadata = new MediaMetadata({
    title: song.title,
    artist: artists || '未知歌手',
    album: typeof song.album === 'string' ? song.album : (song.album?.name ?? 'Coda-Omni'),
    artwork: song.coverUrl ? [{ src: proxiedCover || song.coverUrl, sizes: '512x512' }] : [],
  });
}
