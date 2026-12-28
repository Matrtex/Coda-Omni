// 共享歌曲列表组件（严格 64px 行高 / 48px 封面 / 12px 水平留白）

import React, { useState } from 'react';
import { ArrowDown, ArrowUp, Heart, ListPlus, Music2, Play, Plus, Trash2 } from 'lucide-react';
import { formatAlbumName, formatArtists, formatDuration, getSongKey } from '@coda-omni/core';
import type { Song } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';

interface TrackListProps {
  songs: Song[];
  showSourceTag?: boolean;
  onMoveItem?: (fromIndex: number, toIndex: number) => void;
  onRemoveFromList?: (song: Song) => void;
  emptyText?: string;
}

export const TrackList: React.FC<TrackListProps> = ({
  songs,
  showSourceTag = false,
  onMoveItem,
  onRemoveFromList,
  emptyText = '暂无曲目',
}) => {
  const {
    currentSong,
    isPlaying,
    playTracks,
    isSongLiked,
    toggleLikeSong,
    addToNext,
    localPlaylists,
    addSongToLocalPlaylist,
    createLocalPlaylist,
    activeSources,
    authPlatforms,
  } = useApp();

  const [pickerSong, setPickerSong] = useState<Song | null>(null);
  const [newListName, setNewListName] = useState('');

  if (songs.length === 0) {
    return (
      <div className="empty-state" style={{ padding: '40px 24px' }}>
        <Music2 size={32} style={{ opacity: 0.4, marginBottom: 10 }} />
        <div style={{ color: 'var(--text-secondary)', fontSize: 13.5 }}>{emptyText}</div>
      </div>
    );
  }

  const currentKey = currentSong ? getSongKey(currentSong) : '';

  return (
    <>
      <div className="track-list">
        {songs.map((song, idx) => {
          const key = getSongKey(song);
          const isCurrent = key === currentKey;
          const liked = isSongLiked(song);
          const cover =
            buildProxiedImageUrl(song.coverUrl) ||
            generateCoverDataUri(song.title, formatArtists(song.artists));
          const albumName = formatAlbumName(song.album);

          const platformItem = authPlatforms.find((p) => p.source.id === song.sourceId);
          const sourceMeta = platformItem?.source || activeSources.find((s) => s.id === song.sourceId);
          const sourceLabel = song.sourceId === 'local' ? '本地' : (sourceMeta?.shortName || sourceMeta?.name || song.sourceId);
          const sourceIconUrl = platformItem?.auth.iconUrl ? buildProxiedImageUrl(platformItem.auth.iconUrl) : undefined;

          return (
            <div
              key={`${key}-${idx}`}
              className={`track-row ${isCurrent ? 'playing' : ''}`}
              onClick={() => void playTracks(songs, idx)}
            >
              <div className="track-index tabular-nums">
                {isCurrent && isPlaying ? <Play size={14} fill="currentColor" style={{ marginLeft: 1 }} /> : idx + 1}
              </div>

              <img className="track-cover" src={cover} alt={song.title} loading="lazy" />

              <div className="track-meta">
                <div className="track-title">
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{song.title}</span>
                  {song.fee === 1 && <span className="track-tag">VIP</span>}
                  {showSourceTag && (
                    <span
                      className="track-tag"
                      style={{ display: 'inline-flex', alignItems: 'center', gap: 4, padding: '1px 6px' }}
                    >
                      {sourceIconUrl && (
                        <img
                          src={sourceIconUrl}
                          alt=""
                          style={{ width: 11, height: 11, borderRadius: 2.5, objectFit: 'cover' }}
                        />
                      )}
                      {sourceLabel}
                    </span>
                  )}
                </div>
                <div className="track-artist">
                  {formatArtists(song.artists)}
                  {albumName ? ` · ${albumName}` : ''}
                </div>
              </div>

              <div className="track-actions" onClick={(e) => e.stopPropagation()}>
                <button
                  className={`btn-icon ${liked ? 'active' : ''}`}
                  title={liked ? '取消喜欢' : '添加到我喜欢'}
                  onClick={() => toggleLikeSong(song)}
                >
                  <Heart size={16} fill={liked ? 'currentColor' : 'none'} />
                </button>
                <button
                  className="btn-icon"
                  title="下一首播放"
                  onClick={() => addToNext(song)}
                >
                  <ListPlus size={16} />
                </button>
                <button
                  className="btn-icon"
                  title="收藏到歌单"
                  onClick={() => setPickerSong(song)}
                >
                  <Plus size={16} />
                </button>
                {onMoveItem && (
                  <>
                    <button
                      className="btn-icon"
                      title="上移"
                      disabled={idx === 0}
                      onClick={() => onMoveItem(idx, idx - 1)}
                    >
                      <ArrowUp size={15} />
                    </button>
                    <button
                      className="btn-icon"
                      title="下移"
                      disabled={idx === songs.length - 1}
                      onClick={() => onMoveItem(idx, idx + 1)}
                    >
                      <ArrowDown size={15} />
                    </button>
                  </>
                )}
                {onRemoveFromList && (
                  <button
                    className="btn-icon"
                    title="从列表移除"
                    onClick={() => onRemoveFromList(song)}
                  >
                    <Trash2 size={15} />
                  </button>
                )}
              </div>

              <div className="track-duration tabular-nums">{formatDuration(song.durationMs)}</div>
            </div>
          );
        })}
      </div>

      {/* 收藏到自建歌单弹窗 */}
      {pickerSong && (
        <div
          style={{
            position: 'fixed',
            inset: 0,
            zIndex: 100,
            background: 'rgba(0,0,0,0.55)',
            backdropFilter: 'blur(8px)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 20,
          }}
          onClick={() => setPickerSong(null)}
        >
          <div
            className="glass-panel"
            style={{ width: '100%', maxWidth: 380, background: 'var(--bg-elevated)' }}
            onClick={(e) => e.stopPropagation()}
          >
            <h3 style={{ margin: '0 0 6px', fontSize: 17 }}>收藏到歌单</h3>
            <p style={{ margin: '0 0 16px', fontSize: 12.5, color: 'var(--text-secondary)' }}>
              {pickerSong.title} · {formatArtists(pickerSong.artists)}
            </p>

            <div style={{ display: 'flex', gap: 8, marginBottom: 14 }}>
              <div className="search-box" style={{ flex: 1, height: 38 }}>
                <input
                  placeholder="新建歌单名称..."
                  value={newListName}
                  onChange={(e) => setNewListName(e.target.value)}
                />
              </div>
              <button
                className="btn btn-primary"
                style={{ height: 38 }}
                onClick={() => {
                  if (!newListName.trim()) return;
                  const pl = createLocalPlaylist(newListName.trim());
                  if (!pl) return;
                  if (!addSongToLocalPlaylist(pl.id, pickerSong)) return;
                  setNewListName('');
                  setPickerSong(null);
                }}
              >
                新建并加入
              </button>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 6, maxHeight: 240, overflowY: 'auto' }}>
              {localPlaylists.length === 0 ? (
                <div style={{ fontSize: 12.5, color: 'var(--text-tertiary)', padding: '12px 0', textAlign: 'center' }}>
                  还没有自建歌单，在上方输入名称即可创建
                </div>
              ) : (
                localPlaylists.map((pl) => (
                  <button
                    key={pl.id}
                    className="nav-item"
                    style={{ justifyContent: 'space-between', background: 'var(--bg-surface)' }}
                    onClick={() => {
                      if (!addSongToLocalPlaylist(pl.id, pickerSong)) return;
                      setPickerSong(null);
                    }}
                  >
                    <span>{pl.title}</span>
                    <span className="nav-item-badge">{pl.songs.length} 首</span>
                  </button>
                ))
              )}
            </div>
          </div>
        </div>
      )}
    </>
  );
};
