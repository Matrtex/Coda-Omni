// 全平台统一 Apple iOS G² 连续圆角（Squircle / Superellipse）曲线核心算法，作为各原生端圆角组件的单一数学基准。

/** Apple iOS G²+G³ 连续曲率圆角（Squircle）延伸系数（与 Figma 60% iOS 连续圆角一致）。 */
export const IOS_SQUIRCLE_EXTENSION = 1.6;

export interface IosSquircleCornerMetrics {
  readonly ext: number;
  readonly c1: number;
  readonly c2x: number;
  readonly c2y: number;
  readonly p1x: number;
  readonly p1y: number;
  readonly m1x: number;
  readonly m1y: number;
}

/** 计算精确满足 G1/G2/G3 连续曲率的 iOS 圆角三次贝塞尔控制点（直边处曲率为 0 并单调平滑递增至顶点，胶囊态严格退化为无折角正圆弧）。 */
export function computeIosSquircleCorner(radius: number, maxHalfSide: number): IosSquircleCornerMetrics {
  const r = Math.max(0, Math.min(radius, maxHalfSide));
  if (r <= 0.001) {
    return { ext: 0, c1: 0, c2x: 0, c2y: 0, p1x: 0, p1y: 0, m1x: 0, m1y: 0 };
  }
  const maxExt = Math.min(r * IOS_SQUIRCLE_EXTENSION, maxHalfSide);
  const s = Math.max(0, Math.min(1, (maxExt / r - 1) / (IOS_SQUIRCLE_EXTENSION - 1)));
  const lerp = (a: number, b: number) => a + (b - a) * s;

  // s = 0 时严格为 3×30° 精确圆弧（0.000° 切线误差、恒定曲率 1/r）；s = 1 时为精确 G2+G3 iOS 连续曲率超椭圆（直边 κ=0 → 顶点单调平滑过渡）
  return {
    ext: r * lerp(1.0, 1.6),
    c1: r * lerp(0.82446334, 1.20766075),
    c2x: r * lerp(0.65201921, 0.88344781),
    c2y: r * lerp(0.04620626, 0.0),
    p1x: r * lerp(0.5, 0.618),
    p1y: r * lerp(0.1339746, 0.094),
    m1x: r * lerp(0.34798079, 0.35747747),
    m1y: r * lerp(0.22174293, 0.18625587),
  };
}

function fmt(n: number): string {
  return Number(n.toFixed(3)).toString();
}

/** 生成任意宽高与半径的 iOS 连续曲率圆角（Squircle）标准 SVG Path 字符串，可供 Web clip-path、SVG 与跨端渲染复用。 */
export function buildIosSquirclePath(width: number, height: number, radius: number): string {
  const w = Math.max(0, width);
  const h = Math.max(0, height);
  if (w <= 0 || h <= 0) return '';
  const halfMin = Math.min(w, h) * 0.5;
  const r = Math.max(0, Math.min(radius, halfMin));
  if (r <= 0.01) {
    return `M 0 0 H ${fmt(w)} V ${fmt(h)} H 0 Z`;
  }

  const m = computeIosSquircleCorner(r, halfMin);
  const parts = [
    // 顶边与右上连续曲率圆角
    `M ${fmt(m.ext)} 0`,
    `L ${fmt(w - m.ext)} 0`,
    `C ${fmt(w - m.c1)} 0 ${fmt(w - m.c2x)} ${fmt(m.c2y)} ${fmt(w - m.p1x)} ${fmt(m.p1y)}`,
    `C ${fmt(w - m.m1x)} ${fmt(m.m1y)} ${fmt(w - m.m1y)} ${fmt(m.m1x)} ${fmt(w - m.p1y)} ${fmt(m.p1x)}`,
    `C ${fmt(w - m.c2y)} ${fmt(m.c2x)} ${fmt(w)} ${fmt(m.c1)} ${fmt(w)} ${fmt(m.ext)}`,
    // 右边与右下连续曲率圆角
    `L ${fmt(w)} ${fmt(h - m.ext)}`,
    `C ${fmt(w)} ${fmt(h - m.c1)} ${fmt(w - m.c2y)} ${fmt(h - m.c2x)} ${fmt(w - m.p1y)} ${fmt(h - m.p1x)}`,
    `C ${fmt(w - m.m1y)} ${fmt(h - m.m1x)} ${fmt(w - m.m1x)} ${fmt(h - m.m1y)} ${fmt(w - m.p1x)} ${fmt(h - m.p1y)}`,
    `C ${fmt(w - m.c2x)} ${fmt(h - m.c2y)} ${fmt(w - m.c1)} ${fmt(h)} ${fmt(w - m.ext)} ${fmt(h)}`,
    // 底边与左下连续曲率圆角
    `L ${fmt(m.ext)} ${fmt(h)}`,
    `C ${fmt(m.c1)} ${fmt(h)} ${fmt(m.c2x)} ${fmt(h - m.c2y)} ${fmt(m.p1x)} ${fmt(h - m.p1y)}`,
    `C ${fmt(m.m1x)} ${fmt(h - m.m1y)} ${fmt(m.m1y)} ${fmt(h - m.m1x)} ${fmt(m.p1y)} ${fmt(h - m.p1x)}`,
    `C ${fmt(m.c2y)} ${fmt(h - m.c2x)} 0 ${fmt(h - m.c1)} 0 ${fmt(h - m.ext)}`,
    // 左边与左上连续曲率圆角
    `L 0 ${fmt(m.ext)}`,
    `C 0 ${fmt(m.c1)} ${fmt(m.c2y)} ${fmt(m.c2x)} ${fmt(m.p1y)} ${fmt(m.p1x)}`,
    `C ${fmt(m.m1y)} ${fmt(m.m1x)} ${fmt(m.m1x)} ${fmt(m.m1y)} ${fmt(m.p1x)} ${fmt(m.p1y)}`,
    `C ${fmt(m.c2x)} ${fmt(m.c2y)} ${fmt(m.c1)} 0 ${fmt(m.ext)} 0`,
    'Z',
  ];
  return parts.join(' ');
}
