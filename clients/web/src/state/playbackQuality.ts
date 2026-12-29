// 播放音质目录辅助工具：本地无损档位构造、档位可用性校验与提示文案归一化。

import {
  formatQualityLabel,
  getKnownQualityDisplayName,
  getQualityDisplayName,
  type AudioSource,
  type Quality,
  type Song,
  type TrackQualitiesResult,
  type TrackQualityOption,
} from '@coda-omni/core';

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

/** 统一解析音频展示文案：试听标志 → 可识别 actualQuality → 回执档 → 目录/兜底 */
export function formatResolvedAudioQualityLabel(
  audio: AudioSource | null | undefined,
  qualities: readonly TrackQualityOption[],
  fallbackQualityId?: string,
  durationMs?: number
): string {
  const isTrial = Boolean(audio?.isTrial || audio?.trial || audio?.isPreview);
  if (isTrial) {
    return '试听';
  }
  const actualId = audio?.actualQuality?.trim() ?? '';
  const knownActual = getKnownQualityDisplayName(actualId);
  if (knownActual) {
    return formatQualityLabel(actualId, {
      actualQuality: actualId,
      bitrate: audio?.bitrate,
      sizeBytes: audio?.size,
      durationMs: audio?.durationMs ?? durationMs,
    });
  }
  if (actualId) {
    const actualOption = findQualityOption(qualities, actualId);
    if (actualOption?.label && actualOption.label.trim().toLowerCase() !== actualId.toLowerCase()) {
      return formatQualityLabel(actualOption.label, {
        bitrate: audio?.bitrate,
        sizeBytes: audio?.size,
        durationMs: audio?.durationMs ?? durationMs,
      });
    }
  }
  const activeKey = audio?.quality?.trim() || fallbackQualityId?.trim() || '';
  const matchedOption = activeKey ? findQualityOption(qualities, activeKey) : undefined;
  if (audio?.quality?.trim()) {
    return formatQualityLabel(audio.quality, {
      bitrate: audio.bitrate,
      sizeBytes: audio.size,
      durationMs: audio.durationMs ?? durationMs,
      brandName: matchedOption?.label,
    });
  }
  if (matchedOption?.label) {
    return matchedOption.label;
  }
  return activeKey ? getQualityDisplayName(activeKey) : '高品质';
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
