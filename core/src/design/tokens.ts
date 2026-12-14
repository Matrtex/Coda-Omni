// Coda-Omni 4px 网格设计系统 Tokens（全平台统一基准）

export const Spacing = {
  micro: 2,
  tight: 4,
  small: 8,
  control: 12,
  component: 16,
  section: 20,
  phonePage: 20,
  page: 24,
  group: 24,
  discoverySection: 32,
} as const;

export const ComponentMetrics = {
  trackRowHeight: 64,
  trackCoverSize: 48,
  trackRowHorizontalInset: 12,
  controlHeight: 44,
  detailPrimaryActionHeight: 52,
  floatingPlayerHeight: 64,
  floatingPlayerInsetX: 16,
  floatingPlayerInsetBottom: 12,
  sidebarWidth: 248,
  mobileTabBarHeight: 62,
} as const;

export const Breakpoints = {
  mobileMax: 767,
  tabletMax: 1023,
  desktopMin: 1024,
} as const;

export const Typography = {
  desktop: {
    pageTitle: { size: 28, weight: 700 },
    sectionTitle: { size: 22, weight: 600 },
    detailTitle: { size: 22, weight: 700 },
    cardTitle: { size: 15, weight: 600 },
    trackTitle: { size: 14, weight: 500 },
    body: { size: 13, weight: 400 },
    secondary: { size: 12, weight: 400 },
    caption: { size: 11, weight: 400 },
    badge: { size: 10, weight: 500 },
  },
  mobile: {
    pageTitle: { size: 30, weight: 700 },
    sectionTitle: { size: 22, weight: 600 },
    detailTitle: { size: 22, weight: 700 },
    cardTitle: { size: 15, weight: 600 },
    trackTitle: { size: 15, weight: 500 },
    body: { size: 14, weight: 400 },
    secondary: { size: 13, weight: 400 },
    caption: { size: 12, weight: 400 },
    badge: { size: 10, weight: 500 },
  },
} as const;
