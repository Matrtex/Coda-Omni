// 正在播放页的多平台评论分栏与待播队列面板。

import React, { useEffect, useMemo, useState } from 'react';
import { Trash2 } from 'lucide-react';
import { formatArtists, getOrderedTracks, getSongKey } from '@coda-omni/core';
import type { CommentItem } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { bridgeApi } from '../../services/bridgeApi';

export const CommentsPanel: React.FC<{ visible: boolean }> = ({ visible }) => {
  const { currentSong, activeSources } = useApp();
  const [commentSourceId, setCommentSourceId] = useState('');
  const [comments, setComments] = useState<CommentItem[]>([]);
  const [hotComments, setHotComments] = useState<CommentItem[]>([]);
  const [loading, setLoading] = useState(false);

  const commentSources = useMemo(
    () => activeSources.filter((s) => s.capabilities.includes('coda.comments@1')),
    [activeSources]
  );

  useEffect(() => {
    if (!currentSong) return;
    const preferred = commentSources.find((s) => s.id === currentSong.sourceId);
    setCommentSourceId(preferred?.id || commentSources[0]?.id || '');
  }, [currentSong, commentSources]);

  useEffect(() => {
    if (!visible || !currentSong || !commentSourceId) return;
    let cancelled = false;
    setLoading(true);
    bridgeApi
      .getComments(commentSourceId, currentSong, 'hot', 0, 30)
      .then((res) => {
        if (!cancelled) {
          setHotComments(res.hotComments ?? []);
          setComments(res.comments ?? []);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setHotComments([]);
          setComments([]);
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [visible, currentSong, commentSourceId]);

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      {commentSources.length > 0 && (
        <div style={{ marginBottom: 12 }}>
          <div className="pill-tabs" style={{ background: 'rgba(255,255,255,0.1)', borderColor: 'rgba(255,255,255,0.12)' }}>
            {commentSources.map((s) => (
              <button
                key={s.id}
                className={`pill-tab ${commentSourceId === s.id ? 'active' : ''}`}
                style={{ color: '#fff' }}
                onClick={() => setCommentSourceId(s.id)}
              >
                {s.shortName}
              </button>
            ))}
          </div>
        </div>
      )}

      <div style={{ flex: 1, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 12, paddingRight: 6 }}>
        {loading ? (
          <div style={{ padding: 32, textAlign: 'center', opacity: 0.7 }}>正在加载评论...</div>
        ) : hotComments.length === 0 && comments.length === 0 ? (
          <div style={{ padding: 48, textAlign: 'center', opacity: 0.65 }}>
            暂无评论（需安装支持 <code>coda.comments@1</code> 能力的插件）
          </div>
        ) : (
          [...hotComments, ...comments].map((c) => (
            <div
              key={c.id}
              style={{
                padding: 14,
                borderRadius: 14,
                background: 'rgba(255,255,255,0.08)',
                border: '1px solid rgba(255,255,255,0.1)',
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 12, opacity: 0.72, marginBottom: 6 }}>
                <strong>{c.user.nickname}</strong>
                <span>{c.likedCount ? `♥ ${c.likedCount}` : ''}</span>
              </div>
              <div style={{ fontSize: 13.5, lineHeight: 1.55 }}>{c.content}</div>
            </div>
          ))
        )}
      </div>
    </div>
  );
};

export const QueuePanel: React.FC = () => {
  const { queue, playAtQueueIndex, removeQueueItem } = useApp();
  const orderedQueue = getOrderedTracks(queue);

  return (
    <div style={{ flex: 1, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 6, paddingRight: 6 }}>
      <div style={{ fontSize: 13, opacity: 0.7, marginBottom: 6 }}>待播队列 · 共 {orderedQueue.length} 首</div>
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
