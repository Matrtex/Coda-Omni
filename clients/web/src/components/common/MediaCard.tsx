// 通用专辑 / 歌单 / 歌手封面卡片：统一接入液态玻璃 CardPlayButton 悬停播控与声波动画。

import React from 'react';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { CardPlayButton } from './CardPlayButton';

export interface MediaCardSourceBadge {
  label: string;
  iconUrl?: string;
  brandColor?: string;
}

interface MediaCardProps {
  title: string;
  subtitle?: string;
  coverUrl?: string;
  rounded?: boolean;
  badge?: string;
  sourceBadge?: MediaCardSourceBadge;
  isPlayingActive?: boolean;
  onClick: () => void;
  onQuickPlay?: () => void;
}

export const MediaCard: React.FC<MediaCardProps> = ({
  title,
  subtitle,
  coverUrl,
  rounded = false,
  badge,
  sourceBadge,
  isPlayingActive = false,
  onClick,
  onQuickPlay,
}) => {
  const src = buildProxiedImageUrl(coverUrl) || generateCoverDataUri(title, subtitle);
  const badgeIconSrc = sourceBadge?.iconUrl ? buildProxiedImageUrl(sourceBadge.iconUrl) : undefined;

  return (
    <div className="media-card" onClick={onClick}>
      <div style={{ position: 'relative' }}>
        <div
          className="media-card-cover-wrap"
          style={rounded ? { borderRadius: '50%' } : undefined}
        >
          <img className="media-card-cover" src={src} alt={title} loading="lazy" />
          {badge && (
            <span
              style={{
                position: 'absolute',
                top: 8,
                left: 8,
                fontSize: 10,
                fontWeight: 600,
                padding: '3px 7px',
                borderRadius: 999,
                background: 'rgba(12,13,18,0.66)',
                backdropFilter: 'blur(10px)',
                color: '#fff',
              }}
            >
              {badge}
            </span>
          )}
          {!rounded && sourceBadge && (
            <span
              style={{
                position: 'absolute',
                left: 8,
                bottom: 8,
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                fontSize: 10,
                fontWeight: 600,
                padding: '3px 6.5px 3px 5px',
                borderRadius: 8,
                background: 'rgba(11,13,20,0.68)',
                border: '1px solid rgba(255,255,255,0.16)',
                backdropFilter: 'blur(10px)',
                color: '#f4f6fb',
                pointerEvents: 'none',
              }}
            >
              {badgeIconSrc ? (
                <img
                  src={badgeIconSrc}
                  alt=""
                  style={{ width: 13, height: 13, borderRadius: 3.5, objectFit: 'cover' }}
                />
              ) : (
                <span
                  style={{
                    width: 6,
                    height: 6,
                    borderRadius: '50%',
                    background: sourceBadge.brandColor || '#8e8e93',
                  }}
                />
              )}
              <span>{sourceBadge.label}</span>
            </span>
          )}
          {onQuickPlay && (
            <CardPlayButton
              isPlayingActive={isPlayingActive}
              label={isPlayingActive ? `暂停 ${title}` : `播放 ${title}`}
              onClick={() => onQuickPlay()}
            />
          )}
        </div>
        {rounded && sourceBadge && (
          <span
            title={sourceBadge.label}
            style={{
              position: 'absolute',
              right: 2,
              bottom: 2,
              width: 24,
              height: 24,
              borderRadius: 8,
              padding: 2,
              background: 'var(--bg-canvas, #0e0f12)',
              border: '1px solid rgba(255,255,255,0.14)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              boxSizing: 'border-box',
              pointerEvents: 'none',
            }}
          >
            {badgeIconSrc ? (
              <img
                src={badgeIconSrc}
                alt={sourceBadge.label}
                style={{ width: '100%', height: '100%', borderRadius: 5.5, objectFit: 'cover' }}
              />
            ) : (
              <span
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: '50%',
                  background: sourceBadge.brandColor || '#8e8e93',
                }}
              />
            )}
          </span>
        )}
      </div>
      <div className="media-card-title" style={rounded ? { textAlign: 'center' } : undefined}>
        {title}
      </div>
      {subtitle && (
        <div className="media-card-sub" style={rounded ? { textAlign: 'center' } : undefined}>
          {subtitle}
        </div>
      )}
    </div>
  );
};
