// 歌单 / 专辑 / 歌手详情页（封面取色融合头图、列表内检索与排序）

import React, { useEffect, useMemo, useState } from 'react';
import { ArrowLeft, Play, Search as SearchIcon, Shuffle } from 'lucide-react';
import { DEFAULT_PALETTE, formatArtists, formatDuration, getSongKey } from '@coda-omni/core';
import type { ArtworkPalette, Song } from '@coda-omni/core';
import { useApp, type DetailRoute } from '../state/AppContext';
import { bridgeApi, buildProxiedImageUrl } from '../services/bridgeApi';
import { extractArtworkPalette } from '../services/artworkColor';
import { generateCoverDataUri } from '../services/localAudio';
import { TrackList } from '../components/common/TrackList';

type SortKey = 'default' | 'title' | 'artist' | 'duration';

export const DetailPage: React.FC<{ route: DetailRoute }> = ({ route }) => {
  const { closeDetail, playTracks, localPlaylists, removeSongFromLocalPlaylist } = useApp();
  const [songs, setSongs] = useState<Song[]>([]);
  const [description, setDescription] = useState<string>('');
  const [coverUrl, setCoverUrl] = useState<string | undefined>(undefined);
  const [title, setTitle] = useState<string>('');
  const [subtitle, setSubtitle] = useState<string>('');
  const [loading, setLoading] = useState(false);
  const [heroPalette, setHeroPalette] = useState<ArtworkPalette>(DEFAULT_PALETTE);
  const [filterText, setFilterText] = useState('');
  const [sortBy, setSortBy] = useState<SortKey>('default');

  useEffect(() => {
    let cancelled = false;
    setFilterText('');
    setSortBy('default');

    if (route.kind === 'playlist' && route.localPlaylistId) {
      const pl = localPlaylists.find((p) => p.id === route.localPlaylistId);
      setTitle(pl?.title || route.playlist.title);
      setSubtitle(`自建歌单 · ${pl?.songs.length ?? 0} 首`);
      setDescription(pl?.description || '');
      const cover = pl?.coverUrl || pl?.songs[0]?.coverUrl;
      setCoverUrl(cover);
      setSongs(pl?.songs ?? []);
      void extractArtworkPalette(cover).then((p) => !cancelled && setHeroPalette(p));
      return;
    }

    setLoading(true);
    (async () => {
      try {
        if (route.kind === 'playlist') {
          setTitle(route.playlist.title);
          setCoverUrl(route.playlist.coverUrl);
          setSubtitle(route.playlist.creatorName || route.playlist.sourceId);
          const detail = await bridgeApi.invokeSource<{
            playlist?: { title?: string; description?: string; coverUrl?: string; creatorName?: string };
            songs: Song[];
          }>(route.playlist.sourceId, 'catalog@1', 'getPlaylistDetail', [route.playlist]);

          if (!cancelled) {
            const finalCover = detail.playlist?.coverUrl || route.playlist.coverUrl || detail.songs[0]?.coverUrl;
            setTitle(detail.playlist?.title || route.playlist.title);
            setDescription(detail.playlist?.description || route.playlist.description || '');
            setCoverUrl(finalCover);
            setSongs((detail.songs ?? []).map((s) => ({ ...s, sourceId: route.playlist.sourceId })));
            void extractArtworkPalette(finalCover).then((p) => !cancelled && setHeroPalette(p));
          }
        } else if (route.kind === 'album') {
          setTitle(route.album.title);
          setCoverUrl(route.album.coverUrl);
          setSubtitle(formatArtists(route.album.artists));
          const detail = await bridgeApi.invokeSource<{
            album?: { title?: string; description?: string; coverUrl?: string; company?: string };
            songs: Song[];
          }>(route.album.sourceId, 'catalog@1', 'getAlbumDetail', [route.album]);

          if (!cancelled) {
            const finalCover = detail.album?.coverUrl || route.album.coverUrl;
            setTitle(detail.album?.title || route.album.title);
            setDescription(detail.album?.description || route.album.description || '');
            setCoverUrl(finalCover);
            setSongs((detail.songs ?? []).map((s) => ({ ...s, sourceId: route.album.sourceId })));
            void extractArtworkPalette(finalCover).then((p) => !cancelled && setHeroPalette(p));
          }
        } else if (route.kind === 'artist') {
          setTitle(route.artist.name);
          setCoverUrl(route.artist.coverUrl);
          setSubtitle('歌手主页');
          const detail = await bridgeApi.invokeSource<{
            artist?: { name?: string; description?: string; coverUrl?: string };
            songs: Song[];
          }>(route.artist.sourceId, 'catalog@1', 'getArtistDetail', [route.artist]);

          if (!cancelled) {
            const finalCover = detail.artist?.coverUrl || route.artist.coverUrl || detail.songs[0]?.coverUrl;
            setTitle(detail.artist?.name || route.artist.name);
            setDescription(detail.artist?.description || route.artist.description || '');
            setCoverUrl(finalCover);
            setSongs((detail.songs ?? []).map((s) => ({ ...s, sourceId: route.artist.sourceId })));
            void extractArtworkPalette(finalCover).then((p) => !cancelled && setHeroPalette(p));
          }
        }
      } catch {
        if (!cancelled) setSongs([]);
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [route, localPlaylists]);

  const displayedSongs = useMemo(() => {
    const q = filterText.trim().toLowerCase();
    let list = q
      ? songs.filter(
          (s) => s.title.toLowerCase().includes(q) || formatArtists(s.artists).toLowerCase().includes(q)
        )
      : [...songs];

    if (sortBy === 'title') list.sort((a, b) => a.title.localeCompare(b.title, 'zh-CN'));
    if (sortBy === 'artist') list.sort((a, b) => formatArtists(a.artists).localeCompare(formatArtists(b.artists), 'zh-CN'));
    if (sortBy === 'duration') list.sort((a, b) => (b.durationMs ?? 0) - (a.durationMs ?? 0));
    return list;
  }, [songs, filterText, sortBy]);

  const totalDurationMs = useMemo(
    () => songs.reduce((acc, s) => acc + (s.durationMs ?? 0), 0),
    [songs]
  );

  const imgSrc = buildProxiedImageUrl(coverUrl) || generateCoverDataUri(title, subtitle);

  return (
    <div className="page-container">
      <div style={{ marginBottom: 16 }}>
        <button className="btn btn-glass" onClick={closeDetail}>
          <ArrowLeft size={16} />
          <span>返回</span>
        </button>
      </div>

      {/* 封面动态取色融合头图 */}
      <div
        className="detail-hero"
        style={{
          background: `linear-gradient(135deg, ${heroPalette.blobs[0]}cc 0%, ${heroPalette.blobs[1]}aa 52%, ${heroPalette.surface}ee 100%)`,
          color: '#fff',
        }}
      >
        <img
          src={imgSrc}
          alt={title}
          className="detail-hero-cover"
          style={route.kind === 'artist' ? { borderRadius: '50%' } : undefined}
        />

        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontSize: 12, fontWeight: 600, opacity: 0.8, marginBottom: 6 }}>
            {route.kind === 'playlist' ? '歌单' : route.kind === 'album' ? '专辑' : '歌手'}
          </div>
          <h1 style={{ margin: '0 0 8px', fontSize: 30, fontWeight: 700, letterSpacing: '-0.02em' }}>
            {title}
          </h1>
          <div style={{ fontSize: 14, opacity: 0.85, marginBottom: 10 }}>
            {subtitle} · {songs.length} 首歌曲{totalDurationMs > 0 ? ` · ${formatDuration(totalDurationMs)}` : ''}
          </div>
          {description && (
            <p
              style={{
                margin: '0 0 18px',
                fontSize: 13,
                opacity: 0.78,
                lineHeight: 1.55,
                display: '-webkit-box',
                WebkitLineClamp: 3,
                WebkitBoxOrient: 'vertical',
                overflow: 'hidden',
              }}
            >
              {description}
            </p>
          )}
          <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap' }}>
            <button
              className="btn btn-primary"
              style={{ height: 48, padding: '0 24px', background: '#fff', color: '#111', boxShadow: 'none' }}
              disabled={displayedSongs.length === 0}
              onClick={() => void playTracks(displayedSongs, 0)}
            >
              <Play size={17} fill="currentColor" />
              <span>播放全部</span>
            </button>
            <button
              className="btn"
              style={{ height: 48, padding: '0 22px', background: 'rgba(255,255,255,0.18)', color: '#fff' }}
              disabled={displayedSongs.length === 0}
              onClick={() => {
                const shuffled = [...displayedSongs].sort(() => Math.random() - 0.5);
                void playTracks(shuffled, 0);
              }}
            >
              <Shuffle size={16} />
              <span>随机播放</span>
            </button>
          </div>
        </div>
      </div>

      {/* 列表内过滤与排序 */}
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, marginBottom: 18, flexWrap: 'wrap' }}>
        <div className="search-box" style={{ maxWidth: 320, flex: 1 }}>
          <SearchIcon size={15} style={{ color: 'var(--text-tertiary)' }} />
          <input
            placeholder="在当前列表中筛选..."
            value={filterText}
            onChange={(e) => setFilterText(e.target.value)}
          />
        </div>

        <div className="pill-tabs">
          {(
            [
              ['default', '默认顺序'],
              ['title', '按歌名'],
              ['artist', '按歌手'],
              ['duration', '按时长'],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              className={`pill-tab ${sortBy === id ? 'active' : ''}`}
              onClick={() => setSortBy(id)}
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {loading ? (
        <div className="glass-panel" style={{ padding: 48, textAlign: 'center', color: 'var(--text-secondary)' }}>
          正在加载曲目列表...
        </div>
      ) : (
        <TrackList
          songs={displayedSongs}
          onRemoveFromList={
            route.kind === 'playlist' && route.localPlaylistId
              ? (song) => removeSongFromLocalPlaylist(route.localPlaylistId!, getSongKey(song))
              : undefined
          }
        />
      )}
    </div>
  );
};
