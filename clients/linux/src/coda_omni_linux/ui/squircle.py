"""Linux GTK4 / Cairo 统一 Apple iOS G² 连续圆角（Squircle）绘制组件，保持全端曲率平滑过渡一致。"""

from __future__ import annotations

IOS_SQUIRCLE_EXTENSION = 1.6


def compute_ios_squircle_metrics(width: float, height: float, radius: float) -> dict[str, float]:
    """计算与 @coda-omni/core 对齐的 Apple iOS G²+G³ 连续曲率圆角控制点参数。"""
    half_min = max(0.0, min(width, height) * 0.5)
    r = max(0.0, min(radius, half_min))
    if r <= 0.01:
        return {'r': 0.0, 'ext': 0.0, 'c1': 0.0, 'c2x': 0.0, 'c2y': 0.0, 'p1x': 0.0, 'p1y': 0.0, 'm1x': 0.0, 'm1y': 0.0}
    max_ext = min(r * IOS_SQUIRCLE_EXTENSION, half_min)
    s = max(0.0, min(1.0, (max_ext / r - 1.0) / (IOS_SQUIRCLE_EXTENSION - 1.0)))

    def lerp(a: float, b: float) -> float:
        return a + (b - a) * s

    return {
        'r': r,
        'ext': r * lerp(1.0, 1.6),
        'c1': r * lerp(0.82446334, 1.20766075),
        'c2x': r * lerp(0.65201921, 0.88344781),
        'c2y': r * lerp(0.04620626, 0.0),
        'p1x': r * lerp(0.5, 0.618),
        'p1y': r * lerp(0.1339746, 0.094),
        'm1x': r * lerp(0.34798079, 0.35747747),
        'm1y': r * lerp(0.22174293, 0.18625587),
    }


def trace_ios_squircle_cairo(cr: object, x: float, y: float, width: float, height: float, radius: float) -> None:
    """向 Cairo 绘图上下文写入 iOS 连续曲率圆角封闭路径（供自定义自绘组件与遮罩复用）。"""
    m = compute_ios_squircle_metrics(width, height, radius)
    if m['r'] <= 0.01:
        cr.rectangle(x, y, width, height)  # type: ignore[attr-defined]
        return
    r_edge = x + width
    b_edge = y + height
    ext, c1, c2x, c2y = m['ext'], m['c1'], m['c2x'], m['c2y']
    p1x, p1y, m1x, m1y = m['p1x'], m['p1y'], m['m1x'], m['m1y']

    cr.new_sub_path()  # type: ignore[attr-defined]
    cr.move_to(x + ext, y)  # type: ignore[attr-defined]
    cr.line_to(r_edge - ext, y)  # type: ignore[attr-defined]
    cr.curve_to(r_edge - c1, y, r_edge - c2x, y + c2y, r_edge - p1x, y + p1y)  # type: ignore[attr-defined]
    cr.curve_to(r_edge - m1x, y + m1y, r_edge - m1y, y + m1x, r_edge - p1y, y + p1x)  # type: ignore[attr-defined]
    cr.curve_to(r_edge - c2y, y + c2x, r_edge, y + c1, r_edge, y + ext)  # type: ignore[attr-defined]
    cr.line_to(r_edge, b_edge - ext)  # type: ignore[attr-defined]
    cr.curve_to(r_edge, b_edge - c1, r_edge - c2y, b_edge - c2x, r_edge - p1y, b_edge - p1x)  # type: ignore[attr-defined]
    cr.curve_to(r_edge - m1y, b_edge - m1x, r_edge - m1x, b_edge - m1y, r_edge - p1x, b_edge - p1y)  # type: ignore[attr-defined]
    cr.curve_to(r_edge - c2x, b_edge - c2y, r_edge - c1, b_edge, r_edge - ext, b_edge)  # type: ignore[attr-defined]
    cr.line_to(x + ext, b_edge)  # type: ignore[attr-defined]
    cr.curve_to(x + c1, b_edge, x + c2x, b_edge - c2y, x + p1x, b_edge - p1y)  # type: ignore[attr-defined]
    cr.curve_to(x + m1x, b_edge - m1y, x + m1y, b_edge - m1x, x + p1y, b_edge - p1x)  # type: ignore[attr-defined]
    cr.curve_to(x + c2y, b_edge - c2x, x, b_edge - c1, x, b_edge - ext)  # type: ignore[attr-defined]
    cr.line_to(x, y + ext)  # type: ignore[attr-defined]
    cr.curve_to(x, y + c1, x + c2y, y + c2x, x + p1y, y + p1x)  # type: ignore[attr-defined]
    cr.curve_to(x + m1y, y + m1x, x + m1x, y + m1y, x + p1x, y + p1y)  # type: ignore[attr-defined]
    cr.curve_to(x + c2x, y + c2y, x + c1, y, x + ext, y)  # type: ignore[attr-defined]
    cr.close_path()  # type: ignore[attr-defined]
