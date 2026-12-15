"""Coda-Omni 全平台高清应用图标生成器：输出透明 Squircle 主图标及 Apple、Android、Windows、Linux、Web、轻应用资产。"""

from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
MASTER_SIZE = 1024
SS_SIZE = 2048  # 2x 超采样，保证弧线与音符边缘零锯齿

# 原创主配色方案（极光珊瑚紫 / 玄墨深空 / 翡翠湖光 / 经典单色）
PALETTES = {
    "aurora": {
        "bg_top": (25, 22, 43),
        "bg_bot": (11, 12, 20),
        "glows": [
            ((0.24, 0.22), 0.56, (255, 59, 107, 238)),
            ((0.82, 0.76), 0.62, (109, 40, 217, 232)),
            ((0.84, 0.18), 0.44, (56, 189, 248, 150)),
        ],
        "note_top": (255, 255, 255),
        "note_bot": (220, 228, 255),
        "rim_alpha": 148,
        "tinted": False,
    },
    "dark": {
        "bg_top": (16, 18, 28),
        "bg_bot": (7, 8, 13),
        "glows": [
            ((0.26, 0.24), 0.52, (252, 60, 104, 155)),
            ((0.80, 0.78), 0.56, (124, 58, 237, 145)),
            ((0.80, 0.22), 0.36, (56, 189, 248, 92)),
        ],
        "note_top": (255, 115, 148),
        "note_bot": (196, 181, 253),
        "rim_alpha": 120,
        "tinted": False,
    },
    "jade": {
        "bg_top": (12, 54, 48),
        "bg_bot": (8, 24, 28),
        "glows": [
            ((0.26, 0.22), 0.58, (16, 185, 129, 228)),
            ((0.80, 0.76), 0.58, (14, 116, 144, 218)),
            ((0.82, 0.20), 0.44, (110, 231, 183, 135)),
        ],
        "note_top": (255, 255, 255),
        "note_bot": (209, 250, 229),
        "rim_alpha": 140,
        "tinted": False,
    },
    "ink": {
        "bg_top": (24, 27, 36),
        "bg_bot": (10, 11, 16),
        "glows": [
            ((0.26, 0.24), 0.52, (99, 102, 241, 140)),
            ((0.78, 0.76), 0.52, (71, 85, 105, 140)),
        ],
        "note_top": (248, 250, 252),
        "note_bot": (203, 213, 225),
        "rim_alpha": 128,
        "tinted": False,
    },
    "tinted": {
        "bg_top": (92, 92, 96),
        "bg_bot": (18, 18, 20),
        "glows": [],
        "note_top": (255, 255, 255),
        "note_bot": (214, 214, 218),
        "rim_alpha": 100,
        "tinted": True,
    },
}


def lerp_color(c0: tuple[int, ...], c1: tuple[int, ...], t: float) -> tuple[int, ...]:
    k = max(0.0, min(1.0, t))
    return tuple(round(c0[i] + (c1[i] - c0[i]) * k) for i in range(len(c0)))


def cubic_bezier(p0: tuple[float, float], p1: tuple[float, float], p2: tuple[float, float], p3: tuple[float, float], steps: int = 28) -> list[tuple[float, float]]:
    pts = []
    for i in range(1, steps + 1):
        t = i / steps
        u = 1.0 - t
        x = u**3 * p0[0] + 3 * u**2 * t * p1[0] + 3 * u * t**2 * p2[0] + t**3 * p3[0]
        y = u**3 * p0[1] + 3 * u**2 * t * p1[1] + 3 * u * t**2 * p2[1] + t**3 * p3[1]
        pts.append((x, y))
    return pts


def build_squircle_polygon(size: int, margin_ratio: float = 0.03125, steps: int = 360) -> list[tuple[float, float]]:
    """构造 Apple 超椭圆（Lamé n=4.6）轮廓多边形，使图标圆角过渡柔顺自然。"""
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


