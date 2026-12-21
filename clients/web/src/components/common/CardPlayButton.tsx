// 歌单与精选卡片统一液态玻璃播控按钮：悬停弹性微弹 + 正在播放三柱律动声波（1:1 同步 Windows 旗舰版）。

import React from 'react';
import { Play } from 'lucide-react';

interface CardPlayButtonProps {
  isPlayingActive?: boolean;
  inline?: boolean;
  alwaysVisible?: boolean;
  label?: string;
  onClick: (e: React.MouseEvent<HTMLButtonElement>) => void;
}

export const CardPlayButton: React.FC<CardPlayButtonProps> = ({
  isPlayingActive = false,
  inline = false,
  alwaysVisible = false,
  label,
  onClick,
}) => {
  const ariaLabel = label ?? (isPlayingActive ? '暂停播放' : '立即播放');
  const classes = [
    'card-play-btn',
    inline ? 'is-inline' : 'is-floating',
    isPlayingActive ? 'is-playing' : '',
    alwaysVisible ? 'is-always-visible' : '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <button
      type="button"
      className={classes}
      title={ariaLabel}
      aria-label={ariaLabel}
      aria-pressed={isPlayingActive}
      onClick={(e) => {
        e.stopPropagation();
        onClick(e);
      }}
    >
      {isPlayingActive ? (
        <span className="card-play-eq" aria-hidden="true">
          <span className="card-play-eq-bar b1" />
          <span className="card-play-eq-bar b2" />
          <span className="card-play-eq-bar b3" />
        </span>
      ) : (
        <Play size={14} fill="currentColor" style={{ marginLeft: 1.5 }} aria-hidden="true" />
      )}
    </button>
  );
};
