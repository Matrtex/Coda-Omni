// 音乐库页：我喜欢、自建歌单、本地离线曲库导入与最近播放

import React, { useRef, useState } from 'react';
import { BarChart3, Clock, Disc3, FolderUp, Heart, Play, Plus, Trash2 } from 'lucide-react';
import { useApp } from '../state/AppContext';
import { TrackList } from '../components/common/TrackList';
import { MediaCard } from '../components/common/MediaCard';

type LibraryTab = 'liked' | 'playlists' | 'local' | 'recent';

export const LibraryPage: React.FC = () => {
  const {
    likedSongs,
    localPlaylists,
    createLocalPlaylist,
    deleteLocalPlaylist,
    localTracks,
    importLocalAudioFiles,
    history,
    playTracks,
    openDetail,
    setActiveTab,
  } = useApp();

  const [subTab, setSubTab] = useState<LibraryTab>('liked');
  const [newName, setNewName] = useState('');
  const fileRef = useRef<HTMLInputElement>(null);

  const recentUniqueSongs = (() => {
    const seen = new Set<string>();
    return history
      .filter((r) => {
        if (seen.has(r.songKey)) return false;
        seen.add(r.songKey);
        return true;
      })
      .map((r) => r.song);
  })();

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">音乐库</h1>
          <p className="page-subtitle">
            {likedSongs.length} 首喜欢 · {localPlaylists.length} 个自建歌单 · {localTracks.length} 首本地音频
          </p>
        </div>

        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
          <button className="btn btn-glass" onClick={() => fileRef.current?.click()}>
            <FolderUp size={16} />
            <span>导入本地音频 / LRC</span>
          </button>
          <button className="btn btn-glass" onClick={() => setActiveTab('coverflow')}>
            <Disc3 size={16} />
            <span>封面流</span>
          </button>
          <button className="btn btn-glass" onClick={() => setActiveTab('report')}>
            <BarChart3 size={16} />
            <span>听歌报告</span>
          </button>
        </div>

        <input
          ref={fileRef}
          type="file"
          multiple
          accept="audio/*,.lrc,.ttml"
          style={{ display: 'none' }}
          onChange={(e) => {
            if (e.target.files) void importLocalAudioFiles(e.target.files);
            e.target.value = '';
          }}
        />
      </div>

      <div style={{ marginBottom: 24 }}>
        <div className="pill-tabs">
          <button className={`pill-tab ${subTab === 'liked' ? 'active' : ''}`} onClick={() => setSubTab('liked')}>
            我喜欢（{likedSongs.length}）
          </button>
          <button
            className={`pill-tab ${subTab === 'playlists' ? 'active' : ''}`}
            onClick={() => setSubTab('playlists')}
          >
            歌单（{localPlaylists.length}）
          </button>
          <button className={`pill-tab ${subTab === 'local' ? 'active' : ''}`} onClick={() => setSubTab('local')}>
            本地离线（{localTracks.length}）
          </button>
          <button className={`pill-tab ${subTab === 'recent' ? 'active' : ''}`} onClick={() => setSubTab('recent')}>
            最近播放（{recentUniqueSongs.length}）
          </button>
        </div>
      </div>

      {subTab === 'liked' && (
        <section>
          {likedSongs.length > 0 && (
            <div style={{ marginBottom: 16 }}>
              <button className="btn btn-primary" onClick={() => void playTracks(likedSongs, 0)}>
                <Play size={16} fill="currentColor" />
                <span>播放全部我喜欢</span>
              </button>
            </div>
          )}
          <TrackList songs={likedSongs} showSourceTag emptyText="点击歌曲右侧的红心即可收藏到「我喜欢」" />
        </section>
      )}

      {subTab === 'playlists' && (
        <section>
          <div style={{ display: 'flex', gap: 10, marginBottom: 20, maxWidth: 460 }}>
            <div className="search-box" style={{ flex: 1 }}>
              <input
                placeholder="输入新歌单标题..."
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
              />
            </div>
            <button
              className="btn btn-primary"
              style={{ height: 44 }}
              onClick={() => {
                if (!newName.trim()) return;
                createLocalPlaylist(newName.trim());
                setNewName('');
              }}
            >
              <Plus size={16} />
              <span>新建歌单</span>
            </button>
          </div>

          {localPlaylists.length === 0 ? (
            <div className="empty-state">
              <Heart size={32} style={{ opacity: 0.4, marginBottom: 10 }} />
              <div style={{ color: 'var(--text-secondary)' }}>还没有自建歌单，上方输入名称即可创建</div>
            </div>
          ) : (
            <div className="card-grid">
              {localPlaylists.map((pl) => (
                <div key={pl.id} style={{ position: 'relative' }}>
                  <MediaCard
                    title={pl.title}
                    subtitle={`${pl.songs.length} 首歌曲`}
                    coverUrl={pl.coverUrl || pl.songs[0]?.coverUrl}
                    onClick={() =>
                      openDetail({
                        kind: 'playlist',
                        localPlaylistId: pl.id,
                        playlist: {
                          id: pl.id,
                          sourceId: 'local',
                          title: pl.title,
                          description: pl.description,
                          coverUrl: pl.coverUrl || pl.songs[0]?.coverUrl,
                          trackCount: pl.songs.length,
                        },
                      })
                    }
                    onQuickPlay={pl.songs.length > 0 ? () => void playTracks(pl.songs, 0) : undefined}
                  />
                  <button
                    className="btn-icon"
                    title="删除歌单"
                    style={{
                      position: 'absolute',
                      top: 8,
                      right: 8,
                      width: 30,
                      height: 30,
                      background: 'rgba(0,0,0,0.55)',
                      color: '#fff',
                    }}
                    onClick={() => deleteLocalPlaylist(pl.id)}
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {subTab === 'local' && (
        <section>
          <div className="glass-panel" style={{ marginBottom: 18, display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, flexWrap: 'wrap' }}>
            <div style={{ fontSize: 13.5, color: 'var(--text-secondary)' }}>
              无需安装任何插件即可直接拖入 MP3、FLAC、M4A、WAV、OGG 与同名 <code>.lrc</code> / <code>.ttml</code> 歌词文件播放。
            </div>
            <div style={{ display: 'flex', gap: 8 }}>
              <button className="btn btn-glass" onClick={() => fileRef.current?.click()}>
                <FolderUp size={15} />
                <span>选择文件</span>
              </button>
              {localTracks.length > 0 && (
                <button className="btn btn-primary" onClick={() => void playTracks(localTracks, 0)}>
                  <Play size={15} fill="currentColor" />
                  <span>播放全部</span>
                </button>
              )}
            </div>
          </div>
          <TrackList songs={localTracks} emptyText="将音频文件直接拖入窗口任意位置，或点击上方按钮导入" />
        </section>
      )}

      {subTab === 'recent' && (
        <section>
          {recentUniqueSongs.length === 0 ? (
            <div className="empty-state">
              <Clock size={32} style={{ opacity: 0.4, marginBottom: 10 }} />
              <div style={{ color: 'var(--text-secondary)' }}>播放超过 4 秒的歌曲会自动记入最近播放与听歌报告</div>
            </div>
          ) : (
            <TrackList songs={recentUniqueSongs} showSourceTag />
          )}
        </section>
      )}
    </div>
  );
};
