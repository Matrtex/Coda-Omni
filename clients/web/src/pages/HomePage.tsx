// Apple Music 风格主页排版：顶部细线大标题、竖版 4:5 编辑精选大卡、3 列缩进细线歌曲矩阵与齐整 5 列唱片货架。

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronRight, FolderUp, Play, RefreshCw } from 'lucide-react';
import { formatArtists, formatDuration, getSongKey } from '@coda-omni/core';
import type { Playlist, Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi, buildProxiedImageUrl } from '../services/bridgeApi';
import { generateCoverDataUri } from '../services/localAudio';
import { GlassButton, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';
import { PlatformOnboardingCard } from '../components/common/PlatformOnboardingCard';

interface HomeFeedBlock {
  key: string;
  sourceId: string;
  sourceName: string;
  title: string;
  layout: 'playlists' | 'songs' | 'charts';
  playlists?: Playlist[];
  songs?: Song[];
}

const EDITORIAL_EYEBROWS = ['每日精选', '编辑推荐', '私人漫游', '沉浸声景', '新辑速递', '器乐精选'];

const AppleSongMatrix: React.FC<{ songs: Song[] }> = ({ songs }) => {
  const { currentSong, isPlaying, playTracks } = useApp();
  const activeKey = currentSong ? getSongKey(currentSong) : '';

  return (
    <div className="am-song-grid">
      {songs.map((song, idx) => {
        const key = getSongKey(song);
        const isCurrent = key === activeKey;
        const cover =
          buildProxiedImageUrl(song.coverUrl) ||
          generateCoverDataUri(song.title, formatArtists(song.artists));
        const albumText = typeof song.album === 'string' ? song.album : (song.album?.name ?? '');

        return (
          <div
            key={`${key}-${idx}`}
            className={`am-song-cell ${isCurrent ? 'playing' : ''}`}
            onClick={() => void playTracks(songs, idx)}
          >
            <div className="am-song-cover-wrap">
              <img className="am-song-cover" src={cover} alt={song.title} loading="lazy" />
              {isCurrent && isPlaying && (
                <div className="am-song-playing-badge" aria-hidden="true">
                  <span className="am-eq-bar" style={{ height: 8 }} />
                  <span className="am-eq-bar" style={{ height: 14 }} />
                  <span className="am-eq-bar" style={{ height: 10 }} />
                </div>
              )}
            </div>

            <div className="am-song-body">
              <div style={{ flex: 1, minWidth: 0 }}>
                <div className="am-song-title">{song.title}</div>
                <div className="am-song-artist">
                  {formatArtists(song.artists)}
                  {albumText ? ` · ${albumText}` : ''}
                </div>
              </div>
              <div className="track-duration tabular-nums">{formatDuration(song.durationMs)}</div>
            </div>
          </div>
        );
      })}
    </div>
  );
};

export const HomePage: React.FC = () => {
  const {
    activeSources,
    selectedSourceId,
    setSelectedSourceId,
    setActiveTab,
    openDetail,
    playTracks,
    localTracks,
    likedSongs,
    localPlaylists,
    history,
    importLocalAudioFiles,
  } = useApp();

  const [blocks, setBlocks] = useState<HomeFeedBlock[]>([]);
  const [loading, setLoading] = useState(false);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const loadFeed = async () => {
    const enabled = activeSources.filter(
      (s) => s.mode === 'enabled' && (selectedSourceId === 'aggregate' || s.id === selectedSourceId)
    );
    if (enabled.length === 0) {
      setBlocks([]);
      return;
    }

    setLoading(true);
    const collected: HomeFeedBlock[] = [];

    await Promise.all(
      enabled.map(async (src) => {
        if (src.capabilities.includes('recommendations@1') || src.capabilities.includes('recommend@1')) {
          try {
            const agg = await bridgeApi.getRecommend(src.id);
            if (agg.playlists && agg.playlists.length > 0) {
              collected.push({
                key: `${src.id}-rec-pl`,
                sourceId: src.id,
                sourceName: src.name,
                title: '为你精选',
                layout: 'playlists',
                playlists: agg.playlists.map((p) => ({ ...p, sourceId: p.sourceId || src.id })),
              });
            }
            if (agg.tracks && agg.tracks.length > 0) {
              collected.push({
                key: `${src.id}-rec-songs`,
                sourceId: src.id,
                sourceName: src.name,
                title: '为你挑选',
                layout: 'songs',
                songs: agg.tracks.slice(0, 9).map((s) => ({ ...s, sourceId: s.sourceId || src.id })),
              });
            }
          } catch {
            // 忽略单个平台访客推荐失败
          }
        }

        if (src.capabilities.includes('coda.charts@1')) {
          try {
            const charts = await bridgeApi.invokeSource<Playlist[]>(src.id, 'coda.charts@1', 'getToplists', []);
            if (Array.isArray(charts) && charts.length > 0) {
              collected.push({
                key: `${src.id}-charts`,
                sourceId: src.id,
                sourceName: src.name,
                title: '热门榜单',
                layout: 'charts',
                playlists: charts.slice(0, 5).map((p) => ({ ...p, sourceId: src.id, type: 'chart' })),
              });
            }
          } catch {
            // 忽略
          }
        }
      })
    );

    setBlocks(collected);
    setLoading(false);
  };

  useEffect(() => {
    void loadFeed();
  }, [activeSources, selectedSourceId]);

  // 汇聚「为你精选」4 张竖版编辑大卡（优先推荐歌单，离线回退至本地歌单）
  const editorialPicks = useMemo<Playlist[]>(() => {
    const fromFeed = blocks.filter((b) => b.layout === 'playlists').flatMap((b) => b.playlists ?? []);
    if (fromFeed.length > 0) return fromFeed.slice(0, 4);
    return localPlaylists.slice(0, 4).map((pl) => ({
      id: pl.id,
      sourceId: 'local',
      title: pl.title,
      copywriter: pl.description || `${pl.songs.length} 首曲目`,
      coverUrl: pl.coverUrl || pl.songs[0]?.coverUrl,
      trackCount: pl.songs.length,
    }));
  }, [blocks, localPlaylists]);

  const songPicks = useMemo<Song[]>(() => {
    const fromFeed = blocks.filter((b) => b.layout === 'songs').flatMap((b) => b.songs ?? []);
    if (fromFeed.length > 0) return fromFeed.slice(0, 6);
    if (localTracks.length > 0) return localTracks.slice(0, 6);
    return likedSongs.slice(0, 6);
  }, [blocks, localTracks, likedSongs]);

  // 汇聚「最近播放」5 张 1:1 唱片
  const recentCovers = useMemo<Song[]>(() => {
    const seen = new Set<string>();
    const list: Song[] = [];
    for (const rec of history) {
      if (seen.has(rec.songKey)) continue;
      seen.add(rec.songKey);
      list.push(rec.song);
      if (list.length >= 5) break;
    }
    return list;
  }, [history]);

  const chartPlaylists = useMemo<Playlist[]>(
    () => blocks.filter((b) => b.layout === 'charts').flatMap((b) => b.playlists ?? []).slice(0, 5),
    [blocks]
  );

  const hasAnyContent =
    editorialPicks.length > 0 || songPicks.length > 0 || recentCovers.length > 0 || chartPlaylists.length > 0;

  return (
    <div className="page-container">
      <div className="am-page-header">
        <h1 className="am-page-title">主页</h1>

        <div className="am-header-actions">
          {activeSources.length > 0 && (
            <LiquidSegmentTabs
              value={selectedSourceId}
              onChange={setSelectedSourceId}
              ariaLabel="选择音乐来源"
              options={[
                { value: 'aggregate', label: '聚合' },
                ...activeSources.map((src) => ({ value: src.id, label: src.shortName })),
              ]}
            />
          )}

          <GlassButton
            size="sm"
            tint={0}
            icon={<FolderUp size={14} />}
            iconPosition="start"
            onClick={() => fileInputRef.current?.click()}
          >
            导入音频
          </GlassButton>

          {activeSources.length > 0 && (
            <GlassButton
              size="sm"
              tint={0}
              className="!w-8 !px-0"
              aria-label="刷新推荐"
              title="刷新推荐"
              disabled={loading}
              onClick={() => void loadFeed()}
            >
              <RefreshCw size={14} />
            </GlassButton>
          )}
        </div>
      </div>

      <input
        ref={fileInputRef}
        type="file"
        multiple
        accept="audio/*,.lrc,.ttml"
        style={{ display: 'none' }}
        onChange={(e) => {
          if (e.target.files) void importLocalAudioFiles(e.target.files);
          e.target.value = '';
        }}
      />

      {/* Section 1: Apple Music 标志性「为你精选」竖版 4:5 编辑大卡 */}
      {editorialPicks.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title">
              为你精选
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>

          <div className="am-editorial-shelf">
            {editorialPicks.map((pl, idx) => {
              const cover = buildProxiedImageUrl(pl.coverUrl) || generateCoverDataUri(pl.title);
              return (
                <div
                  key={`${pl.sourceId}-${pl.id}`}
                  className="am-editorial-item"
                  onClick={() => openDetail({ kind: 'playlist', playlist: pl })}
                >
                  <div className="am-editorial-eyebrow">
                    {EDITORIAL_EYEBROWS[idx % EDITORIAL_EYEBROWS.length]}
                  </div>
                  <div className="am-editorial-card">
                    <img className="am-editorial-img" src={cover} alt={pl.title} loading="lazy" />
                    <div className="am-editorial-footer">
                      <div className="am-editorial-meta">
                        <div className="am-editorial-title">{pl.title}</div>
                        <div className="am-editorial-sub">
                          {pl.copywriter || pl.creatorName || 'Coda-Omni 精选'}
                        </div>
                      </div>
                      <span className="am-editorial-play" aria-hidden="true">
                        <Play size={14} fill="currentColor" style={{ marginLeft: 1.5 }} />
                      </span>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* Section 2: Apple Music 3 列紧致缩进细线歌曲矩阵 */}
      {songPicks.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title">
              为你挑选
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
            <GlassButton
              size="sm"
              tint={0}
              icon={<Play size={13} fill="currentColor" style={{ marginLeft: 1 }} />}
              iconPosition="start"
              onClick={() => void playTracks(songPicks, 0)}
            >
              播放全部
            </GlassButton>
          </div>
          <AppleSongMatrix songs={songPicks} />
        </section>
      )}

      {/* Section 3: 最近播放（齐整 5 列 1:1 唱片墙） */}
      {recentCovers.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title">
              最近播放
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>
          <div className="am-square-grid">
            {recentCovers.map((song, idx) => {
              const cover =
                buildProxiedImageUrl(song.coverUrl) ||
                generateCoverDataUri(song.title, formatArtists(song.artists));
              return (
                <div
                  key={`${getSongKey(song)}-${idx}`}
                  className="am-square-card"
                  onClick={() => void playTracks(recentCovers, idx)}
                >
                  <div className="am-square-cover-wrap">
                    <img className="media-card-cover" src={cover} alt={song.title} loading="lazy" />
                  </div>
                  <div className="am-square-title">{song.title}</div>
                  <div className="am-square-sub">{formatArtists(song.artists)}</div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* Section 4: 热门榜单 */}
      {chartPlaylists.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title">
              热门榜单
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>
          <div className="am-square-grid">
            {chartPlaylists.map((pl) => {
              const cover = buildProxiedImageUrl(pl.coverUrl) || generateCoverDataUri(pl.title);
              return (
                <div
                  key={`${pl.sourceId}-${pl.id}`}
                  className="am-square-card"
                  onClick={() => openDetail({ kind: 'playlist', playlist: pl })}
                >
                  <div className="am-square-cover-wrap">
                    <img className="media-card-cover" src={cover} alt={pl.title} loading="lazy" />
                  </div>
                  <div className="am-square-title">{pl.title}</div>
                  <div className="am-square-sub">{pl.copywriter || '热门榜单'}</div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {!hasAnyContent && <PlatformOnboardingCard onImportAudioClick={() => fileInputRef.current?.click()} />}
    </div>
  );
};
