// 归一化单曲与平台音质目录，保留插件的自定义档位、顺序、权限及说明。

import { findDeclaredQuality, qualityLabelHint, type AudioSource } from '@coda-omni/core';
import type { Song, TrackQualitiesResult, TrackQualityOption } from '@coda-omni/core';
import type { PluginHostManager } from '../runtime/pluginHost.js';

export function normalizeQualities(raw: unknown): TrackQualityOption[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const options: TrackQualityOption[] = [];
  for (const value of raw) {
    const item = typeof value === 'string' ? { id: value } : value;
    if (!item || typeof item !== 'object') continue;
    const key = item.id ?? item.quality;
    const id = typeof key === 'string' ? key.trim() : '';
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const label = item.label ?? item.title;
    const available = item.available !== false;
    const selectable = item.selectable !== false;
    const rawReason = typeof item.reason === 'string' ? item.reason.trim() : '';
    const reason = rawReason || (!available || !selectable ? '暂不可用' : undefined);
    options.push({
      ...item,
      id,
      label: typeof label === 'string' && label.trim() ? label.trim() : id,
      available,
      selectable,
      ...(reason ? { reason } : {}),
    });
  }
  return options;
}

/** 播放回执只补充展示信息，绝不把未声明档位写入可请求的能力表。 */
export function alignAudioQuality(audio: AudioSource, tier: string, rows: TrackQualityOption[]): AudioSource {
  const id = (typeof audio.quality === 'string' && audio.quality.trim()) || tier;
  const match = findDeclaredQuality(rows, id);
  const quality = match?.id ?? id;
  const label = qualityLabelHint(quality, match?.label);
  return { ...audio, quality, ...(label ? { qualityLabel: label } : {}) };
}

export async function trackQualityCatalog(manager: PluginHostManager, song: Song): Promise<TrackQualitiesResult> {
  const rt = manager.getSourceRuntime(song.sourceId);
  const profile = rt?.profile;
  let raw: unknown;
  if (rt?.capabilities['playback.audio@1']?.getTrackQualities) {
    try {
      raw = await manager.invokeCapability(song.sourceId, 'playback.audio@1', 'getTrackQualities', [song], 3000);
    } catch {
      // 旧插件或查询超时时只使用当前音源自身的声明。
    }
  }
  const data = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  const items = Array.isArray(data.qualities) ? data.qualities : data.items;
  const dynamic = normalizeQualities(Array.isArray(raw) ? raw : items);
  const profileQualities = normalizeQualities(profile?.qualities);
  const qualities = dynamic.length ? [...dynamic] : profileQualities;
  if (dynamic.length) {
    for (const q of dynamic) {
      const source = findDeclaredQuality(profileQualities, q.id);
      if (source && q.label.toLowerCase() === q.id.toLowerCase()) q.label = source.label;
    }
    const head: TrackQualityOption[] = [];
    const tail: TrackQualityOption[] = [];
    for (let idx = 0; idx < profileQualities.length; idx++) {
      const pq = profileQualities[idx]!;
      if (pq.available || pq.selectable !== false) continue;
      if (qualities.some((q) => q.id.toLowerCase() === pq.id.toLowerCase())) continue;
      const disabledTier: TrackQualityOption = {
        ...pq,
        available: false,
        selectable: false,
        reason: pq.reason?.trim() || '暂不可用',
      };
      if (idx === 0) head.push(disabledTier);
      else tail.push(disabledTier);
    }
    if (head.length) qualities.unshift(...head);
    if (tail.length) qualities.push(...tail);
  }
  const canSwitch = typeof data.supportsQualitySwitch === 'boolean'
    ? data.supportsQualitySwitch
    : profile?.supportsQualitySwitch;
  const preferred = data.defaultQuality ?? profile?.defaultQuality;
  return {
    sourceId: rt?.sourceId ?? song.sourceId,
    sourceName: rt?.name ?? song.sourceId,
    supportsQualitySwitch: qualities.length > 0 && (canSwitch ?? qualities.length > 1),
    defaultQuality:
      qualities.find((q) => q.id === preferred && q.available && q.selectable !== false)?.id ??
      qualities.find((q) => q.available && q.selectable !== false)?.id ??
      qualities[0]?.id,
    qualities,
    profile,
  };
}
