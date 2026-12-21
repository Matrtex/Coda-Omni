// 全屏影院级「正在播放」沉浸页：1:1 无外框纯白大图标播控、4px 极细进度/音量条、微描边音质徽章与景深大歌词。

import React, { useState } from 'react';
import {
  Clock,
  Heart,
  Laptop,
  ListMusic,
  MessageSquare,
  MessageSquareQuote,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume1,
  Volume2,
} from 'lucide-react';
import { formatArtists, formatDuration, formatQualityLabel } from '@coda-omni/core';
import { useApp, usePlaybackProgress } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { LiquidGlassCapsule } from '../common/LiquidGlassUI';
import { LyricsPanel } from './LyricsPanel';
import { CommentsPanel, QueuePanel } from './CommentsQueuePanel';

type RightPanelTab = 'lyrics' | 'comments' | 'queue';

export const NowPlayingOverlay: React.FC = () => {
  const {
    nowPlayingOpen,
    setNowPlayingOpen,
    currentSong,
    currentAudio,
    isPlaying,
    palette,
    queue,
    togglePlayPause,
    playNext,
    playPrevious,
    seekToMs,
    cyclePlayMode,
    isSongLiked,
    toggleLikeSong,
    preferences,
    updatePreferences,
    sleepTimerEndsAt,
    setSleepTimerMinutes,
  } = useApp();
  const { positionMs, durationMs } = usePlaybackProgress();

  const [rightTab, setRightTab] = useState<RightPanelTab>('lyrics');
  const [mobileShowRight, setMobileShowRight] = useState(false);
  const [sleepMenuOpen, setSleepMenuOpen] = useState(false);

  if (!nowPlayingOpen || !currentSong) return null;

  const cover =
    buildProxiedImageUrl(currentSong.coverUrl) ||
    generateCoverDataUri(currentSong.title, formatArtists(currentSong.artists));

  const liked = isSongLiked(currentSong);
  const qualityText = currentAudio?.quality
    ? formatQualityLabel(currentAudio.quality, {
        bitrate: currentAudio.bitrate,
        sizeBytes: currentAudio.size,
        durationMs: currentAudio.durationMs ?? durationMs,
      }).split(' · ')[0]
    : '高品质';

  const maxDur = Math.max(durationMs, 1000);
  const safePos = Math.min(positionMs, maxDur);
  const remainMs = Math.max(0, durationMs - positionMs);
  const volPct = Math.round(preferences.volume * 100);
  const sleepRemainMin = sleepTimerEndsAt
    ? Math.max(1, Math.ceil((sleepTimerEndsAt - Date.now()) / 60_000))
    : null;

  const switchPanel = (tab: RightPanelTab) => {
    if (rightTab === tab && mobileShowRight) {
      setMobileShowRight(false);
    } else {
      setRightTab(tab);
      setMobileShowRight(true);
    }
  };

  return (
    <div className="now-playing-overlay dark" role="dialog" aria-label="正在播放">
      <div className="fluid-bg">
        <div className="fluid-blob b0" style={{ background: palette.blobs[0] }} />
        <div className="fluid-blob b1" style={{ background: palette.blobs[1] }} />
        <div className="fluid-blob b2" style={{ background: palette.blobs[2] }} />
        <div className="fluid-blob b3" style={{ background: palette.blobs[3] }} />
        <div className="fluid-scrim" />
      </div>

      <div className="np-content">
        <div className="np-grabber-wrap">
          <button
            className="np-grabber"
            aria-label="收起正在播放"
            title="收起正在播放"
            onClick={() => setNowPlayingOpen(false)}
          />
        </div>

        <div className="np-grid">
          <div className={`np-left ${mobileShowRight ? 'mobile-hidden' : ''}`}>
            <div className={`np-cover-stage ${isPlaying ? '' : 'paused'}`}>
              <img src={cover} alt={currentSong.title} />
            </div>

            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
              <div style={{ minWidth: 0 }}>
                <h2
                  style={{
                    margin: 0,
                    fontSize: 21,
                    fontWeight: 700,
                    letterSpacing: '-0.02em',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {currentSong.title}
                </h2>
                <div
                  style={{
                    marginTop: 3,
                    fontSize: 15,
                    color: 'rgba(255,255,255,0.68)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {formatArtists(currentSong.artists)}
                </div>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: 4, position: 'relative' }}>
                <button
                  className={`np-panel-icon ${liked ? 'active' : ''}`}
                  style={liked ? { color: '#fa2d48', background: 'transparent' } : undefined}
                  aria-label={liked ? '取消喜欢' : '喜欢'}
                  onClick={() => toggleLikeSong(currentSong)}
                >
                  <Heart size={20} fill={liked ? 'currentColor' : 'none'} />
                </button>
                <button
                  className={`np-panel-icon ${sleepRemainMin ? 'active' : ''}`}
                  aria-label="睡眠定时"
                  title={sleepRemainMin ? `${sleepRemainMin} 分钟后暂停` : '睡眠定时'}
                  onClick={() => setSleepMenuOpen((v) => !v)}
                >
                  <Clock size={18} />
                </button>
                {sleepMenuOpen && (
                  <LiquidGlassCapsule overlay live className="np-sleep-popover rounded-[16px]">
                    {[15, 30, 45, 60].map((m) => (
                      <button
                        key={m}
                        className="nav-item"
                        style={{ color: '#fff', height: 34 }}
                        onClick={() => {
                          setSleepTimerMinutes(m);
                          setSleepMenuOpen(false);
                        }}
                      >
                        {m} 分钟后暂停
                      </button>
                    ))}
                    {sleepRemainMin && (
                      <button
                        className="nav-item"
                        style={{ color: '#ff7b82', height: 34 }}
                        onClick={() => {
                          setSleepTimerMinutes(null);
                          setSleepMenuOpen(false);
                        }}
                      >
                        取消定时
                      </button>
                    )}
                  </LiquidGlassCapsule>
                )}
              </div>
            </div>

            {/* 极简无粗点细轨进度条 + 居中细描边音质徽章 */}
            <div>
              <input
                type="range"
                className="coda-range"
                aria-label="播放进度"
                min={0}
                max={maxDur}
                step={500}
                value={safePos}
                style={{
                  ['--attr-min' as string]: 0,
                  ['--attr-max' as string]: maxDur,
                  ['--control-value' as string]: safePos,
                }}
                onChange={(e) => seekToMs(Number(e.target.value))}
              />
              <div
                className="tabular-nums"
                style={{
                  display: 'grid',
                  gridTemplateColumns: '1fr auto 1fr',
                  alignItems: 'center',
                  marginTop: 2,
                  fontSize: 11.5,
                  color: 'rgba(255,255,255,0.62)',
                }}
              >
                <span>{formatDuration(positionMs)}</span>
                <span className="np-quality-badge">{qualityText}</span>
                <span style={{ textAlign: 'right' }}>-{formatDuration(remainMs)}</span>
              </div>
            </div>

            {/* 1:1 纯白无外框大符号播控 */}
            <div className="np-transport">
              <button
                className={`np-transport-btn ${queue.mode === 'shuffle' ? 'active' : ''}`}
                onClick={cyclePlayMode}
                title="随机 / 循环模式"
              >
                <Shuffle size={18} />
              </button>
              <button className="np-transport-btn" onClick={() => void playPrevious()} title="上一首">
                <SkipBack size={26} fill="currentColor" />
              </button>
              <button className="np-transport-btn play-hero" onClick={togglePlayPause} title={isPlaying ? '暂停' : '播放'}>
                {isPlaying ? (
                  <Pause size={36} fill="currentColor" />
                ) : (
                  <Play size={36} fill="currentColor" style={{ marginLeft: 4 }} />
                )}
              </button>
              <button className="np-transport-btn" onClick={() => void playNext(true)} title="下一首">
                <SkipForward size={26} fill="currentColor" />
              </button>
              <button
                className={`np-transport-btn ${queue.mode !== 'sequence' ? 'active' : ''}`}
                onClick={cyclePlayMode}
                title="循环模式"
              >
                {queue.mode === 'repeat-one' ? <Repeat1 size={18} /> : <Repeat size={18} />}
              </button>
            </div>

            {/* 极简无粗点双侧喇叭细轨音量条 */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <Volume1 size={15} style={{ opacity: 0.65, flexShrink: 0 }} />
              <input
                type="range"
                className="coda-range"
                aria-label="音量"
                min={0}
                max={100}
                step={1}
                value={volPct}
                style={{
                  ['--attr-min' as string]: 0,
                  ['--attr-max' as string]: 100,
                  ['--control-value' as string]: volPct,
                }}
                onChange={(e) => updatePreferences({ volume: Number(e.target.value) / 100 })}
              />
              <Volume2 size={15} style={{ opacity: 0.65, flexShrink: 0 }} />
            </div>

            {/* 极简底部设备与评论 / 队列 / 歌词切换 */}
            <div className="np-bottom-bar">
              <div
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 7,
                  fontSize: 12,
                  color: 'rgba(255,255,255,0.72)',
                }}
              >
                <Laptop size={14} />
                <span>
                  {preferences.autoMixEnabled ? 'AutoMix 已启用' : 'Web 原生音频'}
                  {sleepRemainMin ? ` · ${sleepRemainMin}m` : ''}
                </span>
              </div>

              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <button
                  className={`np-panel-icon ${rightTab === 'comments' ? 'active' : ''}`}
                  title="听友评论"
                  onClick={() => switchPanel('comments')}
                >
                  <MessageSquare size={17} />
                </button>
                <button
                  className={`np-panel-icon ${rightTab === 'queue' ? 'active' : ''}`}
                  title="播放队列"
                  onClick={() => switchPanel('queue')}
                >
                  <ListMusic size={17} />
                </button>
                <button
                  className={`np-panel-icon ${rightTab === 'lyrics' ? 'active' : ''}`}
                  title="沉浸歌词"
                  onClick={() => switchPanel('lyrics')}
                >
                  <MessageSquareQuote size={17} />
                </button>
              </div>
            </div>
          </div>

          <div className={`np-right ${!mobileShowRight ? 'mobile-hidden' : ''}`}>
            {mobileShowRight && (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 12,
                  marginBottom: 10,
                  cursor: 'pointer',
                }}
                onClick={() => setMobileShowRight(false)}
              >
                <img
                  src={cover}
                  alt={currentSong.title}
                  style={{ width: 46, height: 46, borderRadius: 10, objectFit: 'cover' }}
                />
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div
                    style={{
                      fontSize: 15,
                      fontWeight: 700,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {currentSong.title}
                  </div>
                  <div style={{ fontSize: 12.5, color: 'rgba(255,255,255,0.68)' }}>
                    {formatArtists(currentSong.artists)}
                  </div>
                </div>
                <button className="np-panel-icon active" aria-label="返回封面视图">
                  <MessageSquareQuote size={16} />
                </button>
              </div>
            )}

            {rightTab === 'lyrics' && <LyricsPanel visible={nowPlayingOpen} />}
            {rightTab === 'comments' && <CommentsPanel visible={nowPlayingOpen} />}
            {rightTab === 'queue' && <QueuePanel />}
          </div>
        </div>
      </div>
    </div>
  );
};
