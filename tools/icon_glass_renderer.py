"""Coda-Omni 02 破界飞跃双音图标光学渲染器：提供精确三次贝塞尔矢量采样与 C∞ 连续 SDF 真液态玻璃渲染。"""

from __future__ import annotations

import math
import re
import cv2
import numpy as np
from PIL import Image, ImageDraw

MASTER_SIZE = 1024
MASK_SS = 2048  # 2x 超采样抗锯齿遮罩画布

# 02 · 破界飞跃双音（左右符杆严格等宽 15.8px，飞梁与左杆间保留 11.5px 破界呼吸缝）
LEFT_NOTE_D = (
    "M 92.3 114.2 "
    "C 92.3 109.8 95.8 106.3 100.2 106.3 "
    "C 104.6 106.3 108.1 109.8 108.1 114.2 "
    "L 108.1 165.4 "
    "C 108.1 178.4 97.3 190.7 82.2 193.5 "
    "C 67.4 196.2 53.7 188.0 51.5 175.4 "
    "C 49.3 162.8 59.6 150.6 74.2 147.8 "
    "C 80.9 146.5 87.4 147.8 92.3 151.0 Z"
)

RIGHT_BEAM_NOTE_D = (
    "M 188.5 64.5 "
    "C 188.5 55.2 180.1 48.2 171.0 50.1 "
    "L 106.2 63.2 "
    "C 98.3 64.8 92.8 71.7 92.8 79.7 "
    "C 92.8 87.8 100.1 93.7 108.1 92.1 "
    "L 166.5 80.2 "
    "C 169.8 79.5 172.7 82.0 172.7 85.3 "
    "L 172.7 134.8 "
    "C 167.8 131.6 161.3 130.3 154.5 131.6 "
    "C 139.9 134.4 129.6 146.6 131.8 159.2 "
    "C 134.0 171.8 147.7 180.0 162.5 177.3 "
    "C 177.6 174.5 188.5 162.2 188.5 149.2 Z"
)

# 与 SVG 画布对齐的微小视觉居中偏移
GLYPH_OFFSET_X = 6.0
GLYPH_OFFSET_Y = 6.0
TOKEN_RE = re.compile(r"[MLCZ]|-?\d+(?:\.\d+)?")


def sample_cubic_path(path_d: str, steps_per_curve: int = 48) -> list[tuple[float, float]]:
    """解析仅含 M/L/C/Z 的闭合 SVG 路径并按三次贝塞尔高精度采样为多边形顶点。"""
    tokens = TOKEN_RE.findall(path_d)
    pts: list[tuple[float, float]] = []
    idx = 0
    cmd = ""
    cx = cy = 0.0
    while idx < len(tokens):
        tok = tokens[idx]
        if tok in ("M", "L", "C", "Z"):
            cmd = tok
            idx += 1
            if cmd == "Z":
                continue
        if cmd == "M":
            cx, cy = float(tokens[idx]), float(tokens[idx + 1])
            pts.append((cx, cy))
            idx += 2
            cmd = "L"
        elif cmd == "L":
            cx, cy = float(tokens[idx]), float(tokens[idx + 1])
            pts.append((cx, cy))
            idx += 2
        elif cmd == "C":
            x1, y1 = float(tokens[idx]), float(tokens[idx + 1])
            x2, y2 = float(tokens[idx + 2]), float(tokens[idx + 3])
            x3, y3 = float(tokens[idx + 4]), float(tokens[idx + 5])
            for k in range(1, steps_per_curve + 1):
                t = k / steps_per_curve
                mt = 1.0 - t
                px = mt * mt * mt * cx + 3 * mt * mt * t * x1 + 3 * mt * t * t * x2 + t * t * t * x3
                py = mt * mt * mt * cy + 3 * mt * mt * t * y1 + 3 * mt * t * t * y2 + t * t * t * y3
                pts.append((px, py))
            cx, cy = x3, y3
            idx += 6
    return pts


def build_squircle_polygon(size: int, margin_ratio: float = 0.03125, n: float = 4.9, steps: int = 720) -> list[tuple[float, float]]:
    """构造 Apple 连续曲率超椭圆（Lamé n=4.9）高精度轮廓多边形。"""
    cx = cy = size / 2.0
    radius = size * (0.5 - margin_ratio)
    exponent = 2.0 / n
    pts: list[tuple[float, float]] = []
    for i in range(steps):
        theta = (2.0 * math.pi * i) / steps
        cos_t = math.cos(theta)
        sin_t = math.sin(theta)
        x = cx + math.copysign(abs(cos_t) ** exponent, cos_t) * radius
        y = cy + math.copysign(abs(sin_t) ** exponent, sin_t) * radius
        pts.append((x, y))
    return pts


