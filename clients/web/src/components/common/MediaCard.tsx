// 通用专辑 / 歌单 / 歌手封面卡片

import React from 'react';
import { Play } from 'lucide-react';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';

interface MediaCardProps {
  title: string;
  subtitle?: string;
  coverUrl?: string;
  rounded?: boolean;
  badge?: string;
  onClick: () => void;
  onQuickPlay?: () => void;
}

export const MediaCard: React.FC<MediaCardProps> = ({
  title,
  subtitle,
  coverUrl,
  rounded = false,
  badge,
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
          <button
            className="media-card-play"
            title="播放"
            onClick={(e) => {
              e.stopPropagation();
              onQuickPlay();
            }}
          >
            <Play size={16} fill="currentColor" style={{ marginLeft: 2 }} />
          </button>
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
