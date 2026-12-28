// Apple Music 风格主页排版：顶部细线大标题、竖版 4:5 编辑精选大卡、3 列缩进细线歌曲矩阵与齐整水平唱片货架。

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronRight, FolderUp, Play, RefreshCw } from 'lucide-react';
import { formatArtists, getSongKey } from '@coda-omni/core';
import type { Album, Playlist, Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { buildProxiedImageUrl } from '../services/bridgeApi';
import { generateCoverDataUri } from '../services/localAudio';
import { CardPlayButton } from '../components/common/CardPlayButton';
import { GlassButton } from '../components/common/LiquidGlassUI';
import { PlatformOnboardingCard } from '../components/common/PlatformOnboardingCard';
import { HomeCollectionView, type HomeCollectionKind } from '../components/home/HomeCollectionView';
import { AppleSongMatrix, HorizontalShelf } from '../components/home/HomeShelves';
import { useHomeFeed } from '../components/home/useHomeFeed';
import { resolveLocalPlaylistCover } from '../services/playlistCover';

const EDITORIAL_EYEBROWS = ['每日精选', '编辑推荐', '私人漫游', '沉浸声景', '新辑速递', '器乐精选'];

export const HomePage: React.FC = () => {
  const {
    activeSources,
    authPlatforms,
    selectedSourceId,
    setSelectedSourceId,
    setActiveTab,
    openDetail,
    isPlaying,
    playTracks,
    togglePlayPause,
    localTracks,
    likedSongs,
    localPlaylists,
    history,
    importLocalAudioFiles,
  } = useApp();

  const {
    blocks,
    loading,
    loadFeed,
    currentSongKey,
    isCollectionPlaying,
    handleQuickPlayPlaylist,
    handleQuickPlayAlbum,
  } = useHomeFeed();

  const [openedSection, setOpenedSection] = useState<HomeCollectionKind | null>(null);
  const lastVerticalScrollRef = useRef(0);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const viewport = document.querySelector('.main-viewport');
    if (!viewport) return;
    const onScroll = () => {
      lastVerticalScrollRef.current = Date.now();
    };
    viewport.addEventListener('scroll', onScroll, { passive: true });
    return () => viewport.removeEventListener('scroll', onScroll);
  }, []);

  // 汇聚「为你精选」单行水平轮播推荐歌单（保留完整清单并向右自然露边，优先展示专属每日推荐）
  const editorialPicks = useMemo<Playlist[]>(() => {
    const fromFeed = blocks.filter((b) => b.layout === 'playlists').flatMap((b) => b.playlists ?? []);
    if (fromFeed.length > 0) return fromFeed.slice(0, 16);
    return localPlaylists.slice(0, 12).map((pl) => ({
      id: pl.id,
      sourceId: 'local',
      title: pl.title,
      copywriter: pl.description || `${pl.songs.length} 首曲目`,
      coverUrl: resolveLocalPlaylistCover(pl),
      trackCount: pl.songs.length,
    }));
  }, [blocks, localPlaylists]);

  const recommendAlbums = useMemo<Album[]>(
    () => blocks.filter((b) => b.layout === 'albums').flatMap((b) => b.albums ?? []).slice(0, 16),
    [blocks]
  );

  const songPicks = useMemo<Song[]>(() => {
    const fromFeed = blocks.filter((b) => b.layout === 'songs').flatMap((b) => b.songs ?? []);
    if (fromFeed.length > 0) return fromFeed.slice(0, 9);
    if (localTracks.length > 0) return localTracks.slice(0, 9);
    return likedSongs.slice(0, 9);
  }, [blocks, localTracks, likedSongs]);

  // 汇聚「最近播放」水平轮播 1:1 唱片
  const recentCovers = useMemo<Song[]>(() => {
    const seen = new Set<string>();
    const list: Song[] = [];
    for (const rec of history) {
      if (seen.has(rec.songKey)) continue;
      seen.add(rec.songKey);
      list.push(rec.song);
      if (list.length >= 16) break;
    }
    return list;
  }, [history]);

  const chartPlaylists = useMemo<Playlist[]>(
    () => blocks.filter((b) => b.layout === 'charts').flatMap((b) => b.playlists ?? []).slice(0, 16),
    [blocks]
  );

  const hasAnyContent =
    editorialPicks.length > 0 ||
    songPicks.length > 0 ||
    recommendAlbums.length > 0 ||
    recentCovers.length > 0 ||
    chartPlaylists.length > 0;

  const activeSourceName = useMemo(() => {
    if (selectedSourceId === 'aggregate') return null;
    return activeSources.find((s) => s.id === selectedSourceId)?.name ?? null;
  }, [activeSources, selectedSourceId]);

  const activeLoggedIn = useMemo(() => {
    if (selectedSourceId !== 'aggregate') {
      const exact = authPlatforms.find((p) => p.source.id === selectedSourceId && p.auth.loggedIn);
      if (exact) return exact;
    }
    return authPlatforms.find((p) => p.auth.loggedIn) ?? null;
  }, [authPlatforms, selectedSourceId]);

  const activeAvatar = buildProxiedImageUrl(activeLoggedIn?.auth.profile?.avatarUrl);

  if (openedSection) {
    const titleMap: Record<HomeCollectionKind, string> = {
      editorial: '为你精选',
      songs: '为你挑选',
      albums: '热门唱片与发现',
      recent: '最近播放',
      charts: '热门榜单',
    };
    return (
      <HomeCollectionView
        kind={openedSection}
        title={titleMap[openedSection]}
        playlists={openedSection === 'charts' ? chartPlaylists : editorialPicks}
        albums={recommendAlbums}
        songs={openedSection === 'recent' ? recentCovers : songPicks}
        currentSongKey={currentSongKey}
        isPlaying={isPlaying}
        isCollectionPlaying={isCollectionPlaying}
        onBack={() => setOpenedSection(null)}
        onOpenPlaylist={(pl) => openDetail({ kind: 'playlist', playlist: pl })}
        onQuickPlayPlaylist={(pl) => void handleQuickPlayPlaylist(pl)}
        onOpenAlbum={(al) => openDetail({ kind: 'album', album: al })}
        onQuickPlayAlbum={(al) => void handleQuickPlayAlbum(al)}
        onPlaySongs={(list, idx) => void playTracks(list, idx)}
        onTogglePlayPause={togglePlayPause}
      />
    );
  }

  return (
    <div className="page-container">
      <div className="am-page-header">
        <div>
          <h1 className="am-page-title">{activeSourceName || '主页'}</h1>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginTop: 4 }}>
            <span className="page-subtitle" style={{ margin: 0 }}>
              {activeSourceName ? `正在浏览 ${activeSourceName} 音源` : '全平台声源聚合推荐'}
            </span>
            {activeSourceName && (
              <GlassButton size="sm" tint={0} onClick={() => setSelectedSourceId('aggregate')}>
                返回全部
              </GlassButton>
            )}
          </div>
        </div>

        <div className="am-header-actions">
          {activeLoggedIn && (
            <button
              type="button"
              className="am-account-pill"
              title={`已登录 ${activeLoggedIn.source.name}`}
              onClick={() => setActiveTab('plugins')}
            >
              {activeAvatar ? (
                <img
                  className="am-account-avatar"
                  src={activeAvatar}
                  alt={activeLoggedIn.auth.profile?.nickname || activeLoggedIn.source.name}
                />
              ) : (
                <span className="am-account-dot" style={{ background: '#34d399' }} aria-hidden="true" />
              )}
              <span className="am-account-name">
                {activeLoggedIn.auth.profile?.nickname || activeLoggedIn.source.shortName}
              </span>
            </button>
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
            <h2 className="am-section-title" onClick={() => setOpenedSection('editorial')}>
              为你精选
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>

          <HorizontalShelf className="am-editorial-shelf" lastVerticalScrollRef={lastVerticalScrollRef}>
            {editorialPicks.map((pl, idx) => {
              const cover = buildProxiedImageUrl(pl.coverUrl) || generateCoverDataUri(pl.title);
              const playingThis = isCollectionPlaying(`pl:${pl.sourceId}:${pl.id}`);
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
                      <CardPlayButton
                        inline
                        isPlayingActive={playingThis}
                        label={playingThis ? `暂停 ${pl.title}` : `播放 ${pl.title}`}
                        onClick={() => void handleQuickPlayPlaylist(pl)}
                      />
                    </div>
                  </div>
                </div>
              );
            })}
          </HorizontalShelf>
        </section>
      )}

      {/* Section 2: Apple Music 3 列紧致缩进细线歌曲矩阵 */}
      {songPicks.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title" onClick={() => setOpenedSection('songs')}>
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

      {/* Section 3: 热门唱片与发现（单行水平轮播 1:1 专辑墙） */}
      {recommendAlbums.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title" onClick={() => setOpenedSection('albums')}>
              热门唱片与发现
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>
          <HorizontalShelf className="am-square-grid" lastVerticalScrollRef={lastVerticalScrollRef}>
            {recommendAlbums.map((al) => {
              const cover = buildProxiedImageUrl(al.coverUrl) || generateCoverDataUri(al.title);
              const playingThis = isCollectionPlaying(`al:${al.sourceId}:${al.id}`);
              return (
                <div
                  key={`${al.sourceId}-${al.id}`}
                  className="am-square-card"
                  onClick={() => openDetail({ kind: 'album', album: al })}
                >
                  <div className="am-square-cover-wrap">
                    <img className="media-card-cover" src={cover} alt={al.title} loading="lazy" />
                    <CardPlayButton
                      isPlayingActive={playingThis}
                      label={playingThis ? `暂停 ${al.title}` : `播放 ${al.title}`}
                      onClick={() => void handleQuickPlayAlbum(al)}
                    />
                  </div>
                  <div className="am-square-title">{al.title}</div>
                  <div className="am-square-sub">{al.artists ? formatArtists(al.artists) : al.releaseDate || '热门专辑'}</div>
                </div>
              );
            })}
          </HorizontalShelf>
        </section>
      )}

      {/* Section 4: 最近播放（单行水平轮播 1:1 唱片墙） */}
      {recentCovers.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title" onClick={() => setOpenedSection('recent')}>
              最近播放
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>
          <HorizontalShelf className="am-square-grid" lastVerticalScrollRef={lastVerticalScrollRef}>
            {recentCovers.map((song, idx) => {
              const songKey = getSongKey(song);
              const playingThis = isPlaying && songKey === currentSongKey;
              const cover =
                buildProxiedImageUrl(song.coverUrl) ||
                generateCoverDataUri(song.title, formatArtists(song.artists));
              return (
                <div
                  key={`${songKey}-${idx}`}
                  className="am-square-card"
                  onClick={() => void playTracks(recentCovers, idx)}
                >
                  <div className="am-square-cover-wrap">
                    <img className="media-card-cover" src={cover} alt={song.title} loading="lazy" />
                    <CardPlayButton
                      isPlayingActive={playingThis}
                      label={playingThis ? `暂停 ${song.title}` : `播放 ${song.title}`}
                      onClick={() => {
                        if (songKey === currentSongKey) togglePlayPause();
                        else void playTracks(recentCovers, idx);
                      }}
                    />
                  </div>
                  <div className="am-square-title">{song.title}</div>
                  <div className="am-square-sub">{formatArtists(song.artists)}</div>
                </div>
              );
            })}
          </HorizontalShelf>
        </section>
      )}

      {/* Section 5: 热门榜单 */}
      {chartPlaylists.length > 0 && (
        <section className="am-section">
          <div className="am-section-header">
            <h2 className="am-section-title" onClick={() => setOpenedSection('charts')}>
              热门榜单
              <ChevronRight size={18} className="am-section-chevron" />
            </h2>
          </div>
          <HorizontalShelf className="am-square-grid" lastVerticalScrollRef={lastVerticalScrollRef}>
            {chartPlaylists.map((pl) => {
              const cover = buildProxiedImageUrl(pl.coverUrl) || generateCoverDataUri(pl.title);
              const playingThis = isCollectionPlaying(`pl:${pl.sourceId}:${pl.id}`);
              return (
                <div
                  key={`${pl.sourceId}-${pl.id}`}
                  className="am-square-card"
                  onClick={() => openDetail({ kind: 'playlist', playlist: pl })}
                >
                  <div className="am-square-cover-wrap">
                    <img className="media-card-cover" src={cover} alt={pl.title} loading="lazy" />
                    <CardPlayButton
                      isPlayingActive={playingThis}
                      label={playingThis ? `暂停 ${pl.title}` : `播放 ${pl.title}`}
                      onClick={() => void handleQuickPlayPlaylist(pl)}
                    />
                  </div>
                  <div className="am-square-title">{pl.title}</div>
                  <div className="am-square-sub">{pl.copywriter || '热门榜单'}</div>
                </div>
              );
            })}
          </HorizontalShelf>
        </section>
      )}

      {!hasAnyContent && <PlatformOnboardingCard onImportAudioClick={() => fileInputRef.current?.click()} />}
    </div>
  );
};
