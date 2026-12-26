"""为 Android 手机和桌面窗口截图绘制浅色或深色外框。"""

from __future__ import annotations

import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent


def linear_gradient(w: int, h: int, stops: list[tuple[float, tuple[int, int, int, int]]], horizontal: bool = True) -> Image.Image:
    strip = Image.new("RGBA", (w if horizontal else 1, 1 if horizontal else h))
    px = strip.load()
    length = w if horizontal else h
    for i in range(length):
        t = i / max(1, length - 1)
        c = stops[-1][1]
        for idx in range(len(stops) - 1):
            t0, c0 = stops[idx]
            t1, c1 = stops[idx + 1]
            if t0 <= t <= t1:
                k = (t - t0) / max(1e-6, t1 - t0)
                c = tuple(round(c0[m] + (c1[m] - c0[m]) * k) for m in range(4))
                break
        px[i if horizontal else 0, 0 if horizontal else i] = c
    return strip.resize((w, h), Image.Resampling.BILINEAR)


def get_palette(is_light: bool) -> dict:
    """浅色采用钛银；深色统一深空灰 / 深空黑。"""
    if not is_light:
        return {
            "shadow_1": (8, 10, 14, 140),
            "shadow_2": (8, 10, 14, 68),
            "btn_fill": (122, 128, 138, 255),
            "stops": [
                (0.00, (196, 202, 212, 255)),
                (0.04, (114, 120, 130, 255)),
                (0.20, (142, 148, 158, 255)),
                (0.50, (160, 166, 176, 255)),
                (0.80, (140, 146, 156, 255)),
                (0.96, (110, 116, 126, 255)),
                (1.00, (192, 198, 208, 255)),
            ],
            "outer_hi": (230, 234, 242, 165),
            "inner_edge": (74, 78, 86, 165),
        }
    return {
        "shadow_1": (18, 28, 42, 108),
        "shadow_2": (16, 24, 38, 48),
        "btn_fill": (186, 194, 206, 255),
        "stops": [
            (0.00, (240, 244, 250, 255)),
            (0.04, (194, 202, 212, 255)),
            (0.22, (224, 230, 238, 255)),
            (0.50, (238, 242, 248, 255)),
            (0.78, (218, 224, 232, 255)),
            (0.96, (186, 194, 204, 255)),
            (1.00, (236, 240, 246, 255)),
        ],
        "outer_hi": (255, 255, 255, 210),
        "inner_edge": (132, 140, 152, 155),
    }


def make_base_shell(
    scr_w: int,
    scr_h: int,
    bezel: int,
    frame_thickness: int,
    scr_r: int,
    pad_x: int,
    pad_top: int,
    pad_bot: int,
    pal: dict,
) -> tuple[Image.Image, int, int, int, int, int, int]:
    glass_w, glass_h = scr_w + bezel * 2, scr_h + bezel * 2
    body_w, body_h = glass_w + frame_thickness * 2, glass_h + frame_thickness * 2
    glass_r, body_r = scr_r + bezel, scr_r + bezel + frame_thickness
    w_all, h_all = body_w + pad_x * 2, body_h + pad_top + pad_bot

    canvas = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    bx, by = (w_all - body_w) // 2, pad_top

    shadow = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    sd.rounded_rectangle((bx + 12, by + 24, bx + body_w - 12, by + body_h + 34), radius=body_r, fill=pal["shadow_1"])
    sd.rounded_rectangle((bx - 4, by + 10, bx + body_w + 4, by + body_h + 16), radius=body_r + 4, fill=pal["shadow_2"])
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(radius=30)))

    grad = linear_gradient(body_w, body_h, pal["stops"], horizontal=True)
    mask = Image.new("L", (body_w, body_h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, body_w - 1, body_h - 1), radius=body_r, fill=255)
    body_layer = Image.new("RGBA", (body_w, body_h), (0, 0, 0, 0))
    body_layer.paste(grad, (0, 0), mask)
    canvas.alpha_composite(body_layer, (bx, by))

    rim = ImageDraw.Draw(canvas)
    rim.rounded_rectangle((bx + 2, by + 2, bx + body_w - 3, by + body_h - 3), radius=body_r - 2, outline=pal["outer_hi"], width=3)
    rim.rounded_rectangle(
        (bx + frame_thickness - 2, by + frame_thickness - 2, bx + body_w - frame_thickness + 1, by + body_h - frame_thickness + 1),
        radius=glass_r + 2,
        outline=pal["inner_edge"],
        width=2,
    )
    gx, gy = bx + frame_thickness, by + frame_thickness
    rim.rounded_rectangle((gx, gy, gx + glass_w - 1, gy + glass_h - 1), radius=glass_r, fill=(10, 12, 16, 255))
    return canvas, bx, by, body_w, body_h, gx + bezel, gy + bezel


