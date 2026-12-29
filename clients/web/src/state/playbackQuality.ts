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

function validCatalogLabel(id: string, rawLabel?: string): string | null {
  const label = rawLabel?.trim() ?? '';
  if (!label) return null;
  const trimmedId = id.trim();
  const isAsciiPlaceholder =
    Boolean(trimmedId) &&
    label.toLowerCase() === trimmedId.toLowerCase() &&
    /^[\x00-\x7f]+$/.test(label);
  if (isAsciiPlaceholder) return null;
  if (label.includes('试听') || /trial|preview/i.test(label)) return null;
  return getKnownQualityDisplayName(label) ?? label;
}

export function resolveQualityDisplayLabel(
  qualityId: string | undefined,
  qualities: readonly TrackQualityOption[]
): string {
  const key = qualityId?.trim() ?? '';
  if (!key) return '高品质';
  const known = getKnownQualityDisplayName(key);
  if (known) return known;
  const matched = findQualityOption(qualities, key);
  const catalog = validCatalogLabel(key, matched?.label);
  if (catalog) return catalog;
  return /[^\x00-\x7f]/.test(key) ? key : '未知音质';
}

/** 统一解析音频展示文案：试听标志 > 可识别 actualQuality > 可识别回执档 > 过滤占位 ID 后的有效目录标签 */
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
  const bitrateOpts = {
    bitrate: audio?.bitrate,
    sizeBytes: audio?.size,
    durationMs: audio?.durationMs ?? durationMs,
  };
  const actualId = audio?.actualQuality?.trim() ?? '';
  const knownActual = getKnownQualityDisplayName(actualId);
  if (knownActual) {
    return formatQualityLabel(actualId, { actualQuality: actualId, ...bitrateOpts });
  }
  const activeKey = audio?.quality?.trim() || fallbackQualityId?.trim() || '';
  const knownLogical = getKnownQualityDisplayName(activeKey);
  if (knownLogical) {
    return formatQualityLabel(activeKey, bitrateOpts);
  }
  if (actualId) {
    const actualOption = findQualityOption(qualities, actualId);
    const label = validCatalogLabel(actualId, actualOption?.label);
    if (label) {
      return formatQualityLabel(actualId, { ...bitrateOpts, brandName: label });
    }
  }
  if (activeKey) {
    const matchedOption = findQualityOption(qualities, activeKey);
    const label = validCatalogLabel(activeKey, matchedOption?.label);
    if (label) {
      return formatQualityLabel(activeKey, { ...bitrateOpts, brandName: label });
    }
    if (audio?.quality?.trim()) {
      return formatQualityLabel(activeKey, bitrateOpts);
    }
    return /[^\x00-\x7f]/.test(activeKey) ? activeKey : '未知音质';
  }
  return '高品质';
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