def build_beamed_note_polygon(size: int) -> list[tuple[float, float]]:
    """按 256x256 黄金比例几何路径采样液态流体双连音符顶点。"""
    scale = size / 256.0
    cur = (168.0, 75.5)
    raw_pts = [cur]
    commands = [
        ("C", (168.0, 71.2), (164.1, 68.0), (159.9, 68.8)),
        ("L", (108.5, 79.2)),
        ("C", (104.7, 80.0), (102.0, 83.3), (102.0, 87.2)),
        ("L", (102.0, 153.4)),
        ("C", (98.3, 151.1), (93.6, 150.1), (88.6, 150.8)),
        ("C", (77.7, 152.3), (69.9, 161.2), (71.2, 170.7)),
        ("C", (72.5, 180.2), (82.4, 186.6), (93.3, 185.1)),
        ("C", (103.5, 183.7), (111.5, 175.9), (111.5, 166.8)),
        ("L", (111.5, 100.8)),
        ("L", (158.5, 91.3)),
        ("L", (158.5, 141.4)),
        ("C", (154.8, 139.1), (150.1, 138.1), (145.1, 138.8)),
        ("C", (134.2, 140.3), (126.4, 149.2), (127.7, 158.7)),
        ("C", (129.0, 168.2), (138.9, 174.6), (149.8, 173.1)),
        ("C", (160.0, 171.7), (168.0, 163.9), (168.0, 154.8)),
        ("L", (168.0, 75.5)),
    ]
    for cmd in commands:
        if cmd[0] == "L":
            cur = cmd[1]
            raw_pts.append(cur)
        else:
            _, p1, p2, p3 = cmd
            raw_pts.extend(cubic_bezier(cur, p1, p2, p3, steps=32))
            cur = p3
    return [(x * scale, y * scale) for x, y in raw_pts]


def render_vertical_gradient(w: int, h: int, top: tuple[int, ...], bot: tuple[int, ...]) -> Image.Image:
    strip = Image.new("RGBA", (1, h))
    px = strip.load()
    for y in range(h):
        c = lerp_color(top, bot, y / max(1, h - 1))
        px[0, y] = c if len(c) == 4 else c + (255,)
    return strip.resize((w, h), Image.Resampling.BILINEAR)


