// 全站统一克制通透液态玻璃系统：悬浮播控采用真物理 WebGL2 水感折射，侧栏与大卡片采用薄边清透玻璃，层次平衡统一。

import React, { useCallback } from 'react';
import { Moon, Sun } from 'lucide-react';
import {
  GlassButton as BaseGlassButton,
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassButtonGroupSeparator,
  GlassLayer,
  GlassLens,
  GlassStyles,
  GlassTabs,
  type GlassButtonProps,
  type GlassCardProps,
  type GlassOptics,
  type GlassTabOption,
} from '../../vendor/liquid-glass';
import { RangeSlider } from '../../vendor/liquid-glass/controls/RangeSlider';
import { Switch } from '../../vendor/liquid-glass/controls/Switch';

export {
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassButtonGroupSeparator,
  GlassLayer,
  GlassLens,
  GlassStyles,
  GlassTabs,
  RangeSlider,
  Switch,
};

/** 平衡态水感液态玻璃光学配方：边缘保留真实水膜折射与柔和焦散，中心适度柔化确保文字图标清晰可读 */
export const WATER_LIQUID_GLASS_OPTICS: GlassOptics = {
  bendMode: 'edge',
  refraction: 1.05,
  magnify: 0.025,
  dispersion: 0.09,
  frostMix: 0.72,
  frostEdge: 0.24,
  clearBlur: 0.3,
  clearBlurEdge: 1.2,
  bendDepth: 0.72,
  bendCurve: 1.48,
  saturation: 1.28,
  light: 0.88,
  rim: 0.88,
  rimWidth: 0.9,
  bevel: 0.62,
  fresnel: 0.86,
  inner: 0.36,
  reflection: 0.78,
  caustic: 0.36,
  mirror: 0.56,
  cursorLight: true,
  shadow: 0.42,
  shadowSoftness: 1.12,
  shadowOffset: 0.55,
  borderAlpha: 0,
  outlineAlpha: 0,
  dark: {
    tintColor: '#1b2232',
    tint: 0.22,
    borderAlpha: 0,
    outlineAlpha: 0,
  },
};

export const WATER_LIQUID_OVERLAY_OPTICS: GlassOptics = {
  ...WATER_LIQUID_GLASS_OPTICS,
  tintColor: '#181e2c',
  dark: {
    tintColor: '#181e2c',
    tint: 0.26,
    borderAlpha: 0,
    outlineAlpha: 0,
  },
};

export interface LiquidGlassCapsuleProps extends Omit<GlassCardProps, 'material'> {
  /** 是否处于全屏暗色沉浸层 */
  overlay?: boolean;
}

/** 悬浮交互胶囊（播放条、手机底栏、搜索框与浮层）：边缘真实水感折射 + 中心均衡通透 */
export const LiquidGlassCapsule: React.FC<LiquidGlassCapsuleProps> = ({
  overlay = false,
  tint,
  blur = 8,
  live = true,
  optics,
  className = '',
  children,
  onPointerMove,
  onPointerLeave,
  ...rest
}) => {
  const baseOptics = overlay ? WATER_LIQUID_OVERLAY_OPTICS : WATER_LIQUID_GLASS_OPTICS;
  const mergedOptics: GlassOptics = optics ? { ...baseOptics, ...optics } : baseOptics;
  const effectiveTint = tint ?? (overlay ? 0.32 : 0.42);

  const handleMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const rect = e.currentTarget.getBoundingClientRect();
      e.currentTarget.style.setProperty('--glass-mx', `${Math.round(e.clientX - rect.left)}px`);
      e.currentTarget.style.setProperty('--glass-my', `${Math.round(e.clientY - rect.top)}px`);
      e.currentTarget.style.setProperty('--glass-glow', '1');
      onPointerMove?.(e);
    },
    [onPointerMove]
  );

  const handleLeave = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      e.currentTarget.style.setProperty('--glass-glow', '0');
      onPointerLeave?.(e);
    },
    [onPointerLeave]
  );

  return (
    <div
      data-glass-host=""
      className={`ios-liquid-glass ${overlay ? 'ios-liquid-overlay' : ''} ${className}`}
      onPointerMove={handleMove}
      onPointerLeave={handleLeave}
      {...rest}
    >
      <GlassLayer
        material="clear"
        tint={effectiveTint}
        blur={blur}
        live={live}
        swell={false}
        pull={false}
        optics={mergedOptics}
      />
      {children}
    </div>
  );
};

/** 建筑级薄边清透玻璃卡片：统一全站通透玻璃语言，同时消除厚重鼓包倒角与拼接色块 */
export const GlassCard: React.FC<GlassCardProps> = ({
  material: _material,
  tint: _tint,
  blur: _blur,
  live: _live,
  optics: _optics,
  className = '',
  children,
  onPointerMove,
  onPointerLeave,
  ...rest
}) => {
  const corners = /(^|\s)!?rounded-/.test(className) ? '' : 'rounded-[22px]';

  const handleMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const rect = e.currentTarget.getBoundingClientRect();
      e.currentTarget.style.setProperty('--glass-mx', `${Math.round(e.clientX - rect.left)}px`);
      e.currentTarget.style.setProperty('--glass-my', `${Math.round(e.clientY - rect.top)}px`);
      e.currentTarget.style.setProperty('--glass-glow', '1');
      onPointerMove?.(e);
    },
    [onPointerMove]
  );

  const handleLeave = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      e.currentTarget.style.setProperty('--glass-glow', '0');
      onPointerLeave?.(e);
    },
    [onPointerLeave]
  );

  return (
    <div
      className={`ios-crystal-panel ${corners} ${className}`}
      onPointerMove={handleMove}
      onPointerLeave={handleLeave}
      {...rest}
    >
      {children}
    </div>
  );
};