def rasterize_glyph_mask(path_d: str, out_size: int = MASTER_SIZE) -> np.ndarray:
    """在 2048px 超采样画布上光栅化精准贝塞尔音符遮罩并下采样为 0..1 float32 数组。"""
    scale = MASK_SS / 256.0
    raw_pts = sample_cubic_path(path_d, steps_per_curve=56)
    scaled = [((x + GLYPH_OFFSET_X) * scale, (y + GLYPH_OFFSET_Y) * scale) for x, y in raw_pts]
    im = Image.new("L", (MASK_SS, MASK_SS), 0)
    ImageDraw.Draw(im).polygon(scaled, fill=255)
    resized = im.resize((out_size, out_size), Image.Resampling.LANCZOS)
    return np.asarray(resized, dtype=np.float32) / 255.0


def rasterize_squircle_mask(out_size: int = MASTER_SIZE, inset_ratio: float = 0.03125) -> tuple[np.ndarray, np.ndarray]:
    """生成 Apple 超椭圆裁剪遮罩及其内部精确欧氏 SDF。"""
    im = Image.new("L", (MASK_SS, MASK_SS), 0)
    pts = build_squircle_polygon(MASK_SS, margin_ratio=inset_ratio, n=4.9, steps=720)
    ImageDraw.Draw(im).polygon(pts, fill=255)
    resized = im.resize((out_size, out_size), Image.Resampling.LANCZOS)
    mask = np.asarray(resized, dtype=np.float32) / 255.0
    sdf = cv2.distanceTransform((mask >= 0.5).astype(np.uint8), cv2.DIST_L2, cv2.DIST_MASK_PRECISE)
    return mask, sdf


def build_liquid_pillow_normals(
    alpha_mask: np.ndarray,
    blur_r: float = 26.0,
    slope_gain: float = 18.0,
) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """使用 C∞ 连续高斯表面张力高度场计算液态球冠平滑法线，避免硬棱 Bevel 台阶折痕。"""
    binary = (alpha_mask >= 0.5).astype(np.uint8)
    dist_in = cv2.distanceTransform(binary, cv2.DIST_L2, cv2.DIST_MASK_PRECISE)
    dist_out = cv2.distanceTransform(1 - binary, cv2.DIST_L2, cv2.DIST_MASK_PRECISE)
    sdf = dist_in - dist_out

    pillow = cv2.GaussianBlur(alpha_mask, (0, 0), sigmaX=blur_r)
    rim_curve = cv2.GaussianBlur(alpha_mask, (0, 0), sigmaX=blur_r * 0.36)
    height = np.power(np.clip(pillow * 0.72 + rim_curve * 0.28, 0.0, 1.0), 0.72)

    gx = cv2.Sobel(height, cv2.CV_32F, 1, 0, ksize=7) / 64.0
    gy = cv2.Sobel(height, cv2.CV_32F, 0, 1, ksize=7) / 64.0
    nx = -gx * slope_gain
    ny = -gy * slope_gain
    nz = np.ones_like(height)
    inv_len = 1.0 / np.sqrt(nx * nx + ny * ny + nz * nz + 1e-6)
    return sdf, nx * inv_len, ny * inv_len, nz * inv_len


def _make_mercury_background(mode: str, size: int) -> np.ndarray:
    y, x = np.mgrid[0:size, 0:size].astype(np.float32) / (size - 1)
    diag = np.clip(x * 0.38 + y * 0.62, 0.0, 1.0)

    def mix(c0: list[float], c1: list[float], t: np.ndarray) -> np.ndarray:
        t3 = t[..., None]
        return np.array(c0, dtype=np.float32) * (1.0 - t3) + np.array(c1, dtype=np.float32) * t3

    def blob(cx: float, cy: float, sx: float, sy: float, col: list[float], weight: float) -> np.ndarray:
        g = np.exp(-(((x - cx) / sx) ** 2 + ((y - cy) / sy) ** 2))
        return g[..., None] * np.array(col, dtype=np.float32) * weight

    if mode == "light":
        bg = mix([0.992, 0.993, 0.998], [0.892, 0.898, 0.916], diag)
        ribbon = np.exp(-(((x * 0.62 + y * 0.78) - 0.56) / 0.16) ** 2)
        bg -= ribbon[..., None] * np.array([0.10, 0.10, 0.12], dtype=np.float32) * 0.55
        bg += blob(0.28, 0.22, 0.36, 0.30, [1.0, 1.0, 1.0], 0.10)
        return np.clip(bg, 0.0, 1.0)

    if mode == "tinted":
        bg = mix([0.22, 0.225, 0.245], [0.068, 0.070, 0.082], diag)
        ribbon = np.exp(-(((x * 0.62 + y * 0.78) - 0.56) / 0.15) ** 2)
        bg += ribbon[..., None] * np.array([0.85, 0.86, 0.90], dtype=np.float32) * 0.15
        return np.clip(bg, 0.0, 1.0)

    # dark：纯净中性碳黑曜石 + 极其克制的铂银柔光带
    bg = mix([0.085, 0.086, 0.098], [0.024, 0.025, 0.030], diag)
    ribbon = np.exp(-(((x * 0.62 + y * 0.78) - 0.56) / 0.14) ** 2)
    bg += ribbon[..., None] * np.array([0.82, 0.84, 0.90], dtype=np.float32) * 0.14
    bg += blob(0.30, 0.25, 0.38, 0.32, [0.92, 0.93, 0.96], 0.10)
    return np.clip(bg, 0.0, 1.0)