def render_icon(palette_name: str = "aurora", size: int = MASTER_SIZE, squircle: bool = True, inset_ratio: float = 0.03125) -> Image.Image:
    """在 2048px 超采样画布上渲染高精度 Coda-Omni 图标并缩放输出。"""
    pal = PALETTES[palette_name]
    s = SS_SIZE if size <= MASTER_SIZE else size

    canvas = render_vertical_gradient(s, s, pal["bg_top"], pal["bg_bot"])

    # 1. 多层封面流光环境极光
    if pal["glows"]:
        glow_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
        gd = ImageDraw.Draw(glow_layer)
        for (fx, fy), fr, rgba in pal["glows"]:
            cx, cy, r = fx * s, fy * s, fr * s * 0.68
            gd.ellipse((cx - r, cy - r, cx + r, cy + r), fill=rgba)
        glow_layer = glow_layer.filter(ImageFilter.GaussianBlur(radius=s * 0.22))
        canvas = Image.alpha_composite(canvas, glow_layer)

    # 2. 顶部液态玻璃漫反射微高光
    sheen = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    sd.ellipse((s * 0.04, -s * 0.14, s * 0.96, s * 0.36), fill=(255, 255, 255, 42 if not pal["tinted"] else 28))
    sheen = sheen.filter(ImageFilter.GaussianBlur(radius=s * 0.08))
    canvas = Image.alpha_composite(canvas, sheen)

    # 3. 中央悬浮玻璃声场唱片双环
    cx = cy = s * 0.5
    outer_r = s * (82.0 / 256.0)
    inner_r = s * (64.0 / 256.0)
    disc_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    dd = ImageDraw.Draw(disc_layer)
    dd.ellipse(
        (cx - outer_r, cy - outer_r, cx + outer_r, cy + outer_r),
        fill=(255, 255, 255, 26),
        outline=(255, 255, 255, 118 if not pal["tinted"] else 86),
        width=max(2, round(s * 0.0082)),
    )
    dd.ellipse(
        (cx - inner_r, cy - inner_r, cx + inner_r, cy + inner_r),
        outline=(255, 255, 255, 38),
        width=max(1, round(s * 0.0045)),
    )
    canvas = Image.alpha_composite(canvas, disc_layer)

    # 4. 双连音符柔光阴影 + 冷白渐变实体填充
    note_pts = build_beamed_note_polygon(s)
    shadow = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    sh_draw = ImageDraw.Draw(shadow)
    offset_pts = [(x, y + s * 0.032) for x, y in note_pts]
    sh_draw.polygon(offset_pts, fill=(9, 7, 20, 130))
    shadow = shadow.filter(ImageFilter.GaussianBlur(radius=s * 0.034))
    canvas = Image.alpha_composite(canvas, shadow)

    note_grad = render_vertical_gradient(s, s, pal["note_top"], pal["note_bot"])
    note_mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(note_mask).polygon(note_pts, fill=255)
    note_layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    note_layer.paste(note_grad, (0, 0), note_mask)
    canvas = Image.alpha_composite(canvas, note_layer)

    # 5. 超级椭圆（Squircle）裁剪及平滑内倒角玻璃高光描边（使用双重 mask 差集消除多边形描边断点）
    if squircle:
        sq_pts = build_squircle_polygon(s, margin_ratio=inset_ratio, steps=720)
        sq_mask = Image.new("L", (s, s), 0)
        ImageDraw.Draw(sq_mask).polygon(sq_pts, fill=255)

        rim_inset = inset_ratio + 0.0046
        inner_pts = build_squircle_polygon(s, margin_ratio=rim_inset, steps=720)
        inner_mask = Image.new("L", (s, s), 0)
        ImageDraw.Draw(inner_mask).polygon(inner_pts, fill=255)
        rim_ring_mask = ImageChops.subtract(sq_mask, inner_mask)

        # 边框对角高光渐变（左上通透亮白 -> 中段淡冰蓝 -> 右下柔和白）
        rim_grad = render_vertical_gradient(
            s,
            s,
            (255, 255, 255, pal["rim_alpha"]),
            (215, 224, 255, round(pal["rim_alpha"] * 0.55)),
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

    # iOS + macOS 主图标集（含浅色 / 深色 / 着色三套 1024 + macOS 标准多倍率尺寸）
    app_icon_dir = xcassets / "AppIcon.appiconset"
    app_icon_dir.mkdir(parents=True, exist_ok=True)
    full_aurora = render_icon("aurora", MASTER_SIZE, squircle=False)
    full_dark = render_icon("dark", MASTER_SIZE, squircle=False)
    full_tinted = render_icon("tinted", MASTER_SIZE, squircle=False)
    squircle_aurora = render_icon("aurora", MASTER_SIZE, squircle=True)

    full_aurora.convert("RGB").save(app_icon_dir / "icon-1024.png", optimize=True)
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
            squircle_aurora.resize((px, px), Image.Resampling.LANCZOS).save(app_icon_dir / fname, optimize=True)
            images.append({"filename": fname, "idiom": "mac", "scale": f"{scale}x", "size": f"{pt}x{pt}"})
    write_json(app_icon_dir / "Contents.json", {"images": images, "info": {"author": "xcode", "version": 1}})

    # watchOS 独立图标集
    watch_dir = xcassets / "WatchAppIcon.appiconset"
    watch_dir.mkdir(parents=True, exist_ok=True)
    full_aurora.convert("RGB").save(watch_dir / "icon-1024.png", optimize=True)
    write_json(
        watch_dir / "Contents.json",
        {
            "images": [{"filename": "icon-1024.png", "idiom": "universal", "platform": "watchos", "size": "1024x1024"}],
            "info": {"author": "xcode", "version": 1},
        },
    )

    # 备用主题图标（Jade / Ink）
    for set_name, pal in (("AppIconJade", "jade"), ("AppIconInk", "ink")):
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

        # 生成标准圆形裁剪 ic_launcher_round.png
        circle_mask = Image.new("L", (px, px), 0)
        pad = max(1, round(px * 0.04))
        ImageDraw.Draw(circle_mask).ellipse((pad, pad, px - pad, px - pad), fill=255)
        round_img = Image.new("RGBA", (px, px), (0, 0, 0, 0))
        round_img.paste(square_master.resize((px, px), Image.Resampling.LANCZOS), (0, 0), circle_mask)
        round_img.save(d_dir / "ic_launcher_round.png", optimize=True)


def export_all() -> None:
    squircle_master = render_icon("aurora", MASTER_SIZE, squircle=True, inset_ratio=0.03125)
    square_master = render_icon("aurora", MASTER_SIZE, squircle=False)
    squircle_tight = render_icon("aurora", MASTER_SIZE, squircle=True, inset_ratio=0.04)

    # 1. 文档与 README 图标
    docs_img = ROOT / "docs" / "images"
    docs_img.mkdir(parents=True, exist_ok=True)
    squircle_master.save(docs_img / "logo-squircle.png", optimize=True)
    square_master.convert("RGB").save(docs_img / "coda-omni-icon.png", optimize=True)

    # 2. Web / PWA 图标
    web_pub = ROOT / "clients" / "web" / "public"
    web_pub.mkdir(parents=True, exist_ok=True)
    square_master.convert("RGB").resize((180, 180), Image.Resampling.LANCZOS).save(web_pub / "apple-touch-icon.png", optimize=True)
    squircle_master.resize((192, 192), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-192.png", optimize=True)
    squircle_master.resize((512, 512), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-512.png", optimize=True)
    square_master.convert("RGB").resize((512, 512), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-maskable.png", optimize=True)

    # 3. Apple 全端 Assets.xcassets
    export_apple_assets()

    # 4. Android & Wear OS mipmaps
    export_android_mipmaps(ROOT / "clients" / "android" / "app" / "src" / "main" / "res", square_master, squircle_tight)
    export_android_mipmaps(ROOT / "clients" / "android" / "wear" / "src" / "main" / "res", square_master, squircle_tight)

    # 5. Windows 多尺寸 ICO
    win_ico = ROOT / "clients" / "windows" / "CodaOmni.Windows" / "Assets" / "app.ico"
    win_ico.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.save(
        win_ico,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    # 6. Linux 桌面图标
    linux_png = ROOT / "clients" / "linux" / "assets" / "coda-omni.png"
    linux_png.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.resize((256, 256), Image.Resampling.LANCZOS).save(linux_png, optimize=True)

    # 7. 快应用 & 鸿蒙元服务图标
    qa_logo = ROOT / "miniapps" / "quickapp" / "src" / "common" / "logo.png"
    qa_logo.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.resize((192, 192), Image.Resampling.LANCZOS).save(qa_logo, optimize=True)

    hm_app = ROOT / "miniapps" / "harmonyos-atomic" / "AppScope" / "resources" / "base" / "media" / "app_icon.png"
    hm_start = ROOT / "miniapps" / "harmonyos-atomic" / "entry" / "src" / "main" / "resources" / "base" / "media" / "startIcon.png"
    hm_app.parent.mkdir(parents=True, exist_ok=True)
    hm_start.parent.mkdir(parents=True, exist_ok=True)
    squircle_tight.resize((256, 256), Image.Resampling.LANCZOS).save(hm_app, optimize=True)
    squircle_tight.resize((256, 256), Image.Resampling.LANCZOS).save(hm_start, optimize=True)

    print("[OK] 已生成 Coda-Omni 全平台高清应用图标与 docs/images/logo-squircle.png。")


def main() -> None:
    parser = argparse.ArgumentParser(description="生成 Coda-Omni 全平台应用图标资产")
    parser.add_argument("--palette", choices=list(PALETTES.keys()), default="aurora")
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
