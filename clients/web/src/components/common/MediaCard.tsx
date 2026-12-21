// 通用专辑 / 歌单 / 歌手封面卡片：统一接入液态玻璃 CardPlayButton 悬停播控与声波动画。

import React from 'react';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { CardPlayButton } from './CardPlayButton';

interface MediaCardProps {
  title: string;
  subtitle?: string;
  coverUrl?: string;
  rounded?: boolean;
  badge?: string;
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
  isPlayingActive = false,
  onClick,
  onQuickPlay,
}) => {
  const src = buildProxiedImageUrl(coverUrl) || generateCoverDataUri(title, subtitle);

  return (
    <div className="media-card" onClick={onClick}>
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
        {onQuickPlay && (
          <CardPlayButton
            isPlayingActive={isPlayingActive}
            label={isPlayingActive ? `暂停 ${title}` : `播放 ${title}`}
            onClick={() => onQuickPlay()}
          />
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
