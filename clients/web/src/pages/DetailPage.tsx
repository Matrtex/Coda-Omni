// 歌单 / 专辑 / 歌手详情页：封面动态取色头图融合液态玻璃动作按钮与排序透镜。

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronLeft, Download, ImageOff, ImagePlus, Pencil, Play, Search as SearchIcon, Shuffle } from 'lucide-react';
import { DEFAULT_PALETTE, formatArtists, formatDuration, getSongKey } from '@coda-omni/core';
import type { Album, ArtworkPalette, Song } from '@coda-omni/core';
import { useApp, type DetailRoute } from '../state/AppContext';
import { bridgeApi, buildProxiedImageUrl } from '../services/bridgeApi';
import { extractArtworkPalette } from '../services/artworkColor';
import { generateCoverDataUri } from '../services/localAudio';
import { processLocalCoverImageFile, resolveLocalPlaylistCover } from '../services/playlistCover';
import { buildPlaylistJsonFilename, downloadPlaylistJsonFile } from '../services/playlistFile';
import { TrackList } from '../components/common/TrackList';
import { MediaCard } from '../components/common/MediaCard';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';

type SortKey = 'default' | 'title' | 'artist' | 'duration';

export const DetailPage: React.FC<{ route: DetailRoute }> = ({ route }) => {
  const {
    closeDetail,
    openDetail,
    playTracks,
    localPlaylists,
    renameLocalPlaylist,
    setLocalPlaylistCover,
    removeSongFromLocalPlaylist,
    reorderLocalPlaylistTracks,
    exportPlaylistJson,
    notify,
  } = useApp();
  const [editingTitle, setEditingTitle] = useState(false);
  const [titleDraft, setTitleDraft] = useState('');
  const coverInputRef = useRef<HTMLInputElement>(null);
  const activeLocalPlaylist =
    route.kind === 'playlist' && route.localPlaylistId
      ? localPlaylists.find((p) => p.id === route.localPlaylistId)
      : undefined;
  const [songs, setSongs] = useState<Song[]>([]);
  const [artistAlbums, setArtistAlbums] = useState<Album[]>([]);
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
      const cover = resolveLocalPlaylistCover(pl);
      setCoverUrl(cover);
      setSongs(pl?.songs ?? []);
      void extractArtworkPalette(cover).then((p) => !cancelled && setHeroPalette(p));
      return;
    }

    setLoading(true);
    setArtistAlbums([]);
    (async () => {
      try {
        if (route.kind === 'playlist') {
          setTitle(route.playlist.title);
          setCoverUrl(route.playlist.coverUrl);
          setSubtitle(route.playlist.creatorName || route.playlist.sourceId);
          const { detail } = await bridgeApi.getDetail<{
            name?: string;
            title?: string;
            description?: string;
            coverUrl?: string;
            playlist?: { title?: string; description?: string; coverUrl?: string };
            songs?: Song[];
            tracks?: Song[];
          }>({ sourceId: route.playlist.sourceId, kind: 'playlist', id: route.playlist.id, name: route.playlist.title });

          if (!cancelled && detail) {
            const list = detail.songs ?? detail.tracks ?? [];
            const finalCover = detail.playlist?.coverUrl || detail.coverUrl || route.playlist.coverUrl || list[0]?.coverUrl;
            setTitle(detail.playlist?.title || detail.name || detail.title || route.playlist.title);
            setDescription(detail.playlist?.description || detail.description || route.playlist.description || '');
            setCoverUrl(finalCover);
            setSongs(list.map((s) => ({ ...s, sourceId: s.sourceId || route.playlist.sourceId })));
            void extractArtworkPalette(finalCover).then((p) => !cancelled && setHeroPalette(p));
          }
        } else if (route.kind === 'album') {
          const fallbackArtist = formatArtists(route.album.artists);
          setTitle(route.album.title);
          setCoverUrl(route.album.coverUrl);
          setSubtitle(fallbackArtist);
          const { detail } = await bridgeApi.getDetail<{
            name?: string;
            title?: string;
            description?: string;
            coverUrl?: string;
            artistName?: string;
            publishDate?: string;
            album?: { title?: string; description?: string; coverUrl?: string };
            songs?: Song[];
            tracks?: Song[];
          }>({
            sourceId: route.album.sourceId,
            kind: 'album',
            id: route.album.id,
            name: route.album.title,
            artist: fallbackArtist,
          });

          if (!cancelled && detail) {
            const list = detail.songs ?? detail.tracks ?? [];
            const finalCover = detail.album?.coverUrl || detail.coverUrl || route.album.coverUrl;
            setTitle(detail.album?.title || detail.name || detail.title || route.album.title);
            setSubtitle([detail.artistName || fallbackArtist, detail.publishDate].filter(Boolean).join(' · '));
            setDescription(detail.album?.description || detail.description || route.album.description || '');
            setCoverUrl(finalCover);
            setSongs(list.map((s) => ({ ...s, sourceId: s.sourceId || route.album.sourceId })));
            void extractArtworkPalette(finalCover).then((p) => !cancelled && setHeroPalette(p));
          }
        } else if (route.kind === 'artist') {
          setTitle(route.artist.name);
          setCoverUrl(route.artist.coverUrl);
          setSubtitle('歌手主页');
          const { detail } = await bridgeApi.getDetail<{
            name?: string;
            aliases?: string[];
            musicSize?: number;
            albumSize?: number;
            briefDesc?: string;
            avatarUrl?: string;
            coverUrl?: string;
            artist?: { name?: string; description?: string; coverUrl?: string };
            hotSongs?: Song[];
            songs?: Song[];
            albums?: Array<Album & { name?: string }>;
          }>({
            sourceId: route.artist.sourceId,
            kind: 'artist',
            id: route.artist.id,
            name: route.artist.name,
          });

          if (!cancelled && detail) {
            const list = detail.hotSongs ?? detail.songs ?? [];
            const finalCover = detail.avatarUrl || detail.artist?.coverUrl || detail.coverUrl || route.artist.coverUrl || list[0]?.coverUrl;
            const stats = [
              detail.aliases && detail.aliases.length > 0 ? detail.aliases.slice(0, 3).join(' / ') : '',
              detail.musicSize ? `${detail.musicSize} 首歌曲` : '',
              detail.albumSize ? `${detail.albumSize} 张专辑` : '',
            ].filter(Boolean);
            setTitle(detail.artist?.name || detail.name || route.artist.name);
            setSubtitle(stats.join(' · ') || '歌手主页');
            setDescription(detail.briefDesc || detail.artist?.description || route.artist.description || '');
            setCoverUrl(finalCover);
            setSongs(list.map((s) => ({ ...s, sourceId: s.sourceId || route.artist.sourceId })));
            setArtistAlbums(
              (detail.albums ?? []).map((a) => ({
                ...a,
                title: a.title || a.name || '未知专辑',
                sourceId: a.sourceId || route.artist.sourceId,
              }))
            );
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
    const list = q
      ? songs.filter(
          (s) => s.title.toLowerCase().includes(q) || formatArtists(s.artists).toLowerCase().includes(q)
        )
      : [...songs];

    if (sortBy === 'title') list.sort((a, b) => a.title.localeCompare(b.title, 'zh-CN'));
    if (sortBy === 'artist') {
      list.sort((a, b) => formatArtists(a.artists).localeCompare(formatArtists(b.artists), 'zh-CN'));
    }
    if (sortBy === 'duration') list.sort((a, b) => (b.durationMs ?? 0) - (a.durationMs ?? 0));
    return list;
  }, [songs, filterText, sortBy]);

  const totalDurationMs = useMemo(() => songs.reduce((acc, s) => acc + (s.durationMs ?? 0), 0), [songs]);
  const imgSrc = buildProxiedImageUrl(coverUrl) || generateCoverDataUri(title, subtitle);

  return (
    <div className="page-container">
      <div className="detail-top-nav">
        <button
          type="button"
          className="detail-back-btn"
          aria-label="返回"
          title="返回"
          onClick={closeDetail}
        >
          <ChevronLeft size={19} />
        </button>
        <span className="detail-back-crumb">
          {route.kind === 'playlist' ? '歌单详情' : route.kind === 'album' ? '专辑详情' : '歌手详情'}
        </span>
      </div>

      <div
        className="detail-hero dark"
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
          <h1 style={{ margin: '0 0 8px', fontSize: 30, fontWeight: 700, letterSpacing: '-0.02em' }}>{title}</h1>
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
            <GlassButton
              size="lg"
              material="tinted"
              className="bg-white !text-neutral-900"
              icon={<Play size={16} fill="currentColor" />}
              iconPosition="start"
              disabled={displayedSongs.length === 0}
              onClick={() => void playTracks(displayedSongs, 0)}
            >
              播放全部
            </GlassButton>
            <GlassButton
              size="lg"
              material="clear"
              className="!text-white"
              icon={<Shuffle size={16} />}
              iconPosition="start"
              disabled={displayedSongs.length === 0}
              onClick={() => {
                const shuffled = [...displayedSongs].sort(() => Math.random() - 0.5);
                void playTracks(shuffled, 0);
              }}
            >
              随机播放
            </GlassButton>
            {route.kind === 'playlist' && route.localPlaylistId && (
              <>
                <GlassButton
                  size="lg"
                  material="clear"
                  className="!text-white"
                  icon={<ImagePlus size={15} />}
                  iconPosition="start"
                  onClick={() => coverInputRef.current?.click()}
                >
                  {activeLocalPlaylist?.coverImage ? '更换封面' : '自选封面'}
                </GlassButton>
                {activeLocalPlaylist?.coverImage && (
                  <GlassButton
                    size="lg"
                    material="clear"
                    className="!text-white"
                    icon={<ImageOff size={15} />}
                    iconPosition="start"
                    onClick={() => setLocalPlaylistCover(route.localPlaylistId!, null)}
                  >
                    恢复默认封面
                  </GlassButton>
                )}
                <GlassButton
                  size="lg"
                  material="clear"
                  className="!text-white"
                  icon={<Pencil size={15} />}
                  iconPosition="start"
                  onClick={() => {
                    setTitleDraft(title);
                    setEditingTitle((prev) => !prev);
                  }}
                >
                  重命名
                </GlassButton>
                <input
                  ref={coverInputRef}
                  type="file"
                  accept="image/png,image/jpeg,image/webp,image/*"
                  style={{ display: 'none' }}
                  onChange={(e) => {
                    const file = e.target.files?.[0];
                    if (file && route.localPlaylistId) {
                      void processLocalCoverImageFile(file)
                        .then((processed) => setLocalPlaylistCover(route.localPlaylistId!, processed))
                        .catch((err) =>
                          notify(
                            err instanceof Error ? `封面处理失败：${err.message}` : '无法读取图片，已保留原封面'
                          )
                        );
                    }
                    e.target.value = '';
                  }}
                />
                <GlassButton
                  size="lg"
                  material="clear"
                  className="!text-white"
                  icon={<Download size={15} />}
                  iconPosition="start"
                  onClick={() => {
                    try {
                      downloadPlaylistJsonFile(
                        exportPlaylistJson(route.localPlaylistId!),
                        buildPlaylistJsonFilename(title)
                      );
                      notify(`已导出歌单「${title}」JSON`);
                    } catch (err) {
                      notify(err instanceof Error ? `导出失败：${err.message}` : '导出歌单失败');
                    }
                  }}
                >
                  导出 JSON
                </GlassButton>
              </>
            )}
          </div>
          {editingTitle && route.kind === 'playlist' && route.localPlaylistId && (
            <div style={{ display: 'flex', gap: 8, marginTop: 12, maxWidth: 360 }}>
              <input
                value={titleDraft}
                onChange={(e) => setTitleDraft(e.target.value)}
                placeholder="输入新的歌单名称"
                style={{
                  flex: 1,
                  height: 36,
                  padding: '0 12px',
                  borderRadius: 10,
                  border: '1px solid rgba(255,255,255,0.28)',
                  background: 'rgba(0,0,0,0.32)',
                  color: '#fff',
                }}
              />
              <GlassButton
                size="sm"
                material="tinted"
                className="bg-white !text-neutral-900"
                onClick={() => {
                  if (renameLocalPlaylist(route.localPlaylistId!, titleDraft)) {
                    setEditingTitle(false);
                  }
                }}
              >
                保存
              </GlassButton>
            </div>
          )}
        </div>
      </div>

      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          gap: 12,
          marginBottom: 18,
          flexWrap: 'wrap',
        }}
      >
        <div className="search-box" style={{ maxWidth: 320, flex: 1 }}>
          <SearchIcon size={15} style={{ color: 'var(--text-tertiary)' }} />
          <input placeholder="在当前列表中筛选..." value={filterText} onChange={(e) => setFilterText(e.target.value)} />
        </div>

        <LiquidSegmentTabs<SortKey>
          value={sortBy}
          onChange={setSortBy}
          ariaLabel="列表排序方式"
          options={[
            { value: 'default', label: '默认顺序' },
            { value: 'title', label: '按歌名' },
            { value: 'artist', label: '按歌手' },
            { value: 'duration', label: '按时长' },
          ]}
        />
      </div>

      {loading ? (
        <GlassCard className="p-12 text-center rounded-[22px]">
          <span style={{ color: 'var(--text-secondary)' }}>正在加载曲目列表...</span>
        </GlassCard>
      ) : (
        <>
          <TrackList
            songs={displayedSongs}
            showSourceTag={Boolean(route.kind === 'playlist' && route.localPlaylistId)}
            onMoveItem={
              route.kind === 'playlist' && route.localPlaylistId && sortBy === 'default' && !filterText.trim()
                ? (from, to) => reorderLocalPlaylistTracks(route.localPlaylistId!, from, to)
                : undefined
            }
            onRemoveFromList={
              route.kind === 'playlist' && route.localPlaylistId
                ? (song) => removeSongFromLocalPlaylist(route.localPlaylistId!, getSongKey(song))
                : undefined
            }
          />

          {route.kind === 'artist' && artistAlbums.length > 0 && (
            <section className="section-block" style={{ marginTop: 28 }}>
              <div className="section-header">
                <h2 className="section-title">专辑</h2>
              </div>
              <div className="card-grid">
                {artistAlbums.map((al) => (
                  <MediaCard
                    key={`${al.sourceId}-${al.id}`}
                    title={al.title}
                    subtitle={formatArtists(al.artists)}
                    coverUrl={al.coverUrl}
                    onClick={() => openDetail({ kind: 'album', album: al })}
                  />
                ))}
              </div>
            </section>
          )}
        </>
      )}
    </div>
  );
};
