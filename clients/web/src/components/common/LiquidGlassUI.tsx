// 全站统一克制通透液态玻璃系统：悬浮播控采用真物理 WebGL2 水感折射，侧栏与大卡片采用薄边清透玻璃，层次平衡统一。

import React, { useCallback } from 'react';
import { CodaIcon } from './CodaIcons';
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

/** 平衡态水感液态玻璃光学配方：浅色对标 iOS 26 无白边极轻通透折射，深色维持烟熏黑曜石低边通透 */
export const WATER_LIQUID_GLASS_OPTICS: GlassOptics = {
  bendMode: 'edge',
  refraction: 1.14,
  magnify: 0.016,
  dispersion: 0.08,
  frostMix: 0.24,
  frostEdge: 0.12,
  clearBlur: 0.16,
  clearBlurEdge: 0.65,
  bendDepth: 0.68,
  bendCurve: 1.5,
  saturation: 1.28,
  light: 0.92,
  rim: 0.06,
  rimWidth: 0.45,
  bevel: 0.18,
  fresnel: 0.1,
  inner: 0.06,
  reflection: 0.1,
  caustic: 0.08,
  mirror: 0.14,
  cursorLight: false,
  shadow: 0.14,
  shadowSoftness: 1.35,
  shadowOffset: 0.42,
  borderAlpha: 0,
  outlineAlpha: 0,
  dark: {
    tintColor: '#0b0b0e',
    tint: 0.46,
    borderAlpha: 0,
    outlineAlpha: 0,
  },
};

export const WATER_LIQUID_OVERLAY_OPTICS: GlassOptics = {
  ...WATER_LIQUID_GLASS_OPTICS,
  tintColor: '#141418',
  dark: {
    tintColor: '#141418',
    tint: 0.28,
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

// LeiBox / Byunie 径向水光波纹切换参数：强化不规则液态玻璃扭曲折射与虹彩色散，波前所过之处实时切换深浅主题
const THEME_TURN = {
  look: 'wave' as const,
  wave: {
    amplitude: 46,
    lensWidth: 96,
    aberration: 14,
    blur: 24,
  },
  gather: 90,
  hold: 0.42,
  strike: 0.72,
  snap: 120,
  release: 240,
  run: 1120,
  tight: 24,
  curve: 0.12,
  alpha: 1.15,
  brightness: 1.15,
  dim: 1.15,
  swell: 0.24,
  tones: 0.48,
  soft: 0,
  dusk: 0.06,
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

function runRadialViewTransitionFallback(
  originEl: HTMLElement,
  applyChange: () => void
): boolean {
  const doc = document as Document & {
    startViewTransition?: (cb: () => void) => { ready: Promise<void> };
  };
  if (typeof doc.startViewTransition !== 'function') return false;
  const rect = originEl.getBoundingClientRect();
  const x = rect.left + rect.width / 2;
  const y = rect.top + rect.height / 2;
  const endRadius = Math.hypot(Math.max(x, window.innerWidth - x), Math.max(y, window.innerHeight - y));
  const vt = doc.startViewTransition(applyChange);
  void vt.ready.then(() => {
    document.documentElement.animate(
      { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${endRadius}px at ${x}px ${y}px)`] },
      { duration: 640, easing: 'cubic-bezier(0.22, 1, 0.36, 1)', pseudoElement: '::view-transition-new(root)' }
    );
  });
  return true;
}

/** 从点击按钮处发射径向液态水光波纹（LeiBox / Byunie 风格）平滑覆盖全屏切换深浅主题 */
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
    const { at, keep, under, span, above } = sweepFrom(originEl, 'center');
    const started = sweepPage({
      at,
      keep,
      under,
      span,
      above,
      from: 'center',
      colors: null,
      tune: { ...THEME_TURN, palette: THEME_PALETTE[nextTheme] },
      work: Promise.resolve(),
      change: applyChange,
    });
    if (!started && !runRadialViewTransitionFallback(originEl, applyChange)) {
      applyChange();
    }
  }, () => {
    if (!runRadialViewTransitionFallback(originEl, applyChange)) applyChange();
  });
}

interface GlassThemeSwitchButtonProps {
  isDark: boolean;
  onToggle: (next: 'dark' | 'light') => void;
}

/** 定制日月光学图标主题切换按钮（触发径向水光波纹切换深浅外观） */
export const GlassThemeSwitchButton: React.FC<GlassThemeSwitchButtonProps> = ({ isDark, onToggle }) => (
  <GlassButton
    size="sm"
    material="clear"
    tint={0.26}
    className="!h-8 !w-8 !p-0 rounded-full text-neutral-800 dark:text-white/90"
    aria-label={isDark ? '切换到浅色外观' : '切换到深色外观'}
    title={isDark ? '切换到浅色外观' : '切换到深色外观'}
    onPointerEnter={() => {
      void loadSweep().catch(() => {});
    }}
    onClick={(e) => {
      const next: 'dark' | 'light' = isDark ? 'light' : 'dark';
      triggerLiquidThemeSweep(next, e.currentTarget as HTMLElement, () => onToggle(next));
    }}
  >
    <CodaIcon name={isDark ? 'themeLight' : 'themeDark'} size={16} />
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
          ? '!bg-white/10 !border-white/14 text-white'
          : '!bg-black/[0.045] dark:!bg-white/[0.06] border border-transparent dark:border-white/[0.09]'
      } ${wrapOnMobile ? 'max-sm:flex-wrap max-sm:!rounded-[20px]' : ''}`}
      highlightClassName={
        onDarkOverlay ? '!bg-white/22' : '!bg-white/92 dark:!bg-white/15 shadow-sm'
      }
    />
  );
}
