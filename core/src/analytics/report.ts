// 听歌报告多周期聚合分析引擎（周 / 月 / 年 / 全部）

import type { ListeningRecord, Song } from '../models/music.js';
import { formatArtists } from '../models/music.js';

export type ReportPeriod = 'week' | 'month' | 'year' | 'all';

export interface RankedSong {
  song: Song;
  playCount: number;
  totalMs: number;
}

export interface RankedArtist {
  name: string;
  playCount: number;
  totalMs: number;
  coverUrl?: string;
}

export interface ListeningReportSummary {
  period: ReportPeriod;
  totalPlays: number;
  totalMs: number;
  uniqueSongs: number;
  uniqueArtists: number;
  topSongs: RankedSong[];
  topArtists: RankedArtist[];
  /** 24 小时分布（索引 0..23 为对应小时的播放次数） */
  hourlyDistribution: number[];
  /** 峰谷最常听歌时段小时 */
  peakHour: number;
  sourceBreakdown: Array<{ sourceId: string; count: number; ratio: number }>;
}

const PERIOD_WINDOW_MS: Record<Exclude<ReportPeriod, 'all'>, number> = {
  week: 7 * 24 * 3600 * 1000,
  month: 30 * 24 * 3600 * 1000,
  year: 365 * 24 * 3600 * 1000,
};

export function generateListeningReport(
  records: ListeningRecord[],
  period: ReportPeriod,
  now = Date.now()
): ListeningReportSummary {
  const cutoff = period === 'all' ? 0 : now - PERIOD_WINDOW_MS[period];
  const filtered = records.filter((r) => r.playedAt >= cutoff && r.listenedMs > 0);

  const songMap = new Map<string, RankedSong>();
  const artistMap = new Map<string, RankedArtist>();
  const sourceMap = new Map<string, number>();
  const hourlyDistribution = new Array<number>(24).fill(0);
  let totalMs = 0;

  for (const rec of filtered) {
    totalMs += rec.listenedMs;
    const hour = new Date(rec.playedAt).getHours();
    hourlyDistribution[hour] = (hourlyDistribution[hour] ?? 0) + 1;

    sourceMap.set(rec.song.sourceId, (sourceMap.get(rec.song.sourceId) ?? 0) + 1);

    const existingSong = songMap.get(rec.songKey);
    if (existingSong) {
      existingSong.playCount += 1;
      existingSong.totalMs += rec.listenedMs;
    } else {
      songMap.set(rec.songKey, {
        song: rec.song,
        playCount: 1,
        totalMs: rec.listenedMs,
      });
    }

    const artistNames = Array.isArray(rec.song.artists)
      ? (rec.song.artists as Array<{ name?: string } | string>)
          .map((a) => (typeof a === 'string' ? a.trim() : typeof a?.name === 'string' ? a.name.trim() : ''))
          .filter(Boolean)
      : formatArtists(rec.song.artists)
          .split(/\s*\/\s*/)
          .filter(Boolean);

    for (const artistName of artistNames) {
      const existingArtist = artistMap.get(artistName);
      if (existingArtist) {
        existingArtist.playCount += 1;
        existingArtist.totalMs += rec.listenedMs;
        if (!existingArtist.coverUrl && rec.song.coverUrl) {
          existingArtist.coverUrl = rec.song.coverUrl;
        }
      } else {
        artistMap.set(artistName, {
          name: artistName,
          playCount: 1,
          totalMs: rec.listenedMs,
          coverUrl: rec.song.coverUrl,
        });
      }
    }
  }

  const topSongs = Array.from(songMap.values())
    .sort((a, b) => b.playCount - a.playCount || b.totalMs - a.totalMs)
    .slice(0, 20);

  const topArtists = Array.from(artistMap.values())
    .sort((a, b) => b.playCount - a.playCount || b.totalMs - a.totalMs)
    .slice(0, 12);

  let peakHour = 21;
  let peakVal = -1;
  for (let h = 0; h < 24; h++) {
    if (hourlyDistribution[h]! > peakVal) {
      peakVal = hourlyDistribution[h]!;
      peakHour = h;
    }
  }

  const totalPlays = filtered.length;
  const sourceBreakdown = Array.from(sourceMap.entries())
    .map(([sourceId, count]) => ({
      sourceId,
      count,
      ratio: totalPlays > 0 ? count / totalPlays : 0,
    }))
    .sort((a, b) => b.count - a.count);

  return {
    period,
    totalPlays,
    totalMs,
    uniqueSongs: songMap.size,
    uniqueArtists: artistMap.size,
    topSongs,
    topArtists,
    hourlyDistribution,
    peakHour,
    sourceBreakdown,
  };
}
