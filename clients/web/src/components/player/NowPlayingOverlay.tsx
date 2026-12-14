// 全屏「正在播放」沉浸页：封面动态流光背景 + WebGL2 液态玻璃播控、光学滑块与分栏切换。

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
import { GlassButton, LiquidSegmentTabs, RangeSlider } from '../common/LiquidGlassUI';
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
    <div className="now-playing-overlay dark" role="dialog" aria-label="正在播放">
      <div className="fluid-bg">
        <div className="fluid-blob b0" style={{ background: palette.blobs[0] }} />
        <div className="fluid-blob b1" style={{ background: palette.blobs[1] }} />
        <div className="fluid-blob b2" style={{ background: palette.blobs[2] }} />
        <div className="fluid-blob b3" style={{ background: palette.blobs[3] }} />
        <div className="fluid-scrim" />
      </div>

      <div className="np-content">
        <div className="np-topbar">
          <GlassButton
            size="sm"
            material="clear"
            icon={<ChevronDown size={16} />}
            iconPosition="start"
            className="!text-white"
            onClick={() => setNowPlayingOpen(false)}
          >
            收起
          </GlassButton>

          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span
              style={{
                fontSize: 12,
                padding: '5px 12px',
                borderRadius: 999,
                background: 'rgba(255,255,255,0.14)',
                backdropFilter: 'blur(14px)',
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
              <GlassButton
                size="sm"
                material={sleepRemainMin ? 'tinted' : 'clear'}
                icon={<Clock size={14} />}
                iconPosition="start"
                className={sleepRemainMin ? 'bg-[#fc3c44] !text-white' : '!text-white'}
                onClick={() => setSleepMenuOpen((v) => !v)}
              >
                {sleepRemainMin ? `${sleepRemainMin}m` : '定时'}
              </GlassButton>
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

          <LiquidSegmentTabs<RightPanelTab>
            value={rightTab}
            onChange={setRightTab}
            onDarkOverlay
            ariaLabel="右侧内容切换"
            options={[
              { value: 'lyrics', label: '歌词', icon: <Music size={14} /> },
              { value: 'comments', label: '评论', icon: <MessageSquare size={14} /> },
              { value: 'queue', label: '队列', icon: <ListMusic size={14} /> },
            ]}
          />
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
              <GlassButton
                size="sm"
                material="clear"
                className={`!h-10 !w-10 !p-0 rounded-full ${liked ? '!text-[#ff4d6d]' : '!text-white'}`}
                onClick={() => toggleLikeSong(currentSong)}
              >
                <Heart size={18} fill={liked ? 'currentColor' : 'none'} />
              </GlassButton>
            </div>

            {/* 液态玻璃光学放大进度条 */}
            <div>
              <RangeSlider
                value={Math.min(positionMs, Math.max(durationMs, 1))}
                min={0}
                max={Math.max(durationMs, 1000)}
                step={500}
                size="sm"
                label=""
                showValue={false}
                color="#ffffff"
                theme="dark"
                lensScale={0.82}
                onChange={(val) => seekToMs(val)}
              />
              <div
                className="tabular-nums"
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  marginTop: 4,
                  fontSize: 12,
                  color: 'rgba(255,255,255,0.68)',
                }}
              >
                <span>{formatDuration(positionMs)}</span>
                <span>-{formatDuration(Math.max(0, durationMs - positionMs))}</span>
              </div>
            </div>

            {/* 液态玻璃弹性主播控按钮 */}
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
              <GlassButton
                size="md"
                material="clear"
                className="!h-12 !w-12 !p-0 rounded-full !text-white"
                onClick={() => void playPrevious()}
              >
                <SkipBack size={22} fill="currentColor" />
              </GlassButton>
              <GlassButton
                size="lg"
                material="clear"
                className="!h-16 !w-16 !p-0 rounded-full !text-white shadow-xl"
                onClick={togglePlayPause}
              >
                {isPlaying ? (
                  <Pause size={26} fill="currentColor" />
                ) : (
                  <Play size={26} fill="currentColor" style={{ marginLeft: 3 }} />
                )}
              </GlassButton>
              <GlassButton
                size="md"
                material="clear"
                className="!h-12 !w-12 !p-0 rounded-full !text-white"
                onClick={() => void playNext(true)}
              >
                <SkipForward size={22} fill="currentColor" />
              </GlassButton>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, width: 108 }}>
                <Volume2 size={15} style={{ opacity: 0.78, flexShrink: 0 }} />
                <div style={{ flex: 1 }}>
                  <RangeSlider
                    value={Math.round(preferences.volume * 100)}
                    min={0}
                    max={100}
                    step={1}
                    size="sm"
                    label=""
                    showValue={false}
                    color="#ffffff"
                    theme="dark"
                    lensScale={0.72}
                    onChange={(v) => updatePreferences({ volume: v / 100 })}
                  />
                </div>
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
