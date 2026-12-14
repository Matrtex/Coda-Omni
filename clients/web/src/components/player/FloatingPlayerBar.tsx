// 底部 68px 真·WebGL2 物理光学折射液态玻璃悬浮迷你播放条。

import React from 'react';
import {
  Heart,
  Loader2,
  Maximize2,
  Pause,
  Play,
  Repeat,
  Repeat1,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { formatArtists, formatQualityLabel } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { GlassButton, GlassCard, RangeSlider } from '../common/LiquidGlassUI';

export const FloatingPlayerBar: React.FC = () => {
  const {
    currentSong,
    currentAudio,
    isPlaying,
    isBuffering,
    positionMs,
    durationMs,
    queue,
    togglePlayPause,
    playNext,
    playPrevious,
    cyclePlayMode,
    isSongLiked,
    toggleLikeSong,
    setNowPlayingOpen,
    preferences,
    isDarkTheme,
    updatePreferences,
  } = useApp();

  const progressPct = durationMs > 0 ? Math.min(100, (positionMs / durationMs) * 100) : 0;
  const cover = currentSong
    ? buildProxiedImageUrl(currentSong.coverUrl) ||
      generateCoverDataUri(currentSong.title, formatArtists(currentSong.artists))
    : '/icon.svg';

  const qualityBadge = currentAudio?.quality
    ? formatQualityLabel(currentAudio.quality, {
        bitrate: currentAudio.bitrate,
        sizeBytes: currentAudio.size,
        durationMs: currentAudio.durationMs ?? durationMs,
      })
    : null;

  const liked = currentSong ? isSongLiked(currentSong) : false;

  const renderModeIcon = () => {
    if (queue.mode === 'shuffle') return <Shuffle size={15} />;
    if (queue.mode === 'repeat-one') return <Repeat1 size={15} />;
    return <Repeat size={15} />;
  };

  return (
    <GlassCard
      live
      blur={4}
      className="floating-player-bar !fixed rounded-[22px] !p-0"
      role="region"
      aria-label="迷你播放器"
    >
      <div className="floating-player-progress">
        <div className="floating-player-progress-fill" style={{ width: `${progressPct}%` }} />
      </div>

      <div className="floating-player-inner">
        {/* 左侧封面与曲目信息 */}
      <div
        className="player-bar-left"
        onClick={() => {
          if (currentSong) setNowPlayingOpen(true);
        }}
        title={currentSong ? '展开正在播放页' : undefined}
      >
        <img className="player-bar-cover" src={cover} alt={currentSong?.title || 'Coda-Omni'} />
        <div style={{ minWidth: 0, flex: 1 }}>
          <div
            style={{
              fontSize: 13.5,
              fontWeight: 600,
              whiteSpace: 'nowrap',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
            }}
          >
            {currentSong ? currentSong.title : '未在播放'}
          </div>
          <div
            style={{
              fontSize: 12,
              color: 'var(--text-secondary)',
              display: 'flex',
              alignItems: 'center',
              gap: 6,
              minWidth: 0,
            }}
          >
            <span
              style={{
                minWidth: 0,
                flex: 1,
                whiteSpace: 'nowrap',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
              }}
            >
              {currentSong ? formatArtists(currentSong.artists) : '拖入本地音频或安装插件'}
            </span>
            {qualityBadge && (
              <span className="track-tag" style={{ fontSize: 10 }}>
                {qualityBadge.split(' · ')[0]}
              </span>
            )}
          </div>
        </div>
      </div>

      {/* 中间核心控制区（液态玻璃按压弹性按钮） */}
      <div className="player-bar-controls">
        <button
          className={`btn-icon mode-toggle-btn ${queue.mode !== 'sequence' ? 'active' : ''}`}
          title="切换播放模式"
          onClick={cyclePlayMode}
        >
          {renderModeIcon()}
        </button>

        <button className="btn-icon" title="上一首" onClick={() => void playPrevious()} disabled={!currentSong}>
          <SkipBack size={18} fill="currentColor" />
        </button>

        <GlassButton
          size="md"
          material="tinted"
          className="!h-10 !w-10 !p-0 rounded-full bg-[#fc3c44] text-white shadow-md"
          title={isPlaying ? '暂停' : '播放'}
          onClick={togglePlayPause}
          disabled={!currentSong}
        >
          {isBuffering ? (
            <Loader2 size={17} style={{ animation: 'spin 1s linear infinite' }} />
          ) : isPlaying ? (
            <Pause size={17} fill="currentColor" />
          ) : (
            <Play size={17} fill="currentColor" style={{ marginLeft: 2 }} />
          )}
        </GlassButton>

        <button className="btn-icon" title="下一首" onClick={() => void playNext(true)} disabled={!currentSong}>
          <SkipForward size={18} fill="currentColor" />
        </button>

        {currentSong && (
          <button
            className={`btn-icon ${liked ? 'active' : ''}`}
            title={liked ? '取消喜欢' : '我喜欢'}
            onClick={() => toggleLikeSong(currentSong)}
          >
            <Heart size={16} fill={liked ? 'currentColor' : 'none'} />
          </button>
        )}
      </div>

      {/* 右侧液态玻璃音量滑块与全屏展开 */}
      <div className="player-bar-right">
        <button
          className="btn-icon"
          title={preferences.volume === 0 ? '取消静音' : '静音'}
          onClick={() => updatePreferences({ volume: preferences.volume > 0 ? 0 : 0.85 })}
        >
          {preferences.volume === 0 ? <VolumeX size={16} /> : <Volume2 size={16} />}
        </button>
        <div style={{ width: 96, display: 'flex', alignItems: 'center' }}>
          <RangeSlider
            value={Math.round(preferences.volume * 100)}
            min={0}
            max={100}
            step={1}
            size="sm"
            label=""
            showValue={false}
            color="#fc3c44"
            theme={isDarkTheme ? 'dark' : 'light'}
            lensScale={0.75}
            onChange={(val) => updatePreferences({ volume: val / 100 })}
          />
        </div>
        <button
          className="btn-icon"
          title="展开正在播放与歌词"
          disabled={!currentSong}
          onClick={() => setNowPlayingOpen(true)}
        >
          <Maximize2 size={15} />
        </button>
      </div>
      </div>
    </GlassCard>
  );
};
