// Web 端统一 Coda-Omni 定制双色光学矢量图标与官方音乐平台 Logo 组件（消费 @coda-omni/core 单一图标规范）。

import React from 'react';
import {
  CODA_ICON_SPECS,
  hasBuiltinPlatformLogo,
  type CodaIconName,
} from '@coda-omni/core';

interface CodaIconProps {
  name: CodaIconName;
  size?: number;
  color?: string;
  active?: boolean;
  className?: string;
}

export const CodaIcon: React.FC<CodaIconProps> = ({
  name,
  size = 18,
  color = 'currentColor',
  active = false,
  className,
}) => {
  const spec = CODA_ICON_SPECS[name];
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      className={className}
      aria-hidden="true"
      style={{ flexShrink: 0 }}
    >
      {spec.filledPaths?.map((d, i) => (
        <path key={`fill-${i}`} d={d} fill={color} fillRule="evenodd" clipRule="evenodd" />
      ))}
      {spec.strokePaths.map((d, i) => (
        <path
          key={`str-${i}`}
          d={d}
          stroke={color}
          strokeWidth={active ? 2.0 : 1.85}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      ))}
    </svg>
  );
};

interface PlatformLogoProps {
  sourceId: string;
  name?: string;
  size?: number;
  radius?: number;
  fallbackColor?: string;
}

export const PlatformLogo: React.FC<PlatformLogoProps> = ({
  sourceId,
  name,
  size = 20,
  radius = 5,
  fallbackColor = '#fa2d48',
}) => {
  if (hasBuiltinPlatformLogo(sourceId)) {
    return (
      <img
        src={`/platforms/${sourceId.toLowerCase()}.png`}
        alt={name || sourceId}
        width={size}
        height={size}
        style={{
          width: size,
          height: size,
          borderRadius: radius,
          objectFit: 'cover',
          flexShrink: 0,
          display: 'block',
          background: 'transparent',
          boxShadow: 'inset 0 0 0 0.6px rgba(128, 128, 128, 0.22)',
        }}
      />
    );
  }
  return (
    <span
      aria-hidden="true"
      style={{
        width: size,
        height: size,
        borderRadius: radius,
        background: `${fallbackColor}26`,
        color: fallbackColor,
        fontSize: Math.max(10, Math.round(size * 0.5)),
        fontWeight: 700,
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        flexShrink: 0,
      }}
    >
      {(name || sourceId).slice(0, 1).toUpperCase()}
    </span>
  );
};
