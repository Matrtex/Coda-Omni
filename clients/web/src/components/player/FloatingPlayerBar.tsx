// Apple Music / macOS Tahoe 居中悬浮液态玻璃播放胶囊：左侧播控簇 · 中央唱片信息与极细进度条 · 右侧音量与歌词队列。

import React from 'react';
import {
  Heart,
  ListMusic,
  Loader2,
  MessageSquareQuote,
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
import { formatArtists, formatDuration } from '@coda-omni/core';
import { useApp, usePlaybackProgress } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { LiquidGlassCapsule } from '../common/LiquidGlassUI';

export const FloatingPlayerBar: React.FC = () => {
  const {
    activeTab,
    detailRoute,
    isDarkTheme,
    currentSong,
    queue,
    isPlaying,
    isBuffering,
    togglePlayPause,
    playNext,
    playPrevious,
    seekToMs,
    cyclePlayMode,
    isSongLiked,
    toggleLikeSong,
    setNowPlayingOpen,
    preferences,
    updatePreferences,
  } = useApp();
  const { positionMs, durationMs } = usePlaybackProgress();

  const cover = currentSong
    ? buildProxiedImageUrl(currentSong.coverUrl) ||
      generateCoverDataUri(currentSong.title, formatArtists(currentSong.artists))
    : '/icon.svg';

  const liked = currentSong ? isSongLiked(currentSong) : false;
  const maxDur = Math.max(durationMs, 1000);
  const safePos = Math.min(positionMs, maxDur);
  const remaining = Math.max(0, durationMs - positionMs);
  const volPct = Math.round(preferences.volume * 100);

  return (
    <LiquidGlassCapsule
      key={`player-bar-${activeTab}-${detailRoute?.kind ?? 'root'}-${isDarkTheme ? 'd' : 'l'}`}
      live
      tint={isDarkTheme ? 0.22 : 0.62}
      blur={isDarkTheme ? 10 : 12}
      className="floating-player-bar !fixed !p-0 rounded-full"
      role="region"
      aria-label="迷你播放器"
    >
      <div className="floating-player-inner">
        {/* 左侧：Apple Music 标准播控簇（随机 · 上一首 · 播放/暂停 · 下一首 · 循环） */}
        <div className="am-bar-transport">
          <button
            className={`btn-icon player-bar-extra ${queue.mode === 'shuffle' ? 'active' : ''}`}
            style={{ width: 30, height: 30 }}
            title="随机播放"
            onClick={cyclePlayMode}
            disabled={!currentSong}
          >
            <Shuffle size={14} />
          </button>

          <button
            className="btn-icon"
            style={{ width: 32, height: 32 }}
            title="上一首"
            onClick={() => void playPrevious()}
            disabled={!currentSong}
          >
            <SkipBack size={17} fill="currentColor" />
          </button>

          <button
            className="player-bar-play-plain"
            title={isPlaying ? '暂停' : '播放'}
            onClick={togglePlayPause}
            disabled={!currentSong}
          >
            {isBuffering ? (
              <Loader2 size={18} style={{ animation: 'spin 1s linear infinite' }} />
            ) : isPlaying ? (
              <Pause size={19} fill="currentColor" />
            ) : (
              <Play size={19} fill="currentColor" style={{ marginLeft: 2 }} />
            )}
          </button>

          <button
            className="btn-icon"
            style={{ width: 32, height: 32 }}
            title="下一首"
            onClick={() => void playNext(true)}
            disabled={!currentSong}
          >
            <SkipForward size={17} fill="currentColor" />
          </button>

          <button
            className={`btn-icon player-bar-extra ${queue.mode === 'repeat-one' || queue.mode === 'repeat-all' ? 'active' : ''}`}
            style={{ width: 30, height: 30 }}
            title="循环模式"
            onClick={cyclePlayMode}
            disabled={!currentSong}
          >
            {queue.mode === 'repeat-one' ? <Repeat1 size={14} /> : <Repeat size={14} />}
          </button>
        </div>

        {/* 中央：Apple Music 经典曲目视窗（小封面 + 居中曲名艺人 + 底部极细进度轨） */}
        <div className="am-bar-center-lcd">
          <img
            className="player-bar-cover"
            src={cover}
            alt={currentSong?.title || 'Coda-Omni'}
            onClick={() => {
              if (currentSong) setNowPlayingOpen(true);
            }}
            title={currentSong ? '展开正在播放页' : undefined}
          />

          <div className="am-bar-meta-track">
            <div
              className="am-bar-meta-row"
              onClick={() => {
                if (currentSong) setNowPlayingOpen(true);
              }}
              title={currentSong ? '展开正在播放页' : undefined}
            >
              <div className="am-bar-title-group">
                <span className="am-bar-title">{currentSong ? currentSong.title : '未在播放'}</span>
                <span className="am-bar-artist">
                  {currentSong ? formatArtists(currentSong.artists) : 'Coda-Omni'}
                </span>
              </div>
              {currentSong && (
                <button
                  className={`btn-icon ${liked ? 'active' : ''}`}
                  style={{ width: 26, height: 26 }}
                  title={liked ? '取消喜欢' : '喜欢'}
                  onClick={(e) => {
                    e.stopPropagation();
                    toggleLikeSong(currentSong);
                  }}
                >
                  <Heart size={14} fill={liked ? 'currentColor' : 'none'} />
                </button>
              )}
            </div>

            <div className="am-bar-scrubber-row tabular-nums">
              <span>{formatDuration(positionMs)}</span>
              <input
                type="range"
                className="coda-range bar-tone am-mini-range"
                aria-label="播放进度"
                min={0}
                max={maxDur}
                step={500}
                value={safePos}
                disabled={!currentSong}
                style={{
                  ['--attr-min' as string]: 0,
                  ['--attr-max' as string]: maxDur,
                  ['--control-value' as string]: safePos,
                }}
                onChange={(e) => seekToMs(Number(e.target.value))}
              />
              <span>-{formatDuration(remaining)}</span>
            </div>
          </div>
        </div>

        {/* 右侧：Apple Music 音量滑块 + 歌词 + 队列 */}
        <div className="am-bar-tools">
          <div className="am-bar-volume player-bar-extra">
            <button
              className="btn-icon"
              style={{ width: 28, height: 28 }}
              title={preferences.volume === 0 ? '取消静音' : '静音'}
              onClick={() => updatePreferences({ volume: preferences.volume > 0 ? 0 : 0.85 })}
            >
              {preferences.volume === 0 ? <VolumeX size={15} /> : <Volume2 size={15} />}
            </button>
            <input
              type="range"
              className="coda-range bar-tone am-vol-range"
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
          </div>

          <button
            className="btn-icon player-bar-extra"
            style={{ width: 32, height: 32 }}
            title="歌词"
            disabled={!currentSong}
            onClick={() => setNowPlayingOpen(true)}
          >
            <MessageSquareQuote size={16} />
          </button>

          <button
            className="btn-icon player-bar-extra"
            style={{ width: 32, height: 32 }}
            title="播放队列"
            disabled={!currentSong}
            onClick={() => setNowPlayingOpen(true)}
          >
            <ListMusic size={16} />
          </button>
        </div>
      </div>
    </LiquidGlassCapsule>
  );
};
