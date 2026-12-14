// 首页推荐：支持聚合与单平台液态玻璃切换；无插件时展示纯净宿主液态玻璃引导卡片。

import React, { useEffect, useRef, useState } from 'react';
import { Disc3, FolderUp, Play, Puzzle, RefreshCw, ShieldCheck, Sparkles } from 'lucide-react';
import type { Playlist, Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi } from '../services/bridgeApi';
import { MediaCard } from '../components/common/MediaCard';
import { TrackList } from '../components/common/TrackList';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';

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
            // 忽略未实现或需登录的块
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

        if (src.capabilities.includes('coda.charts@1')) {
          try {
            const charts = await bridgeApi.invokeSource<Playlist[]>(src.id, 'coda.charts@1', 'getToplists', []);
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
            <LiquidSegmentTabs
              value={selectedSourceId}
              onChange={setSelectedSourceId}
              ariaLabel="选择推荐平台"
              options={[
                { value: 'aggregate', label: '聚合' },
                ...activeSources.map((src) => ({ value: src.id, label: src.shortName })),
              ]}
            />
          )}

          {activeSources.length > 0 && (
            <GlassButton
              size="sm"
              icon={<RefreshCw size={14} />}
              iconPosition="start"
              disabled={loading}
              onClick={() => void loadFeed()}
            >
              {loading ? '刷新中...' : '刷新'}
            </GlassButton>
          )}
        </div>
      </div>

      {/* 无插件时的纯净宿主液态玻璃欢迎卡片 */}
      {activeSources.length === 0 && (
        <GlassCard live blur={4} className="section-block p-8 rounded-[28px]">
          <div style={{ position: 'relative', zIndex: 2 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 12 }}>
              <Sparkles size={20} style={{ color: 'var(--accent)' }} />
              <span style={{ fontSize: 13, fontWeight: 600, color: 'var(--accent)' }}>
                Coda-Omni 纯净全平台宿主 · 零内置第三方平台
              </span>
            </div>
            <h2 style={{ margin: '0 0 10px', fontSize: 25, fontWeight: 700, letterSpacing: '-0.02em' }}>
              好的音乐，没有“围墙”。
            </h2>
            <p
              style={{
                margin: '0 0 22px',
                fontSize: 14,
                color: 'var(--text-secondary)',
                maxWidth: 680,
                lineHeight: 1.65,
              }}
            >
              Coda-Omni 不内置、不预置、不分发任何商业音乐平台插件。你可以前往「插件与音源」导入你已有的{' '}
              <code>.codaplugin</code> 插件包或洛雪自定义音源脚本；也可以现在就拖入本机 MP3 / FLAC / M4A 音频与{' '}
              <code>.lrc</code> 歌词文件，即刻体验物理折射液态玻璃、封面流光背景、逐字同步歌词与 3D Cover Flow。
            </p>

            <div style={{ display: 'flex', gap: 12, flexWrap: 'wrap' }}>
              <GlassButton
                material="tinted"
                className="bg-[#fc3c44] text-white"
                icon={<Puzzle size={16} />}
                iconPosition="start"
                onClick={() => setActiveTab('plugins')}
              >
                前往安装 .codaplugin 插件
              </GlassButton>
              <GlassButton
                material="clear"
                icon={<FolderUp size={16} />}
                iconPosition="start"
                onClick={() => fileInputRef.current?.click()}
              >
                导入本地音频 / 歌词立即播放
              </GlassButton>
              <GlassButton
                material="clear"
                icon={<Disc3 size={16} />}
                iconPosition="start"
                onClick={() => setActiveTab('coverflow')}
              >
                预览 3D Cover Flow
              </GlassButton>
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
        </GlassCard>
      )}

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

      {localTracks.length > 0 && (
        <section className="section-block">
          <div className="section-header">
            <h2 className="section-title">本地离线音乐</h2>
            <GlassButton
              size="sm"
              icon={<Play size={14} fill="currentColor" />}
              iconPosition="start"
              onClick={() => void playTracks(localTracks, 0)}
            >
              播放全部（{localTracks.length}）
            </GlassButton>
          </div>
          <TrackList songs={localTracks.slice(0, 10)} />
        </section>
      )}

      {likedSongs.length > 0 && (
        <section className="section-block">
          <div className="section-header">
            <h2 className="section-title">我喜欢的音乐</h2>
            <GlassButton
              size="sm"
              icon={<Play size={14} fill="currentColor" />}
              iconPosition="start"
              onClick={() => void playTracks(likedSongs, 0)}
            >
              播放全部（{likedSongs.length}）
            </GlassButton>
          </div>
          <TrackList songs={likedSongs.slice(0, 8)} showSourceTag />
        </section>
      )}
    </div>
  );
};
