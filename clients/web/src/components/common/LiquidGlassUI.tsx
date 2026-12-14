// LeiBox / bilalgursen/liquid-glass React 液态玻璃组件适配层与液态波纹主题切换控件。

import React from 'react';
import { Moon, Sun } from 'lucide-react';
import {
  GlassBadge,
  GlassButton,
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassCard,
  GlassLayer,
  GlassLens,
  GlassStyles,
  GlassTabs,
  type GlassTabOption,
} from '../../vendor/liquid-glass';
import { RangeSlider } from '../../vendor/liquid-glass/controls/RangeSlider';
import { Switch } from '../../vendor/liquid-glass/controls/Switch';
import { Checkbox } from '../../vendor/liquid-glass/controls/Checkbox';

export {
  GlassBadge,
  GlassButton,
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassCard,
  GlassLayer,
  GlassLens,
  GlassStyles,
  GlassTabs,
  RangeSlider,
  Switch,
  Checkbox,
};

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

/** 侧边栏顶部的液态玻璃深浅主题切换按钮 */
export const GlassThemeSwitchButton: React.FC<GlassThemeSwitchButtonProps> = ({ isDark, onToggle }) => (
  <GlassButton
    size="sm"
    material="clear"
    className="!h-8 !w-8 !p-0 rounded-full text-neutral-700 dark:text-white/85"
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

/** 带 WebGL2 光学放大透镜的液态玻璃分段控制器 */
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
      className={`${
        onDarkOverlay
          ? '!bg-white/14 !border-white/20 text-white'
          : '!bg-black/[0.06] dark:!bg-white/[0.08] border border-black/[0.07] dark:border-white/[0.12]'
      } ${wrapOnMobile ? 'max-sm:flex-wrap max-sm:!rounded-[20px]' : ''}`}
      highlightClassName={
        onDarkOverlay ? '!bg-white/25' : '!bg-white dark:!bg-white/18 shadow-sm'
      }
    />
  );
}