def _refract_sample(img: np.ndarray, nx: np.ndarray, ny: np.ndarray, strength_px: float, ca_px: float) -> np.ndarray:
    h, w = img.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    out = np.empty_like(img)
    for ch, off in enumerate((strength_px - ca_px, strength_px, strength_px + ca_px)):
        mx = np.clip(xx - nx * off, 0, w - 1)
        my = np.clip(yy - ny * off, 0, h - 1)
        out[..., ch] = cv2.remap(img[..., ch], mx, my, interpolation=cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    return out


def _shade_liquid_piece(
    canvas: np.ndarray,
    alpha: np.ndarray,
    sdf: np.ndarray,
    nx: np.ndarray,
    ny: np.ndarray,
    nz: np.ndarray,
    *,
    mode: str,
    clear: bool,
    tint: tuple[float, float, float],
    veil: float,
    refract_px: float,
    ca_px: float,
    blur_sigma: float,
    shadow_a: float,
    caustic_a: float,
    spec_a: float,
    fresnel_a: float,
    inner_rim_a: float,
) -> np.ndarray:
    sz = canvas.shape[0]
    res = canvas.copy()
    is_light = mode == "light"

    # 1. 双层悬浮柔影
    sh_far = cv2.GaussianBlur(cv2.warpAffine(alpha, np.float32([[1, 0, 10], [0, 1, 28]]), (sz, sz)), (0, 0), sigmaX=24.0)
    sh_near = cv2.GaussianBlur(cv2.warpAffine(alpha, np.float32([[1, 0, 4], [0, 1, 10]]), (sz, sz)), (0, 0), sigmaX=7.5)
    sh_col = np.array([0.04, 0.05, 0.09], dtype=np.float32) if is_light else np.array([0.0, 0.0, 0.0], dtype=np.float32)
    sh_w = np.clip(sh_far * shadow_a + sh_near * (shadow_a * 0.42), 0.0, 0.72)[..., None]
    res = res * (1.0 - sh_w) + sh_col * sh_w

    # 2. 底部焦散透光亮斑（Caustic pool）
    if caustic_a > 0:
        c_shift = cv2.warpAffine(alpha, np.float32([[1, 0, 14], [0, 1, 30]]), (sz, sz))
        c_core = np.clip(c_shift * (1.0 - cv2.GaussianBlur(c_shift, (0, 0), sigmaX=20.0) * 0.35), 0.0, 1.0)
        c_mask = cv2.GaussianBlur(c_core, (0, 0), sigmaX=12.0)[..., None]
        res = np.clip(res + c_mask * np.array([0.96, 0.98, 1.0], dtype=np.float32) * caustic_a, 0.0, 1.0)

    # 3. 微磨砂折射采样 + RGB 色散
    bg_src = cv2.GaussianBlur(res, (0, 0), sigmaX=blur_sigma) if blur_sigma > 0 else res
    refracted = _refract_sample(bg_src, nx, ny, refract_px, ca_px)

    # 4. 双软箱棚拍反射 + 光滑菲涅尔 + 极细弧唇折光（零粗白边）
    l1 = np.array([-0.42, -0.78, 0.46], dtype=np.float32)
    l1 /= np.linalg.norm(l1)
    l2 = np.array([0.52, 0.70, 0.49], dtype=np.float32)
    l2 /= np.linalg.norm(l2)
    h1 = l1 + np.array([0, 0, 1], dtype=np.float32)
    h1 /= np.linalg.norm(h1)
    h2 = l2 + np.array([0, 0, 1], dtype=np.float32)
    h2 /= np.linalg.norm(h2)

    ndh1 = np.clip(nx * h1[0] + ny * h1[1] + nz * h1[2], 0.0, 1.0)
    ndh2 = np.clip(nx * h2[0] + ny * h2[1] + nz * h2[2], 0.0, 1.0)
    ndl = np.clip(nx * l1[0] + ny * l1[1] + nz * l1[2], 0.0, 1.0)

    spec_crisp = np.power(ndh1, 120.0) * spec_a
    spec_soft = np.power(ndh1, 14.0) * (spec_a * 0.28)
    spec_bounce = np.power(ndh2, 42.0) * (spec_a * 0.46)
    fresnel = np.power(np.clip(1.0 - nz, 0.0, 1.0), 2.2) * fresnel_a

    lip = np.exp(-((sdf - 2.8) / 4.2) ** 2) * (alpha > 0.02)
    lip_top = lip * np.clip((-ny) * 0.8 + (-nx) * 0.35 + 0.25, 0.0, 1.0) * inner_rim_a
    lip_bot = lip * np.clip(ny * 0.8 + nx * 0.35 + 0.15, 0.0, 1.0) * (inner_rim_a * 0.55)

    tint_arr = np.array(tint, dtype=np.float32)
    if clear:
        body = refracted * (1.0 - veil) + tint_arr * veil
        if is_light:
            edge_ao = np.exp(-(np.maximum(sdf, 0.0) / 15.0) ** 2) * (1.0 - ndl * 0.65) * 0.24
            body = body * (1.0 - edge_ao[..., None])
            body += (spec_crisp * 1.15 + spec_soft * 0.45 + spec_bounce * 0.35 + lip_top * 0.65)[..., None]
            body -= (lip_bot * 0.40)[..., None]
        else:
            edge_ao = np.exp(-(np.maximum(sdf, 0.0) / 14.0) ** 2) * (1.0 - ndl) * 0.22
            body = body * (1.08 - edge_ao[..., None])
            body += (fresnel + spec_crisp + spec_soft + spec_bounce + lip_top + lip_bot)[..., None] * np.array(
                [0.96, 0.98, 1.0], dtype=np.float32
            )
    else:
        if is_light:
            body = tint_arr * (0.76 + 0.30 * ndl[..., None])
            body += (spec_crisp * 0.72 + spec_soft * 0.28 + spec_bounce * 0.22 + fresnel * 0.32 + lip_top * 0.42)[
                ..., None
            ] * np.array([0.93, 0.96, 1.0], dtype=np.float32)
        else:
            body = tint_arr * (0.86 + 0.16 * ndl[..., None])
            body -= (np.exp(-(np.maximum(sdf, 0.0) / 12.0) ** 2) * (1.0 - ndl) * 0.12)[..., None]
            body += (spec_crisp * 0.55 + spec_soft * 0.26 + spec_bounce * 0.18 + lip_top * 0.28)[..., None]

    body = np.clip(body, 0.0, 1.0)
    a3 = alpha[..., None]
    return np.clip(res * (1.0 - a3) + body * a3, 0.0, 1.0)


def _apply_finish(canvas: np.ndarray, mode: str, squircle: bool, inset_ratio: float) -> Image.Image:
    sz = canvas.shape[0]
    yy, xx = np.mgrid[0:sz, 0:sz].astype(np.float32) / (sz - 1)
    dome = np.clip(1.0 - ((xx - 0.5) * 1.45) ** 2 - (yy * 1.65) ** 2, 0.0, 1.0)
    is_light = mode == "light"
    out = canvas + dome[..., None] * (0.02 if is_light else 0.055)

    if not squircle:
        rgb = np.clip(out * 255.0, 0, 255).astype(np.uint8)
        return Image.fromarray(rgb, mode="RGB").convert("RGBA")

    sq_mask, sq_sdf = rasterize_squircle_mask(sz, inset_ratio=inset_ratio)
    edge = np.exp(-((sq_sdf - 1.2) / 1.8) ** 2) * (sq_mask > 0.01)
    if is_light:
        sd = np.clip(xx * 0.45 + yy * 0.65, 0.0, 1.0)
        out -= (edge * sd * 0.07)[..., None]
    else:
        ld = np.clip(1.0 - (xx * 0.65 + yy * 0.75), 0.15, 1.0)
        out += (edge * ld * 0.16)[..., None]
    out = np.clip(out, 0.0, 1.0)
    rgba = np.clip(np.dstack([out * 255.0, sq_mask * 255.0]), 0, 255).astype(np.uint8)
    return Image.fromarray(rgba, mode="RGBA")


class IconMasterCache:
    """缓存 1024px 贝塞尔遮罩与法线，一次预计算快速导出全平台多变体图标。"""

    def __init__(self) -> None:
        self.left_m = rasterize_glyph_mask(LEFT_NOTE_D, MASTER_SIZE)
        self.right_m = rasterize_glyph_mask(RIGHT_BEAM_NOTE_D, MASTER_SIZE)
        self.l_sdf, self.l_nx, self.l_ny, self.l_nz = build_liquid_pillow_normals(self.left_m, blur_r=26.0, slope_gain=18.0)
        self.r_sdf, self.r_nx, self.r_ny, self.r_nz = build_liquid_pillow_normals(self.right_m, blur_r=28.0, slope_gain=19.0)

    def render_liquid_glass(
        self,
        mode: str = "dark",
        *,
        squircle: bool = True,
        inset_ratio: float = 0.03125,
    ) -> Image.Image:
        """渲染 V1 · 水银烟晶 1024px 主图标（用于 48px–1024px 大/中尺寸资产）。"""
        is_light = mode == "light"
        canvas = _make_mercury_background(mode, MASTER_SIZE)
        canvas = _shade_liquid_piece(
            canvas, self.right_m, self.r_sdf, self.r_nx, self.r_ny, self.r_nz,
            mode=mode, clear=True,
            tint=(0.14, 0.16, 0.22) if is_light else (0.88, 0.90, 0.95),
            veil=0.18 if is_light else 0.14,
            refract_px=42.0, ca_px=5.5, blur_sigma=2.4,
            shadow_a=0.18 if is_light else 0.45,
            caustic_a=0.12 if is_light else 0.18,
            spec_a=0.95, fresnel_a=0.20 if is_light else 0.42,
            inner_rim_a=0.28 if is_light else 0.38,
        )
        canvas = _shade_liquid_piece(
            canvas, self.left_m, self.l_sdf, self.l_nx, self.l_ny, self.l_nz,
            mode=mode, clear=False,
            tint=(0.075, 0.08, 0.098) if is_light else (0.94, 0.95, 0.98),
            veil=1.0, refract_px=0.0, ca_px=0.0, blur_sigma=0.0,
            shadow_a=0.24 if is_light else 0.48, caustic_a=0.0,
            spec_a=0.68, fresnel_a=0.22, inner_rim_a=0.22,
        )
        return _apply_finish(canvas, mode, squircle=squircle, inset_ratio=inset_ratio)

    def render_flat_platinum(
        self,
        mode: str = "dark",
        *,
        squircle: bool = True,
        inset_ratio: float = 0.03125,
    ) -> Image.Image:
        """渲染 A · 双阶铂银 1024px 纯平面矢量主图（用于 16px–32px 小尺寸防糊化）。"""
        yy, xx = np.mgrid[0:MASTER_SIZE, 0:MASTER_SIZE].astype(np.float32) / (MASTER_SIZE - 1)
        t_bg = np.clip(xx * 0.38 + yy * 0.62, 0.0, 1.0)[..., None]
        if mode == "light":
            bg = np.array([1.0, 1.0, 1.0], dtype=np.float32) * (1.0 - t_bg) + np.array([0.922, 0.925, 0.941], dtype=np.float32) * t_bg
            left_col = np.array([0.078, 0.082, 0.094], dtype=np.float32)
            right_col = np.array([0.44, 0.455, 0.495], dtype=np.float32)
        elif mode == "tinted":
            bg = np.array([0.24, 0.245, 0.26], dtype=np.float32) * (1.0 - t_bg) + np.array([0.09, 0.092, 0.105], dtype=np.float32) * t_bg
            left_col = np.array([1.0, 1.0, 1.0], dtype=np.float32)
            right_col = np.array([0.74, 0.76, 0.80], dtype=np.float32)
        else:
            bg = np.array([0.106, 0.106, 0.122], dtype=np.float32) * (1.0 - t_bg) + np.array([0.027, 0.027, 0.035], dtype=np.float32) * t_bg
            left_col = np.array([0.96, 0.965, 0.98], dtype=np.float32)
            right_col = np.array([0.61, 0.63, 0.675], dtype=np.float32)

        ra = self.right_m[..., None]
        la = self.left_m[..., None]
        out = bg * (1.0 - ra) + right_col * ra
        out = out * (1.0 - la) + left_col * la
        return _apply_finish(np.clip(out, 0.0, 1.0), mode, squircle=squircle, inset_ratio=inset_ratio)
