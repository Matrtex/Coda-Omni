// 全屏影院级「正在播放」沉浸页：下拉抓手关闭、弹性 6 档音质下拉、真实评论总数角标与景深同步歌词。

import React, { useEffect, useRef, useState } from 'react';
import {
  ChevronDown,
  Clock,
  Heart,
  Laptop,
  ListMusic,
  ListOrdered,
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
import { formatArtists, formatDuration, formatQualityLabel, getSongKey } from '@coda-omni/core';
import { useApp, usePlaybackProgress } from '../../state/AppContext';
import { bridgeApi, buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import {
  formatCommentCountCompact,
  normalizePickerQuality,
  QUALITY_PICKER_OPTIONS,
} from '../../utils/formatters';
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
    switchQuality,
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
  const [qualityMenuOpen, setQualityMenuOpen] = useState(false);
  const [commentTotal, setCommentTotal] = useState<number>(0);

  // 下拉抓手手势状态（> 96px 松手关闭，零悬停方框）
  const [dragY, setDragY] = useState(0);
  const [dragging, setDragging] = useState(false);
  const dragStartRef = useRef<{ y: number; pointerId: number } | null>(null);
  const qualityWrapRef = useRef<HTMLDivElement>(null);

  const songKey = currentSong ? getSongKey(currentSong) : '';

  // 每次打开播放大屏自动重置评论/队列面板为默认歌词态，避免上次状态残留
  useEffect(() => {
    if (nowPlayingOpen) {
      setRightTab('lyrics');
      setMobileShowRight(false);
    }
  }, [nowPlayingOpen]);

  // 切换曲目或打开沉浸页时预取真实评论总数角标
  useEffect(() => {
    if (!nowPlayingOpen || !currentSong) return;
    setQualityMenuOpen(false);
    setSleepMenuOpen(false);
    setDragY(0);
    setDragging(false);

    if (currentSong.sourceId === 'local') {
      setCommentTotal(0);
      return;
    }
    let cancelled = false;
    bridgeApi
      .getComments(currentSong, 'hot', 0, 1)
      .then((res) => {
        if (!cancelled) {
          const total = typeof res.total === 'number' && res.total > 0 ? res.total : (res.items?.length ?? 0);
          setCommentTotal(total);
        }
      })
      .catch(() => {
        if (!cancelled) setCommentTotal(0);
      });
    return () => {
      cancelled = true;
    };
  }, [nowPlayingOpen, songKey]);

  // 点击外部或按 Escape 收起音质下拉菜单
  useEffect(() => {
    if (!qualityMenuOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      if (qualityWrapRef.current && !qualityWrapRef.current.contains(e.target as Node)) {
        setQualityMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        setQualityMenuOpen(false);
      }
    };
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [qualityMenuOpen]);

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
    : '高品质';
  const activeQualityKey = normalizePickerQuality(currentAudio?.quality ?? preferences.preferredQuality);
  const commentBadgeText = formatCommentCountCompact(commentTotal);

  const maxDur = Math.max(durationMs, 1000);
  const safePos = Math.min(positionMs, maxDur);
  const remainMs = Math.max(0, durationMs - positionMs);
  const volPct = Math.round(preferences.volume * 100);
  const sleepRemainMin = sleepTimerEndsAt
    ? Math.max(1, Math.ceil((sleepTimerEndsAt - Date.now()) / 60_000))
    : null;

  const switchPanel = (tab: RightPanelTab) => {
    if (tab !== 'lyrics' && rightTab === tab) {
      // 再次点击已激活的评论或队列按钮时收起并回到默认歌词/封面视图
      setRightTab('lyrics');
      setMobileShowRight(false);
      return;
    }
    if (rightTab === tab && mobileShowRight) {
      setMobileShowRight(false);
    } else {
      setRightTab(tab);
      setMobileShowRight(true);
    }
  };

  const handleGrabberPointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    dragStartRef.current = { y: e.clientY, pointerId: e.pointerId };
    setDragging(true);
  };

  const handleGrabberPointerMove = (e: React.PointerEvent<HTMLButtonElement>) => {
    const start = dragStartRef.current;
    if (!start || start.pointerId !== e.pointerId) return;
    const delta = Math.max(0, e.clientY - start.y);
    setDragY(delta);
  };

  const finishGrabberDrag = (e: React.PointerEvent<HTMLButtonElement>) => {
    const start = dragStartRef.current;
    if (!start || start.pointerId !== e.pointerId) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const delta = Math.max(0, e.clientY - start.y);
    dragStartRef.current = null;
    setDragging(false);
    if (delta > 96 || delta < 6) {
      setDragY(0);
      setNowPlayingOpen(false);
    } else {
      setDragY(0);
    }
  };

  const dragScale = 1 - Math.min(dragY / 1600, 0.08);
  const dragRadius = Math.min(dragY * 0.22, 26);

  return (
    <div
      className={`now-playing-overlay dark ${dragging ? 'is-dragging' : ''}`}
      role="dialog"
      aria-label="正在播放"
      style={
        dragY > 0
          ? {
              transform: `translateY(${dragY}px) scale(${dragScale.toFixed(4)})`,
              borderRadius: dragRadius,
            }
          : undefined
      }
    >
      <div className="fluid-bg">
        <img className="fluid-cover-mist" src={cover} alt="" aria-hidden="true" />
        <div className="fluid-blob b0" style={{ background: palette.blobs[0] }} />
        <div className="fluid-blob b1" style={{ background: palette.blobs[1] }} />
        <div className="fluid-blob b2" style={{ background: palette.blobs[2] }} />
        <div className="fluid-blob b3" style={{ background: palette.blobs[3] }} />
        <div className="fluid-scrim" />
        <div className="fluid-grain" aria-hidden="true" />
      </div>

      <div className="np-content">
        <div className="np-grabber-wrap">
          <button
            type="button"
            className="np-grabber"
            aria-label="下拉或点击收起正在播放"
            title="下拉或点击收起"
            onPointerDown={handleGrabberPointerDown}
            onPointerMove={handleGrabberPointerMove}
            onPointerUp={finishGrabberDrag}
            onPointerCancel={finishGrabberDrag}
          >
            <span className="np-grabber-bar" aria-hidden="true" />
          </button>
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

            {/* 极简无粗点细轨进度条 + 居中弹性 6 档音质下拉选择器 */}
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

                <div ref={qualityWrapRef} className="np-quality-wrap">
                  <button
                    type="button"
                    className={`np-quality-badge ${qualityMenuOpen ? 'open' : ''}`}
                    aria-expanded={qualityMenuOpen}
                    title="切换播放音质"
                    onClick={() => setQualityMenuOpen((v) => !v)}
                  >
                    <span>{qualityText}</span>
                    <ChevronDown size={12} className="np-quality-chevron" aria-hidden="true" />
                  </button>

                  {qualityMenuOpen && (
                    <div className="np-quality-popover" role="group" aria-label="选择音质档位">
                      <div className="np-quality-header">切换音质</div>
                      {QUALITY_PICKER_OPTIONS.map((opt) => {
                        const isSelected = activeQualityKey === opt.quality;
                        return (
                          <button
                            key={opt.quality}
                            type="button"
                            className={`np-quality-option ${isSelected ? 'active' : ''}`}
                            aria-pressed={isSelected}
                            onClick={() => {
                              setQualityMenuOpen(false);
                              void switchQuality(opt.quality);
                            }}
                          >
                            <span className="np-quality-option-left">
                              <span
                                className="np-quality-dot"
                                style={{ opacity: isSelected ? 1 : 0 }}
                                aria-hidden="true"
                              />
                              <span>{opt.title}</span>
                            </span>
                            <span className="np-quality-tag">{opt.tag}</span>
                          </button>
                        );
                      })}
                    </div>
                  )}
                </div>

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
                title={
                  queue.mode === 'repeat-one'
                    ? '单曲循环'
                    : queue.mode === 'repeat-all'
                      ? '列表循环'
                      : queue.mode === 'shuffle'
                        ? '随机播放'
                        : '顺序播放'
                }
              >
                {queue.mode === 'repeat-one' ? (
                  <Repeat1 size={18} />
                ) : queue.mode === 'sequence' ? (
                  <ListOrdered size={18} />
                ) : (
                  <Repeat size={18} />
                )}
              </button>
            </div>

            {/* 极简无粗点双侧喇叭细轨音量条（支持悬停滚轮微调） */}
            <div
              style={{ display: 'flex', alignItems: 'center', gap: 10 }}
              title="滚动滚轮微调音量"
              onWheel={(e) => {
                e.preventDefault();
                const delta = e.deltaY < 0 ? 0.05 : -0.05;
                const next = Math.max(0, Math.min(1, Math.round((preferences.volume + delta) * 100) / 100));
                updatePreferences({ volume: next });
              }}
            >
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

            {/* 极简底部设备与评论（含真实总数角标）/ 队列 / 歌词切换 */}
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

              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <span className="np-comments-btn-wrap">
                  <button
                    className={`np-panel-icon ${rightTab === 'comments' ? 'active' : ''}`}
                    title={commentTotal > 0 ? `听友评论 (${commentTotal.toLocaleString()})` : '听友评论'}
                    aria-label="听友评论"
                    onClick={() => switchPanel('comments')}
                  >
                    <MessageSquare size={17} />
                  </button>
                  {commentBadgeText && <span className="np-comment-badge tabular-nums">{commentBadgeText}</span>}
                </span>
                <button
                  className={`np-panel-icon ${rightTab === 'queue' ? 'active' : ''}`}
                  title="播放队列"
                  aria-label="播放队列"
                  onClick={() => switchPanel('queue')}
                >
                  <ListMusic size={17} />
                </button>
                <button
                  className={`np-panel-icon ${rightTab === 'lyrics' ? 'active' : ''}`}
                  title="沉浸歌词"
                  aria-label="沉浸歌词"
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
            {rightTab === 'comments' && (
              <CommentsPanel
                visible={nowPlayingOpen}
                totalCount={commentTotal}
                onTotalChange={setCommentTotal}
              />
            )}
            {rightTab === 'queue' && <QueuePanel />}
          </div>
        </div>
      </div>
    </div>
  );
};
