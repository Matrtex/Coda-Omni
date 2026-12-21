// 主浏览视图浮动待播队列抽屉：复用统一液态玻璃配方，支持查看、切歌、移除与播放模式切换。

import React, { useEffect } from 'react';
import { ListMusic, Repeat, Repeat1, Shuffle, Trash2, X } from 'lucide-react';
import { formatArtists, getOrderedTracks, getSongKey } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { LiquidGlassCapsule } from '../common/LiquidGlassUI';

const MODE_LABELS: Record<string, string> = {
  'repeat-all': '列表循环',
  shuffle: '随机播放',
  'repeat-one': '单曲循环',
  sequence: '顺序播放',
};

export const QueueDrawer: React.FC = () => {
  const {
    queueDrawerOpen,
    setQueueDrawerOpen,
    queue,
    isPlaying,
    isDarkTheme,
    playAtQueueIndex,
    removeQueueItem,
    cyclePlayMode,
  } = useApp();

  useEffect(() => {
    if (!queueDrawerOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setQueueDrawerOpen(false);
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [queueDrawerOpen, setQueueDrawerOpen]);

  if (!queueDrawerOpen) return null;

  const orderedQueue = getOrderedTracks(queue);

  return (
    <>
      <div
        className="queue-drawer-backdrop"
        aria-hidden="true"
        onClick={() => setQueueDrawerOpen(false)}
      />
      <LiquidGlassCapsule
        live={false}
        tint={isDarkTheme ? 0.56 : 0.4}
        blur={isDarkTheme ? 24 : 16}
        className="queue-drawer !fixed !p-0 rounded-[22px]"
        role="dialog"
        aria-label="待播队列"
      >
        <div className="queue-drawer-inner">
          <div className="queue-drawer-header">
            <div className="queue-drawer-heading">
              <ListMusic size={16} />
              <span>待播队列</span>
              <span className="queue-drawer-count tabular-nums">{orderedQueue.length}</span>
            </div>
            <div className="queue-drawer-actions">
              <button
                type="button"
                className="queue-drawer-mode-btn"
                title="切换播放模式"
                onClick={cyclePlayMode}
              >
                {queue.mode === 'shuffle' ? (
                  <Shuffle size={13} />
                ) : queue.mode === 'repeat-one' ? (
                  <Repeat1 size={13} />
                ) : (
                  <Repeat size={13} />
                )}
                <span>{MODE_LABELS[queue.mode] ?? '列表循环'}</span>
              </button>
              <button
                type="button"
                className="btn-icon"
                style={{ width: 28, height: 28 }}
                aria-label="关闭待播队列"
                onClick={() => setQueueDrawerOpen(false)}
              >
                <X size={15} />
              </button>
            </div>
          </div>

          <div className="queue-drawer-list">
            {orderedQueue.length === 0 ? (
              <div className="queue-drawer-empty">待播队列为空，请先选择曲目播放</div>
            ) : (
              orderedQueue.map((song, orderIdx) => {
                const active = orderIdx === queue.cursor;
                const cover =
                  buildProxiedImageUrl(song.coverUrl) ||
                  generateCoverDataUri(song.title, formatArtists(song.artists));
                return (
                  <div
                    key={`${getSongKey(song)}-${orderIdx}`}
                    className={`queue-drawer-row ${active ? 'active' : ''}`}
                    onClick={() => void playAtQueueIndex(orderIdx)}
                  >
                    <div className="queue-drawer-thumb-wrap">
                      <img className="queue-drawer-thumb" src={cover} alt={song.title} loading="lazy" />
                      {active && isPlaying && (
                        <span className="queue-drawer-eq" aria-hidden="true">
                          <span className="card-play-eq-bar b1" />
                          <span className="card-play-eq-bar b2" />
                          <span className="card-play-eq-bar b3" />
                        </span>
                      )}
                    </div>
                    <div className="queue-drawer-meta">
                      <div className="queue-drawer-title">{song.title}</div>
                      <div className="queue-drawer-artist">{formatArtists(song.artists)}</div>
                    </div>
                    <button
                      type="button"
                      className="btn-icon queue-drawer-remove"
                      aria-label={`从队列移除 ${song.title}`}
                      title="移出队列"
                      onClick={(e) => {
                        e.stopPropagation();
                        removeQueueItem(orderIdx);
                      }}
                    >
                      <Trash2 size={13.5} />
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </div>
      </LiquidGlassCapsule>
    </>
  );
};
