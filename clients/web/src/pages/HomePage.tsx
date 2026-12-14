// 首页推荐：支持聚合与单平台切换；无插件时展示纯净宿主引导与本地音乐快速导入

import React, { useEffect, useRef, useState } from 'react';
import { Disc3, FolderUp, Play, Puzzle, RefreshCw, ShieldCheck, Sparkles } from 'lucide-react';
import type { Playlist, Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi } from '../services/bridgeApi';
import { MediaCard } from '../components/common/MediaCard';
import { TrackList } from '../components/common/TrackList';

interface HomeFeedBlock {
  key: string;
  sourceId: string;
  sourceName: string;
  title: string;
  layout: 'playlists' | 'songs';
  playlists?: Playlist[];
  songs?: Song[];
}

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
        // 1. 每日推荐歌曲 / 推荐歌单
        if (src.capabilities.includes('recommendations@1')) {
          try {
            const cols = await bridgeApi.invokeSource<Playlist[]>(
              src.id,
              'recommendations@1',
              'getRecommendedCollections',
              [12]
            );
            if (Array.isArray(cols) && cols.length > 0) {
              collected.push({
                key: `${src.id}-rec-pl`,
                sourceId: src.id,
                sourceName: src.name,
                title: `${src.shortName} · 推荐歌单`,
                layout: 'playlists',
                playlists: cols.map((p) => ({ ...p, sourceId: src.id })),
              });
            }
          } catch {
            // 忽略未实现或需要登录的块
          }

          try {
            const recSongs = await bridgeApi.invokeSource<Song[]>(
              src.id,
              'recommendations@1',
              'getRecommendedSongs',
              []
            );
            if (Array.isArray(recSongs) && recSongs.length > 0) {
              collected.push({
                key: `${src.id}-rec-songs`,
                sourceId: src.id,
                sourceName: src.name,
                title: `${src.shortName} · 为你挑选`,
                layout: 'songs',
                songs: recSongs.slice(0, 10).map((s) => ({ ...s, sourceId: src.id })),
              });
            }
          } catch {
            // 忽略
          }
        }

        // 2. 排行榜预览
        if (src.capabilities.includes('coda.charts@1')) {
          try {
            const charts = await bridgeApi.invokeSource<Playlist[]>(
              src.id,
              'coda.charts@1',
              'getToplists',
              []
            );
            if (Array.isArray(charts) && charts.length > 0) {
              collected.push({
                key: `${src.id}-charts`,
                sourceId: src.id,
                sourceName: src.name,
                title: `${src.shortName} · 热门榜单`,
                layout: 'playlists',
                playlists: charts.slice(0, 12).map((p) => ({ ...p, sourceId: src.id, type: 'chart' })),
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

  const greeting = (() => {
    const h = new Date().getHours();
    if (h < 6) return '夜深了，听首安静的歌';
    if (h < 12) return '早安，开启今日旋律';
    if (h < 18) return '午后好，好音乐没有围墙';
    return '晚上好，沉浸在声音的房间';
  })();

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">推荐</h1>
          <p className="page-subtitle">{greeting}</p>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
          {activeSources.length > 0 && (
            <div className="pill-tabs">
              <button
                className={`pill-tab ${selectedSourceId === 'aggregate' ? 'active' : ''}`}
                onClick={() => setSelectedSourceId('aggregate')}
              >
                聚合
              </button>
              {activeSources.map((src) => (
                <button
                  key={src.id}
                  className={`pill-tab ${selectedSourceId === src.id ? 'active' : ''}`}
                  onClick={() => setSelectedSourceId(src.id)}
                >
                  {src.shortName}
                </button>
              ))}
            </div>
          )}

          {activeSources.length > 0 && (
            <button className="btn btn-glass" onClick={() => void loadFeed()} disabled={loading}>
              <RefreshCw size={15} />
              <span>{loading ? '刷新中...' : '刷新'}</span>
            </button>
          )}
        </div>
      </div>

      {/* 无插件时的纯净宿主欢迎引导卡片 */}
      {activeSources.length === 0 && (
        <div
          className="glass-panel section-block"
          style={{
            padding: 32,
            borderRadius: 24,
            background:
              'linear-gradient(135deg, rgba(252,60,68,0.16) 0%, rgba(90,56,217,0.14) 55%, rgba(255,255,255,0.03) 100%)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 12 }}>
            <Sparkles size={20} style={{ color: 'var(--accent)' }} />
            <span style={{ fontSize: 13, fontWeight: 600, color: 'var(--accent)' }}>
              Coda-Omni 纯净全平台宿主 · 零内置第三方平台
            </span>
          </div>
          <h2 style={{ margin: '0 0 10px', fontSize: 24, fontWeight: 700, letterSpacing: '-0.02em' }}>
            好的音乐，没有“围墙”。
          </h2>
          <p style={{ margin: '0 0 22px', fontSize: 14, color: 'var(--text-secondary)', maxWidth: 680, lineHeight: 1.65 }}>
            Coda-Omni 不内置、不预置、不分发任何商业音乐平台插件。你可以前往「插件与音源」导入你已有的{' '}
            <code>.codaplugin</code> 插件包或洛雪自定义音源脚本；也可以现在就拖入本机 MP3 / FLAC / M4A 音频与{' '}
            <code>.lrc</code> 歌词文件，即刻体验封面流光背景、逐字同步歌词与 3D Cover Flow。
          </p>

          <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap' }}>
            <button className="btn btn-primary" onClick={() => setActiveTab('plugins')}>
              <Puzzle size={16} />
              <span>前往安装 .codaplugin 插件</span>
            </button>
            <button className="btn btn-glass" onClick={() => fileInputRef.current?.click()}>
              <FolderUp size={16} />
              <span>导入本地音频 / 歌词立即播放</span>
            </button>
            <button className="btn btn-glass" onClick={() => setActiveTab('coverflow')}>
              <Disc3 size={16} />
              <span>预览 3D Cover Flow</span>
            </button>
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

          <div
            style={{
              marginTop: 22,
              paddingTop: 16,
              borderTop: '1px solid var(--border-subtle)',
              display: 'flex',
              alignItems: 'center',
              gap: 8,
              fontSize: 12,
              color: 'var(--text-tertiary)',
            }}
          >
            <ShieldCheck size={15} />
            <span>以 PolyForm Noncommercial 1.0.0 开源发布 · 仅限非商业个人使用与学习研究</span>
          </div>
        </div>
      )}

      {/* 已加载插件推荐块 */}
      {blocks.map((block) => (
        <section key={block.key} className="section-block">
          <div className="section-header">
            <h2 className="section-title">{block.title}</h2>
          </div>

          {block.layout === 'playlists' && block.playlists && (
            <div className="horizontal-shelf">
              {block.playlists.map((pl) => (
                <div key={`${pl.sourceId}-${pl.id}`} style={{ width: 174, flexShrink: 0 }}>
                  <MediaCard
                    title={pl.title}
                    subtitle={pl.copywriter || pl.creatorName || block.sourceName}
                    coverUrl={pl.coverUrl}
                    badge={pl.type === 'chart' ? '榜单' : undefined}
                    onClick={() => openDetail({ kind: 'playlist', playlist: pl })}
                  />
                </div>
              ))}
            </div>
          )}

          {block.layout === 'songs' && block.songs && <TrackList songs={block.songs} showSourceTag />}
        </section>
      ))}

      {/* 本地离线与我喜欢快捷回放区块 */}
      {localTracks.length > 0 && (
        <section className="section-block">
          <div className="section-header">
            <h2 className="section-title">本地离线音乐</h2>
            <button className="btn btn-glass" onClick={() => void playTracks(localTracks, 0)}>
              <Play size={15} fill="currentColor" />
              <span>播放全部（{localTracks.length}）</span>
            </button>
          </div>
          <TrackList songs={localTracks.slice(0, 10)} />
        </section>
      )}

      {likedSongs.length > 0 && (
        <section className="section-block">
          <div className="section-header">
            <h2 className="section-title">我喜欢的音乐</h2>
            <button className="btn btn-glass" onClick={() => void playTracks(likedSongs, 0)}>
              <Play size={15} fill="currentColor" />
              <span>播放全部（{likedSongs.length}）</span>
            </button>
          </div>
          <TrackList songs={likedSongs.slice(0, 8)} showSourceTag />
        </section>
      )}
    </div>
  );
};
