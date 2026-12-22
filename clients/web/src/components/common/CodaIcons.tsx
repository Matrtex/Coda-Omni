// Web 端统一 iOS 纯色实心 + 细微银盐颗粒噪点矢量图标与动态平台插件图标组件（消费 @coda-omni/core 单一图标规范）。

import React, { useState } from 'react';
import {
  CODA_ICON_GRAIN_SPEC,
  CODA_ICON_SPECS,
  type CodaIconName,
} from '@coda-omni/core';
import { buildProxiedImageUrl } from '../../services/bridge/http';

/** 全局挂载一次的隐藏 SVG 银盐微颗粒滤镜定义，所有 UI 小图标通过 url(#coda-icon-grain) 零额外节点复用。 */
export const CodaIconGrainDefs: React.FC = () => (
  <svg
    width="0"
    height="0"
    aria-hidden="true"
    focusable="false"
    style={{ position: 'absolute', width: 0, height: 0, overflow: 'hidden', pointerEvents: 'none' }}
  >
    <defs>
      <filter id="coda-icon-grain" x="-4%" y="-4%" width="108%" height="108%" colorInterpolationFilters="sRGB">
        <feTurbulence
          type="fractalNoise"
          baseFrequency={CODA_ICON_GRAIN_SPEC.baseFrequency}
          numOctaves={CODA_ICON_GRAIN_SPEC.numOctaves}
          seed="17"
          stitchTiles="stitch"
          result="noise"
        />
        <feColorMatrix type="saturate" values="0" in="noise" result="mono" />
        <feComponentTransfer in="mono" result="softNoise">
          <feFuncR type="linear" slope="0.34" intercept="0.33" />
          <feFuncG type="linear" slope="0.34" intercept="0.33" />
          <feFuncB type="linear" slope="0.34" intercept="0.33" />
          <feFuncA type="linear" slope="0.19" intercept="0" />
        </feComponentTransfer>
        <feComposite in="softNoise" in2="SourceGraphic" operator="in" result="clippedNoise" />
        <feBlend in="SourceGraphic" in2="clippedNoise" mode="soft-light" />
      </filter>
    </defs>
  </svg>
);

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
      <g filter="url(#coda-icon-grain)">
        {spec.filledPaths?.map((d, i) => (
          <path key={`fill-${i}`} d={d} fill={color} fillRule="evenodd" clipRule="evenodd" />
        ))}
      </g>
    </svg>
  );
};

interface PlatformLogoProps {
  sourceId: string;
  name?: string;
  iconUrl?: string;
  glyph?: string;
  size?: number;
  radius?: number;
  fallbackColor?: string;
}

export const PlatformLogo: React.FC<PlatformLogoProps> = ({
  sourceId,
  name,
  iconUrl,
  glyph,
  size = 20,
  radius = 5,
  fallbackColor = '#fa2d48',
}) => {
  const [imgFailed, setImgFailed] = useState(false);
  const resolvedSrc = !imgFailed && iconUrl ? buildProxiedImageUrl(iconUrl) : undefined;

  if (resolvedSrc) {
    return (
      <img
        src={resolvedSrc}
        alt={name || sourceId}
        width={size}
        height={size}
        onError={() => setImgFailed(true)}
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
      {(glyph || name || sourceId).slice(0, 1).toUpperCase()}
    </span>
  );
};
