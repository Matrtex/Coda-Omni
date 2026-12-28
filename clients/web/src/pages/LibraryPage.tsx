// 音乐库页：液态玻璃分段切换管理我喜欢、自建歌单、本地离线曲库与最近播放。

import React, { useRef, useState } from 'react';
import { BarChart3, Clock, Disc3, Download, FolderUp, Heart, ImagePlus, Play, Plus, Trash2, Upload, X } from 'lucide-react';
import { decodePlaylistExchange, playlistCoverImageToDataUri } from '@coda-omni/core';
import type { PlaylistCoverImage } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import {
  processLocalCoverImageFile,
  resolveLocalPlaylistCover,
  verifyImportedCoversInBrowser,
} from '../services/playlistCover';
import { buildPlaylistJsonFilename, downloadPlaylistJsonFile } from '../services/playlistFile';
import { TrackList } from '../components/common/TrackList';
import { MediaCard } from '../components/common/MediaCard';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';

type LibraryTab = 'liked' | 'playlists' | 'local' | 'recent';

export const LibraryPage: React.FC = () => {
  const {
    likedSongs,
    localPlaylists,
    createLocalPlaylist,
    deleteLocalPlaylist,
    exportPlaylistJson,
    exportAllPlaylistsJson,
    importPlaylistsJson,
    localTracks,
    importLocalAudioFiles,
    history,
    playTracks,
    openDetail,
    setActiveTab,
    notify,
  } = useApp();

  const [subTab, setSubTab] = useState<LibraryTab>('liked');
  const [newName, setNewName] = useState('');
  const [draftCover, setDraftCover] = useState<PlaylistCoverImage | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const playlistJsonRef = useRef<HTMLInputElement>(null);
  const draftCoverRef = useRef<HTMLInputElement>(null);

  const handlePickDraftCover = async (file: File) => {
    try {
      const processed = await processLocalCoverImageFile(file);
      setDraftCover(processed);
      notify('已选定歌单封面预览');
    } catch (err) {
      notify(err instanceof Error ? `封面处理失败：${err.message}` : '无法读取所选图片，已保留原封面');
    }
  };

  const handleImportPlaylistJson = async (file: File) => {
    try {
      const buf = await file.arrayBuffer();
      const text = new TextDecoder('utf-8', { fatal: true }).decode(buf);
      const preview = decodePlaylistExchange(text, Date.now(), { deferPlatformCoverDecode: true });
      await verifyImportedCoversInBrowser(preview);
      importPlaylistsJson(text, { coverPixelVerified: true });
    } catch (err) {
      notify(err instanceof Error ? `导入失败：${err.message}` : '无法导入，请检查歌单 JSON 格式与 UTF-8 编码');
    }
  };

  const handleExportAllPlaylists = () => {
    try {
      downloadPlaylistJsonFile(exportAllPlaylistsJson(), 'coda-playlists.json');
      notify(`已导出全部 ${localPlaylists.length} 个歌单 JSON`);
    } catch (err) {
      notify(err instanceof Error ? `导出失败：${err.message}` : '导出全部歌单失败');
    }
  };

  const handleExportSinglePlaylist = (id: string, title: string) => {
    try {
      downloadPlaylistJsonFile(exportPlaylistJson(id), buildPlaylistJsonFilename(title));
      notify(`已导出歌单「${title}」JSON`);
    } catch (err) {
      notify(err instanceof Error ? `导出失败：${err.message}` : '导出歌单失败');
    }
  };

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
          <GlassButton size="sm" icon={<FolderUp size={15} />} iconPosition="start" onClick={() => fileRef.current?.click()}>
            导入本地音频 / LRC
          </GlassButton>
          <GlassButton size="sm" icon={<Disc3 size={15} />} iconPosition="start" onClick={() => setActiveTab('coverflow')}>
            封面流
          </GlassButton>
          <GlassButton size="sm" icon={<BarChart3 size={15} />} iconPosition="start" onClick={() => setActiveTab('report')}>
            听歌报告
          </GlassButton>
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
        <LiquidSegmentTabs<LibraryTab>
          value={subTab}
          onChange={setSubTab}
          ariaLabel="音乐库分类"
          options={[
            { value: 'liked', label: `我喜欢 (${likedSongs.length})` },
            { value: 'playlists', label: `歌单 (${localPlaylists.length})` },
            { value: 'local', label: `本地离线 (${localTracks.length})` },
            { value: 'recent', label: `最近播放 (${recentUniqueSongs.length})` },
          ]}
        />
      </div>

      {subTab === 'liked' && (
        <section>
          {likedSongs.length > 0 && (
            <div style={{ marginBottom: 16 }}>
              <GlassButton
                material="tinted"
                className="bg-[#3f82f8] text-white"
                icon={<Play size={15} fill="currentColor" />}
                iconPosition="start"
                onClick={() => void playTracks(likedSongs, 0)}
              >
                播放全部我喜欢
              </GlassButton>
            </div>
          )}
          <TrackList songs={likedSongs} showSourceTag emptyText="点击歌曲右侧的红心即可收藏到「我喜欢」" />
        </section>
      )}

      {subTab === 'playlists' && (
        <section>
          <div style={{ display: 'flex', gap: 10, marginBottom: 20, flexWrap: 'wrap', alignItems: 'center' }}>
            <div
              style={{
                position: 'relative',
                width: 44,
                height: 44,
                borderRadius: 10,
                overflow: 'hidden',
                background: 'rgba(127,127,127,0.18)',
                border: '1px solid rgba(127,127,127,0.28)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                flexShrink: 0,
                cursor: 'pointer',
              }}
              title={draftCover ? '点击更换新建歌单封面' : '选择新建歌单封面（1:1 方形预览）'}
              onClick={() => draftCoverRef.current?.click()}
            >
              {draftCover ? (
                <img
                  src={playlistCoverImageToDataUri(draftCover)}
                  alt="新歌单封面预览"
                  style={{ width: '100%', height: '100%', objectFit: 'cover' }}
                />
              ) : (
                <ImagePlus size={18} style={{ opacity: 0.7 }} />
              )}
            </div>
            <div className="search-box" style={{ flex: 1, minWidth: 200, maxWidth: 300 }}>
              <input placeholder="输入新歌单标题..." value={newName} onChange={(e) => setNewName(e.target.value)} />
            </div>
            <GlassButton
              size="sm"
              icon={<ImagePlus size={14} />}
              iconPosition="start"
              onClick={() => draftCoverRef.current?.click()}
            >
              {draftCover ? '更换封面' : '选封面'}
            </GlassButton>
            {draftCover && (
              <GlassButton
                size="sm"
                icon={<X size={14} />}
                iconPosition="start"
                onClick={() => setDraftCover(null)}
              >
                移除封面
              </GlassButton>
            )}
            <GlassButton
              material="tinted"
              className="!h-11 bg-[#3f82f8] text-white"
              icon={<Plus size={15} />}
              iconPosition="start"
              onClick={() => {
                if (!newName.trim()) return;
                const created = createLocalPlaylist(newName.trim(), undefined, draftCover);
                if (!created) return;
                setNewName('');
                setDraftCover(null);
              }}
            >
              新建歌单
            </GlassButton>
            <GlassButton
              size="sm"
              icon={<Upload size={14} />}
              iconPosition="start"
              onClick={() => playlistJsonRef.current?.click()}
            >
              导入 JSON
            </GlassButton>
            <GlassButton
              size="sm"
              icon={<Download size={14} />}
              iconPosition="start"
              disabled={localPlaylists.length === 0}
              onClick={handleExportAllPlaylists}
            >
              导出全部
            </GlassButton>
            <input
              ref={draftCoverRef}
              type="file"
              accept="image/png,image/jpeg,image/webp,image/*"
              style={{ display: 'none' }}
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) void handlePickDraftCover(file);
                e.target.value = '';
              }}
            />
            <input
              ref={playlistJsonRef}
              type="file"
              accept=".json,application/json"
              style={{ display: 'none' }}
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) void handleImportPlaylistJson(file);
                e.target.value = '';
              }}
            />
          </div>

          {localPlaylists.length === 0 ? (
            <GlassCard className="p-10 text-center rounded-[22px]">
              <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
                <Heart size={32} style={{ opacity: 0.4, marginBottom: 10 }} />
                <div style={{ color: 'var(--text-secondary)' }}>还没有自建歌单，上方输入名称即可创建</div>
              </div>
            </GlassCard>
          ) : (
            <div className="card-grid">
              {localPlaylists.map((pl) => (
                <div key={pl.id} style={{ position: 'relative' }}>
                  <MediaCard
                    title={pl.title}
                    subtitle={`${pl.songs.length} 首歌曲`}
                    coverUrl={resolveLocalPlaylistCover(pl)}
                    onClick={() =>
                      openDetail({
                        kind: 'playlist',
                        localPlaylistId: pl.id,
                        playlist: {
                          id: pl.id,
                          sourceId: 'local',
                          title: pl.title,
                          description: pl.description,
                          coverUrl: resolveLocalPlaylistCover(pl),
                          trackCount: pl.songs.length,
                        },
                      })
                    }
                    onQuickPlay={pl.songs.length > 0 ? () => void playTracks(pl.songs, 0) : undefined}
                  />
                  <button
                    className="btn-icon"
                    title="导出此歌单 JSON"
                    style={{
                      position: 'absolute',
                      top: 8,
                      right: 44,
                      width: 30,
                      height: 30,
                      background: 'rgba(0,0,0,0.55)',
                      color: '#fff',
                    }}
                    onClick={() => handleExportSinglePlaylist(pl.id, pl.title)}
                  >
                    <Download size={13} />
                  </button>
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
          <GlassCard className="mb-5 p-5 rounded-[20px]">
            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                gap: 12,
                flexWrap: 'wrap',
              }}
            >
              <div style={{ fontSize: 13.5, color: 'var(--text-secondary)' }}>
                无需安装任何插件即可直接拖入 MP3、FLAC、M4A、WAV、OGG 与同名 <code>.lrc</code> / <code>.ttml</code>{' '}
                歌词文件播放。
              </div>
              <div style={{ display: 'flex', gap: 8 }}>
                <GlassButton size="sm" icon={<FolderUp size={14} />} iconPosition="start" onClick={() => fileRef.current?.click()}>
                  选择文件
                </GlassButton>
                {localTracks.length > 0 && (
                  <GlassButton
                    size="sm"
                    material="tinted"
                    className="bg-[#3f82f8] text-white"
                    icon={<Play size={14} fill="currentColor" />}
                    iconPosition="start"
                    onClick={() => void playTracks(localTracks, 0)}
                  >
                    播放全部
                  </GlassButton>
                )}
              </div>
            </div>
          </GlassCard>
          <TrackList songs={localTracks} emptyText="将音频文件直接拖入窗口任意位置，或点击上方按钮导入" />
        </section>
      )}

      {subTab === 'recent' && (
        <section>
          {recentUniqueSongs.length === 0 ? (
            <GlassCard className="p-10 text-center rounded-[22px]">
              <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
                <Clock size={32} style={{ opacity: 0.4, marginBottom: 10 }} />
                <div style={{ color: 'var(--text-secondary)' }}>播放超过 4 秒的歌曲会自动记入最近播放与听歌报告</div>
              </div>
            </GlassCard>
          ) : (
            <TrackList songs={recentUniqueSongs} showSourceTag />
          )}
        </section>
      )}
    </div>
  );
};
