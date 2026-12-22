"""Coda-Omni 02 破界飞跃双音图标渲染器：iOS 简洁纯色填充几何图形 + 播放大屏同源细腻胶片颗粒噪点质感。"""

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


def build_film_grain_field(size: int, seed: int = 0x5A17C93D) -> np.ndarray:
    """生成与正在播放大屏 FilmGrainHelper 同源的确定性双采样三角分布光学微颗粒场（-1..1）。"""
    rng = np.random.default_rng(seed)
    # 512px 颗粒粒度上采样至 1024px，确保缩放到 64-256px 应用图标后颗粒细腻可见而不糊成灰雾
    base = size // 2
    r1 = rng.random((base, base), dtype=np.float32)
    r2 = rng.random((base, base), dtype=np.float32)
    tri = (r1 + r2) - 1.0  # -1..1 三角分布
    fine = (rng.random((size, size), dtype=np.float32) + rng.random((size, size), dtype=np.float32)) - 1.0
    up = cv2.resize(tri, (size, size), interpolation=cv2.INTER_NEAREST)
    return (up * 0.68 + fine * 0.32).astype(np.float32)


def _apply_finish(
    canvas: np.ndarray,
    mode: str,
    squircle: bool,
    inset_ratio: float,
    grain_field: np.ndarray,
    grain_strength: float,
) -> Image.Image:
    sz = canvas.shape[0]
    yy, xx = np.mgrid[0:sz, 0:sz].astype(np.float32) / (sz - 1)
    is_light = mode == "light"

    # 极克制 iOS 柔和顶光与银盐细微颗粒质感（零浮夸亮斑、零脏灰雾）
    dome = np.clip(1.0 - ((xx - 0.5) * 1.45) ** 2 - (yy * 1.75) ** 2, 0.0, 1.0)
    out = canvas + dome[..., None] * (0.014 if is_light else 0.032)
    out = np.clip(out + grain_field[..., None] * grain_strength, 0.0, 1.0)

    if not squircle:
        rgb = np.clip(out * 255.0, 0, 255).astype(np.uint8)
        return Image.fromarray(rgb, mode="RGB").convert("RGBA")

    sq_mask, sq_sdf = rasterize_squircle_mask(sz, inset_ratio=inset_ratio)
    edge = np.exp(-((sq_sdf - 1.2) / 1.7) ** 2) * (sq_mask > 0.01)
    if is_light:
        sd = np.clip(xx * 0.45 + yy * 0.65, 0.0, 1.0)
        out -= (edge * sd * 0.05)[..., None]
    else:
        ld = np.clip(1.0 - (xx * 0.65 + yy * 0.75), 0.15, 1.0)
        out += (edge * ld * 0.11)[..., None]
    out = np.clip(out, 0.0, 1.0)
    rgba = np.clip(np.dstack([out * 255.0, sq_mask * 255.0]), 0, 255).astype(np.uint8)
    return Image.fromarray(rgba, mode="RGBA")


