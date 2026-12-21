// 主页横向货架（带页面纵滚保护）与 Apple Music 风格 3 列缩进细线歌曲矩阵组件。

import React, { useEffect, useRef } from 'react';
import { formatArtists, formatDuration, getSongKey } from '@coda-omni/core';
import type { Song } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';

/** 横向货架容器：仅在页面未处于垂直滚动且货架充分可见时将纵滚转为横滑，避免误劫持页面滚动。 */
export const HorizontalShelf: React.FC<{
  className: string;
  lastVerticalScrollRef: React.MutableRefObject<number>;
  children: React.ReactNode;
}> = ({ className, lastVerticalScrollRef, children }) => {
  const shelfRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = shelfRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      const maxScroll = el.scrollWidth - el.clientWidth;
      if (maxScroll <= 1 || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      // 刚进行过主视口垂直滚动时，保护页面纵滚不被货架劫持
      if (Date.now() - lastVerticalScrollRef.current < 260) return;

      const viewport = el.closest('.main-viewport');
      const vRect = viewport
        ? viewport.getBoundingClientRect()
        : { top: 0, bottom: window.innerHeight };
      const rect = el.getBoundingClientRect();
      const visibleTop = Math.max(rect.top, vRect.top);
      const visibleBottom = Math.min(rect.bottom, vRect.bottom);
      const visibleRatio = rect.height > 0 ? Math.max(0, visibleBottom - visibleTop) / rect.height : 0;
      if (visibleRatio < 0.78) return;

      const canRight = e.deltaY > 0 && el.scrollLeft < maxScroll - 1;
      const canLeft = e.deltaY < 0 && el.scrollLeft > 1;
      if (canRight || canLeft) {
        e.preventDefault();
        el.scrollBy({ left: e.deltaY * 1.35, behavior: 'smooth' });
      }
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, [lastVerticalScrollRef]);

  return (
    <div ref={shelfRef} className={className}>
      {children}
    </div>
  );
};

export const AppleSongMatrix: React.FC<{ songs: Song[] }> = ({ songs }) => {
  const { currentSong, isPlaying, playTracks } = useApp();
  const activeKey = currentSong ? getSongKey(currentSong) : '';

  return (
    <div className="am-song-grid">
      {songs.map((song, idx) => {
        const key = getSongKey(song);
        const isCurrent = key === activeKey;
        const cover =
          buildProxiedImageUrl(song.coverUrl) ||
          generateCoverDataUri(song.title, formatArtists(song.artists));
        const albumText = typeof song.album === 'string' ? song.album : (song.album?.name ?? '');

        return (
          <div
            key={`${key}-${idx}`}
            className={`am-song-cell ${isCurrent ? 'playing' : ''}`}
            onClick={() => void playTracks(songs, idx)}
          >
            <div className="am-song-cover-wrap">
              <img className="am-song-cover" src={cover} alt={song.title} loading="lazy" />
              {isCurrent && isPlaying && (
                <div className="am-song-playing-badge" aria-hidden="true">
                  <span className="am-eq-bar" style={{ height: 8 }} />
                  <span className="am-eq-bar" style={{ height: 14 }} />
                  <span className="am-eq-bar" style={{ height: 10 }} />
                </div>
              )}
            </div>

            <div className="am-song-body">
              <div style={{ flex: 1, minWidth: 0 }}>
                <div className="am-song-title">{song.title}</div>
                <div className="am-song-artist">
                  {formatArtists(song.artists)}
                  {albumText ? ` · ${albumText}` : ''}
                </div>
              </div>
              <div className="track-duration tabular-nums">{formatDuration(song.durationMs)}</div>
            </div>
          </div>
        );
      })}
    </div>
  );
};
