// 正在播放页的歌曲评论视图（热门/最新排序、头像、日期、点赞与本机笔记输入）与待播队列面板。

import React, { useEffect, useState } from 'react';
import { ArrowUp, ThumbsUp, Trash2 } from 'lucide-react';
import { formatArtists, getOrderedTracks, getSongKey } from '@coda-omni/core';
import type { CommentItem } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { bridgeApi, buildProxiedImageUrl } from '../../services/bridgeApi';
import { formatCommentCountCompact } from '../../utils/formatters';

interface EnrichedComment extends CommentItem {
  timeStr?: string;
}

interface CommentsPanelProps {
  visible: boolean;
  totalCount?: number;
  onTotalChange?: (total: number) => void;
}

function formatCommentDate(item: EnrichedComment): string {
  if (item.timeStr) return item.timeStr;
  if (!item.time) return '';
  const d = new Date(item.time);
  if (Number.isNaN(d.getTime())) return '';
  return `${d.getFullYear()}年${d.getMonth() + 1}月${d.getDate()}日`;
}

export const CommentsPanel: React.FC<CommentsPanelProps> = ({
  visible,
  totalCount = 0,
  onTotalChange,
}) => {
  const { currentSong } = useApp();
  const [sort, setSort] = useState<'hot' | 'latest'>('hot');
  const [items, setItems] = useState<EnrichedComment[]>([]);
  const [localTotal, setLocalTotal] = useState<number>(totalCount);
  const [loading, setLoading] = useState(false);
  const [draft, setDraft] = useState('');

  useEffect(() => {
    setLocalTotal(totalCount);
  }, [totalCount]);

  useEffect(() => {
    if (!visible || !currentSong) return;
    let cancelled = false;
    setLoading(true);
    bridgeApi
      .getComments(currentSong, sort, 0, 25)
      .then((res) => {
        if (!cancelled) {
          const list = (res.items ?? []) as EnrichedComment[];
          setItems(list);
          const resolvedTotal = typeof res.total === 'number' && res.total > 0 ? res.total : list.length;
          setLocalTotal(resolvedTotal);
          onTotalChange?.(resolvedTotal);
        }
      })
      .catch(() => {
        if (!cancelled) setItems([]);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [visible, currentSong, sort, onTotalChange]);

  const compactTotal = formatCommentCountCompact(localTotal);

  const submitNote = () => {
    const text = draft.trim();
    if (!text) return;
    const now = new Date();
    const note: EnrichedComment = {
      id: `local-${Date.now()}`,
      content: text,
      likedCount: 1,
      time: now.getTime(),
      timeStr: `${now.getFullYear()}年${now.getMonth() + 1}月${now.getDate()}日 · 仅本机可见`,
      user: { nickname: '我的听歌笔记' },
    };
    setItems((prev) => [note, ...prev]);
    setDraft('');
  };

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          marginBottom: 14,
          gap: 12,
        }}
      >
        <div style={{ display: 'inline-flex', alignItems: 'baseline' }}>
          <h3 style={{ margin: 0, fontSize: 20, fontWeight: 700, letterSpacing: '-0.02em' }}>歌曲评论</h3>
          {compactTotal && (
            <span className="np-comments-header-count tabular-nums">{compactTotal}</span>
          )}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span style={{ fontSize: 12, color: 'rgba(255,255,255,0.55)' }}>评论排序</span>
          <div className="np-comments-sort-group" role="group" aria-label="评论排序">
            {(['hot', 'latest'] as const).map((mode) => (
              <button
                key={mode}
                type="button"
                className={`np-comments-sort-btn ${sort === mode ? 'active' : ''}`}
                aria-pressed={sort === mode}
                onClick={() => setSort(mode)}
              >
                {mode === 'hot' ? '热门' : '最新'}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div style={{ flex: 1, overflowY: 'auto', paddingRight: 6, scrollbarWidth: 'none' }}>
        {loading ? (
          <div style={{ padding: 36, textAlign: 'center', opacity: 0.7, fontSize: 13.5 }}>正在加载歌曲评论...</div>
        ) : items.length === 0 ? (
          <div style={{ padding: 48, textAlign: 'center', opacity: 0.65, fontSize: 13.5 }}>
            当前曲目暂无公开听友评论，写下你的第一条听歌笔记吧
          </div>
        ) : (
          items.map((c) => {
            const avatar = buildProxiedImageUrl(c.user?.avatarUrl);
            const initial = (c.user?.nickname || '乐').trim().slice(0, 1).toUpperCase();
            const dateText = formatCommentDate(c);
            return (
              <div
                key={c.id}
                style={{
                  display: 'flex',
                  gap: 12,
                  padding: '13px 2px',
                  borderBottom: '1px solid rgba(255,255,255,0.09)',
                }}
              >
                <div
                  style={{
                    width: 34,
                    height: 34,
                    borderRadius: '50%',
                    overflow: 'hidden',
                    background: 'rgba(255,255,255,0.16)',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    flexShrink: 0,
                    fontSize: 13,
                    fontWeight: 600,
                  }}
                >
                  {avatar ? (
                    <img src={avatar} alt={c.user?.nickname || '听友'} style={{ width: '100%', height: '100%', objectFit: 'cover' }} />
                  ) : (
                    initial
                  )}
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start', gap: 10 }}>
                    <div>
                      <div style={{ fontSize: 13, fontWeight: 600, color: 'rgba(255,255,255,0.92)' }}>
                        {c.user?.nickname || '听友'}
                      </div>
                      {dateText && (
                        <div style={{ fontSize: 11, color: 'rgba(255,255,255,0.46)', marginTop: 1 }}>{dateText}</div>
                      )}
                    </div>
                    {!!c.likedCount && (
                      <span
                        className="tabular-nums"
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 5,
                          fontSize: 11.5,
                          color: 'rgba(255,255,255,0.58)',
                        }}
                      >
                        {c.likedCount.toLocaleString()}
                        <ThumbsUp size={12.5} />
                      </span>
                    )}
                  </div>
                  <div style={{ fontSize: 13.5, lineHeight: 1.6, color: 'rgba(255,255,255,0.9)', marginTop: 7 }}>
                    {c.content}
                  </div>
                  <div style={{ fontSize: 11.5, color: 'rgba(255,255,255,0.4)', marginTop: 6 }}>回复</div>
                </div>
              </div>
            );
          })
        )}
      </div>

      <div style={{ display: 'flex', alignItems: 'center', gap: 10, paddingTop: 10 }}>
        <input
          type="text"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') submitNote();
          }}
          placeholder="写下你的感受..."
          style={{
            flex: 1,
            height: 40,
            borderRadius: 20,
            padding: '0 16px',
            background: 'rgba(255,255,255,0.1)',
            border: '1px solid rgba(255,255,255,0.14)',
            color: '#fff',
            fontSize: 13,
            outline: 'none',
          }}
        />
        <button
          onClick={submitNote}
          title="记录听歌笔记"
          style={{
            width: 38,
            height: 38,
            borderRadius: '50%',
            background: 'rgba(255,255,255,0.16)',
            color: '#fff',
            display: 'inline-flex',
            alignItems: 'center',
            justifyContent: 'center',
            flexShrink: 0,
          }}
        >
          <ArrowUp size={16} />
        </button>
      </div>
    </div>
  );
};