/** 轻盈通透液态玻璃按钮：保留细腻水滴光泽，避免浅色画布下发暗臃肿 */
export const GlassButton: React.FC<GlassButtonProps> = ({ material = 'clear', tint, ...rest }) => (
  <BaseGlassButton material={material} tint={tint ?? (material === 'clear' ? 0.22 : undefined)} {...rest} />
);

// 保留上游液态主题流光波浪的精确时序与双色调色板（MIT, bilalgursen/liquid-glass）
const THEME_TURN = {
  look: 'band' as const,
  gather: 620,
  hold: 1,
  strike: 1,
  snap: 440,
  release: 220,
  run: 2700,
  tight: 28,
  curve: 0.12,
  alpha: 1.1,
  brightness: 1.15,
  dim: 1.15,
  swell: 0.15,
  tones: 0,
  soft: 1.2,
  dusk: 0.09,
};

const THEME_PALETTE = {
  dark: {
    a: [0.6845, 0.4668, 0.5485] as [number, number, number],
    b: [0.3523, 0.3275, 0.4449] as [number, number, number],
    c: [0.5, 0.5, 0.5] as [number, number, number],
    d: [0.8777, 0.2144, 0.525] as [number, number, number],
  },
  light: {
    a: [0.2145, 0.5587, 0.8347] as [number, number, number],
    b: [0.258, 0.2285, 0.173] as [number, number, number],
    c: [0.5, 0.5, 0.5] as [number, number, number],
    d: [0.3511, 0.9302, 0.6401] as [number, number, number],
  },
};

const loadSweep = () => import('../../vendor/liquid-glass/glass-sweep');

/** 使用液态波浪（glass-sweep）平滑切换深浅主题 */
export function triggerLiquidThemeSweep(
  nextTheme: 'dark' | 'light',
  originEl: HTMLElement | null | undefined,
  applyChange: () => void
): void {
  if (!originEl || document.hidden || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    applyChange();
    return;
  }
  void loadSweep().then(({ sweepFrom, sweepPage }) => {
    const { at, keep, above } = sweepFrom(originEl, 'center');
    const started = sweepPage({
      at,
      keep,
      above,
      from: 'top',
      colors: null,
      tune: { ...THEME_TURN, palette: THEME_PALETTE[nextTheme] },
      work: Promise.resolve(),
      change: applyChange,
    });
    if (!started) applyChange();
  }, applyChange);
}

interface GlassThemeSwitchButtonProps {
  isDark: boolean;
  onToggle: (next: 'dark' | 'light') => void;
}

/** 侧边栏顶部的轻盈通透液态玻璃主题切换按钮 */
export const GlassThemeSwitchButton: React.FC<GlassThemeSwitchButtonProps> = ({ isDark, onToggle }) => (
  <GlassButton
    size="sm"
    material="clear"
    tint={0.26}
    className="!h-8 !w-8 !p-0 rounded-full text-neutral-800 dark:text-white/90"
    aria-label={isDark ? '切换到浅色模式' : '切换到深色模式'}
    title={isDark ? '切换浅色主题（液态波浪）' : '切换深色主题（液态波浪）'}
    onPointerEnter={() => {
      void loadSweep().catch(() => {});
    }}
    onClick={(e) => {
      const next: 'dark' | 'light' = isDark ? 'light' : 'dark';
      triggerLiquidThemeSweep(next, e.currentTarget as HTMLElement, () => onToggle(next));
    }}
  >
    {isDark ? <Moon size={15} /> : <Sun size={15} />}
  </GlassButton>
);

interface LiquidSegmentTabsProps<T extends string> {
  value: T;
  onChange: (value: T) => void;
  options: Array<{ value: T; label: string; icon?: React.ReactNode }>;
  size?: 'sm' | 'md' | 'lg';
  ariaLabel?: string;
  onDarkOverlay?: boolean;
  wrapOnMobile?: boolean;
}

/** 带 WebGL2 光学水滴放大透镜的分段控制器 */
export function LiquidSegmentTabs<T extends string>({
  value,
  onChange,
  options,
  size = 'sm',
  ariaLabel = '分段切换',
  onDarkOverlay = false,
  wrapOnMobile = false,
}: LiquidSegmentTabsProps<T>) {
  const mapped: GlassTabOption<T>[] = options.map((o) => ({
    value: o.value,
    label: o.label,
    icon: o.icon,
  }));

  return (
    <GlassTabs<T>
      value={value}
      onValueChange={onChange}
      options={mapped}
      size={size}
      aria-label={ariaLabel}
      className={`ios-liquid-track ${
        onDarkOverlay
          ? '!bg-white/10 !border-white/18 text-white'
          : '!bg-black/[0.045] dark:!bg-white/[0.06] border border-black/[0.06] dark:border-white/[0.11]'
      } ${wrapOnMobile ? 'max-sm:flex-wrap max-sm:!rounded-[20px]' : ''}`}
      highlightClassName={
        onDarkOverlay ? '!bg-white/22' : '!bg-white/92 dark:!bg-white/15 shadow-sm'
      }
    />
  );
}
