// Web 端统一 iOS G² 连续圆角（Squircle）容器组件：基于 @coda-omni/core 精确超椭圆路径实现全浏览器一致的丝滑圆角裁剪。

import React, { useEffect, useRef, useState } from 'react';
import { buildIosSquirclePath } from '@coda-omni/core';

export interface IosSquircleProps extends React.HTMLAttributes<HTMLDivElement> {
  radius?: number;
}

export const IosSquircle: React.FC<IosSquircleProps> = ({
  radius = 16,
  className = '',
  style,
  children,
  ...rest
}) => {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const [clipPath, setClipPath] = useState<string | undefined>(undefined);

  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    const sync = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width > 1 && rect.height > 1) {
        const d = buildIosSquirclePath(rect.width, rect.height, radius);
        setClipPath(d ? `path("${d}")` : undefined);
      }
    };
    sync();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => ro.disconnect();
  }, [radius]);

  return (
    <div
      ref={hostRef}
      className={`ios-squircle ${className}`}
      style={{
        borderRadius: radius,
        ...(clipPath ? { clipPath } : {}),
        ...style,
      }}
      {...rest}
    >
      {children}
    </div>
  );
};