export const QueuePanel: React.FC = () => {
  const { queue, playAtQueueIndex, removeQueueItem } = useApp();
  const orderedQueue = getOrderedTracks(queue);

  return (
    <div style={{ flex: 1, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 6, paddingRight: 6 }}>
      <div style={{ fontSize: 18, fontWeight: 700, marginBottom: 8 }}>待播清单 · 共 {orderedQueue.length} 首</div>
      {orderedQueue.map((song, orderIdx) => {
        const active = orderIdx === queue.cursor;
        return (
          <div
            key={`${getSongKey(song)}-${orderIdx}`}
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 12,
              padding: '8px 12px',
              borderRadius: 12,
              background: active ? 'rgba(255,255,255,0.18)' : 'rgba(255,255,255,0.06)',
              cursor: 'pointer',
            }}
            onClick={() => void playAtQueueIndex(orderIdx)}
          >
            <span className="tabular-nums" style={{ width: 22, fontSize: 12, opacity: 0.65 }}>
              {orderIdx + 1}
            </span>
            <div style={{ flex: 1, minWidth: 0 }}>
              <div
                style={{
                  fontSize: 13.5,
                  fontWeight: active ? 700 : 500,
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                }}
              >
                {song.title}
              </div>
              <div style={{ fontSize: 12, opacity: 0.68, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {formatArtists(song.artists)}
              </div>
            </div>
            <button
              className="btn-icon"
              style={{ color: 'rgba(255,255,255,0.72)', width: 30, height: 30 }}
              onClick={(e) => {
                e.stopPropagation();
                removeQueueItem(orderIdx);
              }}
            >
              <Trash2 size={14} />
            </button>
          </div>
        );
      })}
    </div>
  );
};
