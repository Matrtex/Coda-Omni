"""Coda-Omni 全平台高清应用图标生成器：支持灵动韵律版（流体渐细 C 弧 + 跃动五阶音波 + 绯红点睛）与极简曜石版。"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
MASTER_SIZE = 1024
SS_SIZE = 2048  # 2x 超采样，保证流体弧线零锯齿

# 极简高级单色 + 克制点睛配色（绝无五颜六色渐变）
PALETTES = {
    "lively": {
        "bg_top": (250, 250, 252),
        "bg_bot": (235, 236, 241),
        "arc_top": (24, 25, 31),
        "arc_bot": (54, 56, 66),
        "wave_main": (24, 25, 31),
        "accent_dot": (250, 45, 72),
        "subtle_ring": (24, 25, 31, 18),
        "rim_alpha": 168,
        "shadow_rgba": (16, 18, 28, 36),
    },
    "dark": {
        "bg_top": (28, 29, 35),
        "bg_bot": (13, 14, 18),
        "arc_top": (252, 252, 254),
        "arc_bot": (198, 202, 212),
        "wave_main": (246, 247, 251),
        "accent_dot": (255, 56, 84),
        "subtle_ring": (255, 255, 255, 22),
        "rim_alpha": 82,
        "shadow_rgba": (0, 0, 0, 148),
    },
    "obsidian": {
        "bg_top": (30, 31, 36),
        "bg_bot": (14, 15, 18),
        "arc_top": (252, 252, 254),
        "arc_bot": (212, 214, 222),
        "wave_main": (245, 246, 250),
        "accent_dot": (245, 246, 250),
        "subtle_ring": (255, 255, 255, 24),
        "rim_alpha": 82,
        "shadow_rgba": (0, 0, 0, 136),
    },
    "tinted": {
        "bg_top": (84, 84, 88),
        "bg_bot": (20, 20, 22),
        "arc_top": (255, 255, 255),
        "arc_bot": (222, 222, 226),
        "wave_main": (255, 255, 255),
        "accent_dot": (255, 255, 255),
        "subtle_ring": (255, 255, 255, 24),
        "rim_alpha": 80,
        "shadow_rgba": (0, 0, 0, 100),
    },
}


def lerp_color(c0: tuple[int, ...], c1: tuple[int, ...], t: float) -> tuple[int, ...]:
    k = max(0.0, min(1.0, t))
    return tuple(round(c0[i] + (c1[i] - c0[i]) * k) for i in range(len(c0)))


def build_squircle_polygon(size: int, margin_ratio: float = 0.03125, steps: int = 360) -> list[tuple[float, float]]:
    """构造 Apple 超椭圆（Lamé n=4.6）轮廓多边形。"""
    cx = cy = size / 2.0
    radius = size * (0.5 - margin_ratio)
    exponent = 2.0 / 4.6
    pts = []
    for i in range(steps):
        theta = (2.0 * math.pi * i) / steps
        cos_t = math.cos(theta)
        sin_t = math.sin(theta)
        x = cx + math.copysign(abs(cos_t) ** exponent, cos_t) * radius
        y = cy + math.copysign(abs(sin_t) ** exponent, sin_t) * radius
        pts.append((x, y))
    return pts


def render_vertical_gradient(w: int, h: int, top: tuple[int, ...], bot: tuple[int, ...]) -> Image.Image:
    strip = Image.new("RGBA", (1, h))
    px = strip.load()
    for y in range(h):
        c = lerp_color(top, bot, y / max(1, h - 1))
        px[0, y] = c if len(c) == 4 else c + (255,)
    return strip.resize((w, h), Image.Resampling.BILINEAR)


def draw_tapered_arc_mask(
    size: int,
    cx: float,
    cy: float,
    radius: float,
    min_thick: float,
    max_thick: float,
    start_deg: float,
    end_deg: float,
    steps: int = 420,
) -> Image.Image:
    """绘制笔锋粗细渐变的灵动开放 C 弧（左侧饱满、两端灵巧收窄圆润）。"""
    mask = Image.new("L", (size, size), 0)
    draw = ImageDraw.Draw(mask)
    outer_pts = []
    inner_pts = []

    for i in range(steps + 1):
        u = i / steps
        deg = start_deg + (end_deg - start_deg) * u
        rad = math.radians(deg)
        # 用正弦包络产生中段饱满、两端轻盈收细的灵动韵律感
        weight = math.sin(math.pi * u) ** 0.72
        half_t = (min_thick + (max_thick - min_thick) * weight) / 2.0
        outer_pts.append((cx + math.cos(rad) * (radius + half_t), cy + math.sin(rad) * (radius + half_t)))
        inner_pts.append((cx + math.cos(rad) * (radius - half_t), cy + math.sin(rad) * (radius - half_t)))

    draw.polygon(outer_pts + list(reversed(inner_pts)), fill=255)
    cap_r = min_thick / 2.0
    for deg in (start_deg, end_deg):
        rad = math.radians(deg)
        ex = cx + math.cos(rad) * radius
        ey = cy + math.sin(rad) * radius
        draw.ellipse((ex - cap_r, ey - cap_r, ex + cap_r, ey + cap_r), fill=255)

    return mask


def draw_slanted_pill(
    mask: Image.Image,
    cx: float,
    cy: float,
    width: float,
    height: float,
    tilt_deg: float = -10.0,
) -> None:
    """绘制带有轻盈微倾角的圆头音波柱，赋予图形律动向前感。"""
    draw = ImageDraw.Draw(mask)
    rad = math.radians(tilt_deg)
    ux, uy = math.sin(rad), math.cos(rad)
    half_len = max(0.0, (height - width) / 2.0)
    r = width / 2.0
    p1 = (cx - ux * half_len, cy - uy * half_len)
    p2 = (cx + ux * half_len, cy + uy * half_len)

    nx, ny = math.cos(rad) * r, -math.sin(rad) * r
    poly = [
        (p1[0] - nx, p1[1] - ny),
        (p1[0] + nx, p1[1] + ny),
        (p2[0] + nx, p2[1] + ny),
        (p2[0] - nx, p2[1] - ny),
    ]
    draw.polygon(poly, fill=255)
    draw.ellipse((p1[0] - r, p1[1] - r, p1[0] + r, p1[1] + r), fill=255)
    draw.ellipse((p2[0] - r, p2[1] - r, p2[0] + r, p2[1] + r), fill=255)


def render_icon(
    palette_name: str = "lively",
    size: int = MASTER_SIZE,
    squircle: bool = True,
    inset_ratio: float = 0.03125,
) -> Image.Image:
    """在 2048px 超采样画布上渲染灵动韵律版 Coda-Omni 图标。"""
    pal = PALETTES[palette_name]
    s = SS_SIZE if size <= MASTER_SIZE else size
    cx = cy = s * 0.5

    # 1. 纯净单色微纵深陶瓷/曜石底板
    canvas = render_vertical_gradient(s, s, pal["bg_top"], pal["bg_bot"])

    # 2. 顶部极细腻漫反射光泽
    sheen = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    sd.ellipse((s * 0.12, -s * 0.18, s * 0.88, s * 0.24), fill=(255, 255, 255, 42))
    sheen = sheen.filter(ImageFilter.GaussianBlur(radius=s * 0.06))
    canvas = Image.alpha_composite(canvas, sheen)

    # 3. 轻盈外层呼应微弧（声波外扩感）
    echo_mask = draw_tapered_arc_mask(
        s, cx, cy, radius=s * 0.365, min_thick=s * 0.008, max_thick=s * 0.016, start_deg=62.0, end_deg=298.0
    )
    echo_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    echo_fill = Image.new("RGBA", (s, s), pal["subtle_ring"])
    echo_layer.paste(echo_fill, (0, 0), echo_mask)
    canvas = Image.alpha_composite(canvas, echo_layer)

    # 4. 主灵动图形：变粗细流体 C 弧 + 4 阶微倾跃动音浪 + 右上开口跃动绯红音点
    c_mask = draw_tapered_arc_mask(
        s, cx - s * 0.012, cy, radius=s * 0.282, min_thick=s * 0.034, max_thick=s * 0.072, start_deg=42.0, end_deg=312.0
    )

    wave_mask = Image.new("L", (s, s), 0)
    bar_specs = [
        (-0.115, 0.025, 0.036, 0.145),
        (-0.042, -0.028, 0.038, 0.275),
        (0.032, 0.018, 0.038, 0.205),
        (0.105, -0.016, 0.034, 0.125),
    ]
    for dx, dy, bw, bh in bar_specs:
        draw_slanted_pill(wave_mask, cx + s * dx, cy + s * dy, s * bw, s * bh, tilt_deg=-11.0)

    main_mask = ImageChops.lighter(c_mask, wave_mask)

    # 右侧开放口的一颗跃动音点（打破对称沉闷，注入瞬间生命力）
    dot_mask = Image.new("L", (s, s), 0)
    dot_x = cx + s * 0.228
    dot_y = cy - s * 0.045
    dot_r = s * 0.042
    ImageDraw.Draw(dot_mask).ellipse((dot_x - dot_r, dot_y - dot_r, dot_x + dot_r, dot_y + dot_r), fill=255)

    all_mask = ImageChops.lighter(main_mask, dot_mask)

    # 柔和悬浮投影
    shadow_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    shadow_fill = Image.new("RGBA", (s, s), pal["shadow_rgba"])
    shifted = ImageChops.offset(all_mask, 0, round(s * 0.018))
    shadow_layer.paste(shadow_fill, (0, 0), shifted)
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(radius=s * 0.022))
    canvas = Image.alpha_composite(canvas, shadow_layer)

    # 合成主弧 + 跃动音波
    arc_grad = render_vertical_gradient(s, s, pal["arc_top"], pal["arc_bot"])
    main_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    main_layer.paste(arc_grad, (0, 0), main_mask)
    canvas = Image.alpha_composite(canvas, main_layer)

    # 合成绯红点睛音点
    dot_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    dot_fill = Image.new("RGBA", (s, s), pal["accent_dot"] + (255,))
    dot_layer.paste(dot_fill, (0, 0), dot_mask)
    canvas = Image.alpha_composite(canvas, dot_layer)

    # 5. 超椭圆裁剪与细腻微高光内描边
    if squircle:
        sq_pts = build_squircle_polygon(s, margin_ratio=inset_ratio, steps=720)
        sq_mask = Image.new("L", (s, s), 0)
        ImageDraw.Draw(sq_mask).polygon(sq_pts, fill=255)

        rim_inset = inset_ratio + 0.0040
        inner_pts = build_squircle_polygon(s, margin_ratio=rim_inset, steps=720)
        inner_mask = Image.new("L", (s, s), 0)
        ImageDraw.Draw(inner_mask).polygon(inner_pts, fill=255)
        rim_ring_mask = ImageChops.subtract(sq_mask, inner_mask)

        rim_grad = render_vertical_gradient(
            s,
            s,
            (255, 255, 255, pal["rim_alpha"]),
            (255, 255, 255, round(pal["rim_alpha"] * 0.35)),
        )
        rim_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        rim_layer.paste(rim_grad, (0, 0), rim_ring_mask)
        canvas = Image.alpha_composite(canvas, rim_layer)

        out = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        out.paste(canvas, (0, 0), sq_mask)
        canvas = out

    if s != size:
        canvas = canvas.resize((size, size), Image.Resampling.LANCZOS)
    return canvas


def write_json(path: Path, data: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def export_apple_assets() -> None:
    xcassets = ROOT / "apple" / "Resources" / "Assets.xcassets"
    write_json(xcassets / "Contents.json", {"info": {"author": "xcode", "version": 1}})

    app_icon_dir = xcassets / "AppIcon.appiconset"
    app_icon_dir.mkdir(parents=True, exist_ok=True)
    full_main = render_icon("lively", MASTER_SIZE, squircle=False)
    full_dark = render_icon("dark", MASTER_SIZE, squircle=False)
    full_tinted = render_icon("tinted", MASTER_SIZE, squircle=False)
    squircle_main = render_icon("lively", MASTER_SIZE, squircle=True)

    full_main.convert("RGB").save(app_icon_dir / "icon-1024.png", optimize=True)
    full_dark.convert("RGB").save(app_icon_dir / "icon-dark.png", optimize=True)
    full_tinted.convert("RGB").save(app_icon_dir / "icon-tinted.png", optimize=True)

    images: list[dict] = [
        {"filename": "icon-1024.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"},
        {
            "appearances": [{"appearance": "luminosity", "value": "dark"}],
            "filename": "icon-dark.png",
            "idiom": "universal",
            "platform": "ios",
            "size": "1024x1024",
        },
        {
            "appearances": [{"appearance": "luminosity", "value": "tinted"}],
            "filename": "icon-tinted.png",
            "idiom": "universal",
            "platform": "ios",
            "size": "1024x1024",
        },
    ]
    for pt in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            px = pt * scale
            fname = f"mac-icon-{pt}@{scale}x.png"
            squircle_main.resize((px, px), Image.Resampling.LANCZOS).save(app_icon_dir / fname, optimize=True)
            images.append({"filename": fname, "idiom": "mac", "scale": f"{scale}x", "size": f"{pt}x{pt}"})
    write_json(app_icon_dir / "Contents.json", {"images": images, "info": {"author": "xcode", "version": 1}})

    watch_dir = xcassets / "WatchAppIcon.appiconset"
    watch_dir.mkdir(parents=True, exist_ok=True)
    full_dark.convert("RGB").save(watch_dir / "icon-1024.png", optimize=True)
    write_json(
        watch_dir / "Contents.json",
        {
            "images": [{"filename": "icon-1024.png", "idiom": "universal", "platform": "watchos", "size": "1024x1024"}],
            "info": {"author": "xcode", "version": 1},
        },
    )

    for set_name, pal in (("AppIconJade", "dark"), ("AppIconInk", "obsidian")):
        alt_dir = xcassets / f"{set_name}.appiconset"
        alt_dir.mkdir(parents=True, exist_ok=True)
        render_icon(pal, MASTER_SIZE, squircle=False).convert("RGB").save(alt_dir / "icon-1024.png", optimize=True)
        write_json(
            alt_dir / "Contents.json",
            {
                "images": [{"filename": "icon-1024.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}],
                "info": {"author": "xcode", "version": 1},
            },
        )


def export_android_mipmaps(res_dir: Path, square_master: Image.Image, squircle_master: Image.Image) -> None:
    densities = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}
    for density, px in densities.items():
        d_dir = res_dir / f"mipmap-{density}"
        d_dir.mkdir(parents=True, exist_ok=True)
        squircle_master.resize((px, px), Image.Resampling.LANCZOS).save(d_dir / "ic_launcher.png", optimize=True)

        circle_mask = Image.new("L", (px, px), 0)
        pad = max(1, round(px * 0.04))
        ImageDraw.Draw(circle_mask).ellipse((pad, pad, px - pad, px - pad), fill=255)
        round_img = Image.new("RGBA", (px, px), (0, 0, 0, 0))
        round_img.paste(square_master.resize((px, px), Image.Resampling.LANCZOS), (0, 0), circle_mask)
        round_img.save(d_dir / "ic_launcher_round.png", optimize=True)


def export_all() -> None:
    squircle_master = render_icon("lively", MASTER_SIZE, squircle=True, inset_ratio=0.03125)
    square_master = render_icon("lively", MASTER_SIZE, squircle=False)
    squircle_tight = render_icon("lively", MASTER_SIZE, squircle=True, inset_ratio=0.04)
    squircle_dark = render_icon("dark", MASTER_SIZE, squircle=True, inset_ratio=0.03125)

    docs_img = ROOT / "docs" / "images"
    docs_img.mkdir(parents=True, exist_ok=True)
    squircle_master.save(docs_img / "logo-squircle.png", optimize=True)
    squircle_dark.save(docs_img / "logo-squircle-dark.png", optimize=True)
    square_master.convert("RGB").save(docs_img / "coda-omni-icon.png", optimize=True)

    web_pub = ROOT / "clients" / "web" / "public"
    web_pub.mkdir(parents=True, exist_ok=True)
    square_master.convert("RGB").resize((180, 180), Image.Resampling.LANCZOS).save(web_pub / "apple-touch-icon.png", optimize=True)
    squircle_master.resize((192, 192), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-192.png", optimize=True)
    squircle_master.resize((512, 512), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-512.png", optimize=True)
    square_master.convert("RGB").resize((512, 512), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-maskable.png", optimize=True)

    export_apple_assets()

    export_android_mipmaps(ROOT / "clients" / "android" / "app" / "src" / "main" / "res", square_master, squircle_tight)
    export_android_mipmaps(ROOT / "clients" / "android" / "wear" / "src" / "main" / "res", square_master, squircle_tight)

    win_ico = ROOT / "clients" / "windows" / "CodaOmni.Windows" / "Assets" / "app.ico"
    win_ico.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.save(
        win_ico,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    linux_png = ROOT / "clients" / "linux" / "assets" / "coda-omni.png"
    linux_png.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.resize((256, 256), Image.Resampling.LANCZOS).save(linux_png, optimize=True)

    qa_logo = ROOT / "miniapps" / "quickapp" / "src" / "common" / "logo.png"
    qa_logo.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.resize((192, 192), Image.Resampling.LANCZOS).save(qa_logo, optimize=True)

    hm_app = ROOT / "miniapps" / "harmonyos-atomic" / "AppScope" / "resources" / "base" / "media" / "app_icon.png"
    hm_start = ROOT / "miniapps" / "harmonyos-atomic" / "entry" / "src" / "main" / "resources" / "base" / "media" / "startIcon.png"
    hm_app.parent.mkdir(parents=True, exist_ok=True)
    hm_start.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.resize((256, 256), Image.Resampling.LANCZOS).save(hm_app, optimize=True)
    squircle_tight.resize((256, 256), Image.Resampling.LANCZOS).save(hm_start, optimize=True)

    print("[OK] 已生成灵动韵律版（浅瓷白主版 + 暗曜石深色版）全平台应用图标资产。")


def main() -> None:
    parser = argparse.ArgumentParser(description="生成 Coda-Omni 全平台应用图标资产")
    parser.add_argument("--palette", choices=list(PALETTES.keys()), default="lively")
    parser.add_argument("--out", type=Path, help="仅导出单个指定路径（缺省生成全平台资产）")
    args = parser.parse_args()
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        render_icon(args.palette, MASTER_SIZE, squircle=True).save(args.out, optimize=True)
        print(f"[OK] 已生成单图标: {args.out}")
        return
    export_all()


if __name__ == "__main__":
    main()