def wrap_android_phone(src: Path, dst: Path, is_light: bool, target_w: int = 560) -> None:
    """渲染旗舰全面屏 Android 机身（钛银 / 深空黑金属中框 + 极窄四等边 + 居中微孔前摄）。"""
    raw = Image.open(src).convert("RGBA")
    scr_w = 1080
    scr_h = round(scr_w * (raw.height / raw.width))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)
    pal = get_palette(is_light)
    scr_r = 104
    canvas, bx, by, body_w, body_h, sx, sy = make_base_shell(scr_w, scr_h, 22, 16, scr_r, 80, 44, 84, pal)

    draw = ImageDraw.Draw(canvas)
    # 右侧音量与电源实体按键
    draw.rounded_rectangle((bx + body_w - 4, by + 500, bx + body_w + 8, by + 630), radius=4, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx + body_w - 4, by + 680, bx + body_w + 8, by + 900), radius=4, fill=pal["btn_fill"])

    mask = Image.new("L", (scr_w, scr_h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, scr_w - 1, scr_h - 1), radius=scr_r, fill=255)
    canvas.paste(content, (sx, sy), mask)

    # 居中微孔前置摄像头
    cam_cx, cam_cy = sx + scr_w // 2, sy + 54
    draw.ellipse((cam_cx - 18, cam_cy - 18, cam_cx + 18, cam_cy + 18), fill=(8, 10, 14, 255))
    draw.ellipse((cam_cx - 8, cam_cy - 8, cam_cx + 8, cam_cy + 8), fill=(26, 36, 56, 255))
    draw.ellipse((cam_cx - 3, cam_cy - 3, cam_cx + 3, cam_cy + 3), fill=(84, 132, 206, 215))
    draw.rounded_rectangle((sx, sy, sx + scr_w - 1, sy + scr_h - 1), radius=scr_r, outline=(255, 255, 255, 28), width=2)

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def wrap_desktop_window(src: Path, dst: Path, is_light: bool, target_w: int = 1240) -> None:
    """为 桌面截屏增加透明圆角阴影框。"""
    raw = Image.open(src).convert("RGBA")
    win_w = 1520
    win_h = round(win_w * (raw.height / raw.width))
    content = raw.resize((win_w, win_h), Image.Resampling.LANCZOS)
    pad_x, pad_top, pad_bot = 56, 36, 68
    w_all, h_all = win_w + pad_x * 2, win_h + pad_top + pad_bot
    r = 22

    canvas = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    shadow = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    sh_alpha = 115 if is_light else 155
    sd.rounded_rectangle((pad_x + 6, pad_top + 18, pad_x + win_w - 6, pad_top + win_h + 26), radius=r, fill=(8, 10, 16, sh_alpha))
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(radius=28)))

    mask = Image.new("L", (win_w, win_h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, win_w - 1, win_h - 1), radius=r, fill=255)
    canvas.paste(content, (pad_x, pad_top), mask)
    border_col = (255, 255, 255, 110) if is_light else (255, 255, 255, 42)
    ImageDraw.Draw(canvas).rounded_rectangle((pad_x, pad_top, pad_x + win_w - 1, pad_top + win_h - 1), radius=r, outline=border_col, width=2)

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="批量为多平台实机截屏套上双色硬件外壳")
    parser.add_argument("raw_dir", type=Path, help="包含 web-*.png / android-*.png / win-*.png 的目录")
    parser.add_argument("--out-root", type=Path, default=ROOT / "docs" / "images" / "screenshots")
    args = parser.parse_args()

    handlers = (
        ("web", "web-", wrap_desktop_window),
        ("android", "android-", wrap_android_phone),
        ("windows", "win-", wrap_desktop_window),
    )
    for sub, prefix, fn in handlers:
        files = sorted(args.raw_dir.glob(f"{prefix}*.png"))
        if not files:
            continue
        out_dir = args.out_root / sub
        out_dir.mkdir(parents=True, exist_ok=True)
        for src in files:
            is_light = src.name.endswith("-light.png")
            out_name = src.name[len(prefix) :]
            fn(src, out_dir / out_name, is_light=is_light)
            print(f"[OK] {sub}/{out_name}")


if __name__ == "__main__":
    main()
