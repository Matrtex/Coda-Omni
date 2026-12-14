// 全屏「正在播放」沉浸页：整合封面动态流光背景、主播控、睡眠定时与歌词/评论/队列切换。

import React, { useState } from 'react';
import {
  ChevronDown,
  Clock,
  Heart,
  ListMusic,
  MessageSquare,
  Music,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Sparkles,
  Volume2,
} from 'lucide-react';
import { formatArtists, formatDuration, formatQualityLabel } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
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
    positionMs,
    durationMs,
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

  const [rightTab, setRightTab] = useState<RightPanelTab>('lyrics');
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
      })
    : '标准';

  const sleepRemainMin = sleepTimerEndsAt
    ? Math.max(1, Math.ceil((sleepTimerEndsAt - Date.now()) / 60_000))
    : null;

  return (
    <div className="now-playing-overlay" role="dialog" aria-label="正在播放">
      <div className="fluid-bg">
        <div className="fluid-blob b0" style={{ background: palette.blobs[0] }} />
        <div className="fluid-blob b1" style={{ background: palette.blobs[1] }} />
        <div className="fluid-blob b2" style={{ background: palette.blobs[2] }} />
        <div className="fluid-blob b3" style={{ background: palette.blobs[3] }} />
        <div className="fluid-scrim" />
      </div>

      <div className="np-content">
        <div className="np-topbar">
          <button
            className="btn"
            style={{ background: 'rgba(255,255,255,0.12)', color: '#fff', height: 36, padding: '0 14px' }}
            onClick={() => setNowPlayingOpen(false)}
          >
            <ChevronDown size={18} />
            <span>收起</span>
          </button>

          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span
              style={{
                fontSize: 12,
                padding: '5px 12px',
                borderRadius: 999,
                background: 'rgba(255,255,255,0.13)',
                backdropFilter: 'blur(12px)',
              }}
            >
              {qualityText}
              {currentAudio?.resolvedBy ? ` · ${currentAudio.resolvedBy}` : ''}
            </span>

            {preferences.autoMixEnabled && (
              <span
                style={{
                  fontSize: 12,
                  padding: '5px 10px',
                  borderRadius: 999,
                  background: 'rgba(255,255,255,0.12)',
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                }}
              >
                <Sparkles size={13} /> AutoMix
              </span>
            )}

            <div style={{ position: 'relative' }}>
              <button
                className="btn"
                style={{
                  height: 34,
                  padding: '0 12px',
                  background: sleepRemainMin ? 'var(--accent)' : 'rgba(255,255,255,0.12)',
                  color: '#fff',
                  fontSize: 12,
                }}
                onClick={() => setSleepMenuOpen((v) => !v)}
              >
                <Clock size={14} />
                <span>{sleepRemainMin ? `${sleepRemainMin}m` : '定时'}</span>
              </button>
              {sleepMenuOpen && (
                <div
                  style={{
                    position: 'absolute',
                    right: 0,
                    top: 40,
                    width: 150,
                    background: 'rgba(18,20,28,0.92)',
                    backdropFilter: 'blur(20px)',
                    border: '1px solid rgba(255,255,255,0.15)',
                    borderRadius: 14,
                    padding: 6,
                    zIndex: 20,
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 4,
                  }}
                >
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
                </div>
              )}
            </div>
          </div>

          <div className="pill-tabs" style={{ background: 'rgba(255,255,255,0.12)', borderColor: 'rgba(255,255,255,0.14)' }}>
            <button
              className={`pill-tab ${rightTab === 'lyrics' ? 'active' : ''}`}
              style={{ color: '#fff', display: 'inline-flex', alignItems: 'center', gap: 5 }}
              onClick={() => setRightTab('lyrics')}
            >
              <Music size={14} /> 歌词
            </button>
            <button
              className={`pill-tab ${rightTab === 'comments' ? 'active' : ''}`}
              style={{ color: '#fff', display: 'inline-flex', alignItems: 'center', gap: 5 }}
              onClick={() => setRightTab('comments')}
            >
              <MessageSquare size={14} /> 评论
            </button>
            <button
              className={`pill-tab ${rightTab === 'queue' ? 'active' : ''}`}
              style={{ color: '#fff', display: 'inline-flex', alignItems: 'center', gap: 5 }}
              onClick={() => setRightTab('queue')}
            >
              <ListMusic size={14} /> 队列
            </button>
          </div>
        </div>

        <div className="np-grid">
          <div className="np-left">
            <div className={`np-cover-stage ${isPlaying ? '' : 'paused'}`}>
              <img src={cover} alt={currentSong.title} />
            </div>

            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
              <div style={{ minWidth: 0 }}>
                <h2
                  style={{
                    margin: 0,
                    fontSize: 22,
                    fontWeight: 700,
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {currentSong.title}
                </h2>
                <div
                  style={{
                    marginTop: 4,
                    fontSize: 15,
                    color: 'rgba(255,255,255,0.72)',
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                  }}
                >
                  {formatArtists(currentSong.artists)}
                </div>
              </div>
              <button
                className="btn-icon"
                style={{ color: liked ? '#ff4d6d' : 'rgba(255,255,255,0.8)', background: 'rgba(255,255,255,0.12)' }}
                onClick={() => toggleLikeSong(currentSong)}
              >
                <Heart size={19} fill={liked ? 'currentColor' : 'none'} />
              </button>
            </div>

            <div>
              <input
                type="range"
                className="np-scrubber"
                min={0}
                max={Math.max(durationMs, 1)}
                value={Math.min(positionMs, durationMs || 1)}
                onChange={(e) => seekToMs(Number(e.target.value))}
              />
              <div
                className="tabular-nums"
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  marginTop: 6,
                  fontSize: 12,
                  color: 'rgba(255,255,255,0.68)',
                }}
              >
                <span>{formatDuration(positionMs)}</span>
                <span>-{formatDuration(Math.max(0, durationMs - positionMs))}</span>
              </div>
            </div>

            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <button className="btn-icon" style={{ color: '#fff' }} onClick={cyclePlayMode} title="循环模式">
                {queue.mode === 'shuffle' ? (
                  <Shuffle size={19} />
                ) : queue.mode === 'repeat-one' ? (
                  <Repeat1 size={19} />
                ) : (
                  <Repeat size={19} />
                )}
              </button>
              <button className="btn-icon" style={{ color: '#fff', width: 46, height: 46 }} onClick={() => void playPrevious()}>
                <SkipBack size={26} fill="currentColor" />
              </button>
              <button
                style={{
                  width: 62,
                  height: 62,
                  borderRadius: '50%',
                  background: '#fff',
                  color: '#111',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  boxShadow: '0 12px 30px rgba(0,0,0,0.35)',
                }}
                onClick={togglePlayPause}
              >
                {isPlaying ? (
                  <Pause size={26} fill="currentColor" />
                ) : (
                  <Play size={26} fill="currentColor" style={{ marginLeft: 3 }} />
                )}
              </button>
              <button className="btn-icon" style={{ color: '#fff', width: 46, height: 46 }} onClick={() => void playNext(true)}>
                <SkipForward size={26} fill="currentColor" />
              </button>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, width: 92 }}>
                <Volume2 size={16} style={{ opacity: 0.78 }} />
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.01}
                  value={preferences.volume}
                  style={{ width: 66, accentColor: '#fff' }}
                  onChange={(e) => updatePreferences({ volume: parseFloat(e.target.value) })}
                />
              </div>
            </div>
          </div>

          <div className="np-right">
            {rightTab === 'lyrics' && <LyricsPanel visible={nowPlayingOpen} />}
            {rightTab === 'comments' && <CommentsPanel visible={nowPlayingOpen} />}
            {rightTab === 'queue' && <QueuePanel />}
          </div>
        </div>
      </div>
    </div>
  );
};