class IconMasterCache:
    """缓存 1024px 贝塞尔遮罩与银盐颗粒场，统一渲染全平台 iOS 纯色填充 + 微颗粒噪点主图标。"""

    def __init__(self) -> None:
        self.left_m = rasterize_glyph_mask(LEFT_NOTE_D, MASTER_SIZE)
        self.right_m = rasterize_glyph_mask(RIGHT_BEAM_NOTE_D, MASTER_SIZE)
        self.grain_dark = build_film_grain_field(MASTER_SIZE, seed=0x5A17C93D)
        self.grain_light = build_film_grain_field(MASTER_SIZE, seed=0x7E4B219F)

    def _compose_ios_solid_plate(
        self,
        mode: str,
        *,
        squircle: bool,
        inset_ratio: float,
        grain_strength: float,
    ) -> Image.Image:
        yy, xx = np.mgrid[0:MASTER_SIZE, 0:MASTER_SIZE].astype(np.float32) / (MASTER_SIZE - 1)
        t_bg = np.clip(xx * 0.28 + yy * 0.72, 0.0, 1.0)[..., None]
        is_light = mode == "light"

        if is_light:
            bg = (
                np.array([0.976, 0.978, 0.986], dtype=np.float32) * (1.0 - t_bg)
                + np.array([0.924, 0.928, 0.942], dtype=np.float32) * t_bg
            )
            left_col = np.array([0.082, 0.086, 0.102], dtype=np.float32)
            right_col = np.array([0.415, 0.430, 0.470], dtype=np.float32)
            grain = self.grain_light
        elif mode == "tinted":
            bg = (
                np.array([0.165, 0.170, 0.190], dtype=np.float32) * (1.0 - t_bg)
                + np.array([0.095, 0.098, 0.114], dtype=np.float32) * t_bg
            )
            left_col = np.array([0.985, 0.988, 0.996], dtype=np.float32)
            right_col = np.array([0.675, 0.692, 0.735], dtype=np.float32)
            grain = self.grain_dark
        else:
            # 深色 iOS 纯净曜石哑光底板 + 清晰双阶铂银实心双音
            bg = (
                np.array([0.108, 0.110, 0.128], dtype=np.float32) * (1.0 - t_bg)
                + np.array([0.045, 0.046, 0.056], dtype=np.float32) * t_bg
            )
            left_col = np.array([0.968, 0.972, 0.986], dtype=np.float32)
            right_col = np.array([0.620, 0.638, 0.682], dtype=np.float32)
            grain = self.grain_dark

        # 音符下方极轻柔和接触影（仅增强微立体层次，保持 iOS 简洁纯色填充本质）
        combined_glyph = np.clip(self.left_m + self.right_m, 0.0, 1.0)
        soft_sh = cv2.GaussianBlur(
            cv2.warpAffine(combined_glyph, np.float32([[1, 0, 0], [0, 1, 14]]), (MASTER_SIZE, MASTER_SIZE)),
            (0, 0),
            sigmaX=16.0,
        )
        sh_alpha = (soft_sh * (0.085 if is_light else 0.26))[..., None]
        out = bg * (1.0 - sh_alpha)

        ra = self.right_m[..., None]
        la = self.left_m[..., None]
        out = out * (1.0 - ra) + right_col * ra
        out = out * (1.0 - la) + left_col * la

        return _apply_finish(
            np.clip(out, 0.0, 1.0),
            mode,
            squircle=squircle,
            inset_ratio=inset_ratio,
            grain_field=grain,
            grain_strength=grain_strength,
        )

    def render_clean_solid(
        self,
        mode: str = "dark",
        *,
        squircle: bool = True,
        inset_ratio: float = 0.03125,
    ) -> Image.Image:
        """渲染 48px–1024px 主应用图标：iOS 简洁纯色填充 + 细微银盐颗粒质感。"""
        return self._compose_ios_solid_plate(
            mode,
            squircle=squircle,
            inset_ratio=inset_ratio,
            grain_strength=0.026 if mode != "light" else 0.022,
        )

    def render_liquid_glass(
        self,
        mode: str = "dark",
        *,
        squircle: bool = True,
        inset_ratio: float = 0.03125,
    ) -> Image.Image:
        """兼容别名：统一转发至简洁纯色微颗粒主渲染器。"""
        return self.render_clean_solid(mode, squircle=squircle, inset_ratio=inset_ratio)

    def render_flat_platinum(
        self,
        mode: str = "dark",
        *,
        squircle: bool = True,
        inset_ratio: float = 0.03125,
    ) -> Image.Image:
        """渲染 16px–32px 小尺寸应用图标：iOS 简洁纯色填充 + 轻克制颗粒防糊化。"""
        return self._compose_ios_solid_plate(
            mode,
            squircle=squircle,
            inset_ratio=inset_ratio,
            grain_strength=0.015,
        )
