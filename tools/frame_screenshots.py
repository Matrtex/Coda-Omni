"""Coda-Omni 多平台实机截图硬件外壳渲染器：生成 MacBook Pro、iPhone、iPad、iPod touch、Apple Watch 及桌面双色外壳预览图。"""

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


def get_palette(kind: str, is_light: bool) -> dict:
    """浅色采用银白铝金属 / 冰川蓝 / 原色钛银；深色统一深空灰 / 深空黑。"""
    if not is_light:
        return {
            "shadow_1": (8, 10, 14, 140),
            "shadow_2": (8, 10, 14, 68),
            "btn_fill": (122, 128, 138, 255),
            "btn_hi": (208, 214, 224, 215),
            "accent_btn": (108, 114, 124, 255),
            "stops": [
                (0.00, (196, 202, 212, 255)),
                (0.04, (114, 120, 130, 255)),
                (0.20, (142, 148, 158, 255)),
                (0.50, (160, 166, 176, 255)),
                (0.80, (140, 146, 156, 255)),
                (0.96, (110, 116, 126, 255)),
                (1.00, (192, 198, 208, 255)),
            ],
            "base_stops": [
                (0.00, (112, 118, 128, 255)),
                (0.50, (148, 154, 164, 255)),
                (1.00, (108, 114, 124, 255)),
            ],
            "outer_hi": (230, 234, 242, 165),
            "inner_edge": (74, 78, 86, 165),
        }
    if kind in ("iphone", "duo"):
        return {
            "shadow_1": (10, 24, 46, 118),
            "shadow_2": (8, 20, 40, 56),
            "btn_fill": (118, 162, 208, 255),
            "btn_hi": (210, 232, 252, 225),
            "accent_btn": (106, 150, 196, 255),
            "stops": [
                (0.00, (194, 222, 248, 255)),
                (0.03, (118, 162, 208, 255)),
                (0.20, (148, 188, 226, 255)),
                (0.50, (166, 202, 236, 255)),
                (0.80, (144, 184, 222, 255)),
                (0.97, (112, 156, 202, 255)),
                (1.00, (190, 218, 246, 255)),
            ],
            "base_stops": [],
            "outer_hi": (232, 244, 255, 175),
            "inner_edge": (74, 112, 150, 155),
        }
    return {
        "shadow_1": (18, 28, 42, 108),
        "shadow_2": (16, 24, 38, 48),
        "btn_fill": (186, 194, 206, 255),
        "btn_hi": (244, 248, 254, 230),
        "accent_btn": (222, 122, 62, 255),
        "stops": [
            (0.00, (240, 244, 250, 255)),
            (0.04, (194, 202, 212, 255)),
            (0.22, (224, 230, 238, 255)),
            (0.50, (238, 242, 248, 255)),
            (0.78, (218, 224, 232, 255)),
            (0.96, (186, 194, 204, 255)),
            (1.00, (236, 240, 246, 255)),
        ],
        "base_stops": [
            (0.00, (196, 202, 212, 255)),
            (0.50, (234, 238, 244, 255)),
            (1.00, (192, 198, 208, 255)),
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


def wrap_macbook(src: Path, dst: Path, is_light: bool, target_w: int = 1440) -> None:
    """渲染 MacBook Pro 16 铝金属机身 + 刘海边框 + 底部金属底座与开合凹槽。"""
    raw = Image.open(src).convert("RGBA")
    scr_w = 1920
    scr_h = round(scr_w * (raw.height / raw.width))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)
    pal = get_palette("macbook", is_light)

    lid_bezel_x, lid_bezel_top, lid_bezel_bot = 22, 24, 34
    lid_frame = 10
    lid_w = scr_w + (lid_bezel_x + lid_frame) * 2
    lid_h = scr_h + lid_bezel_top + lid_bezel_bot + lid_frame
    base_w = round(lid_w * 1.15)
    base_h = 46
    pad_x, pad_top, pad_bot = 68, 42, 74
    w_all = base_w + pad_x * 2
    h_all = lid_h + base_h + pad_top + pad_bot

    canvas = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    lid_x = (w_all - lid_w) // 2
    lid_y = pad_top
    base_x = (w_all - base_w) // 2
    base_y = lid_y + lid_h - 4

    # 双层投影
    shadow = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    sd.rounded_rectangle((lid_x + 28, lid_y + 24, lid_x + lid_w - 28, base_y + base_h + 18), radius=46, fill=pal["shadow_1"])
    sd.rounded_rectangle((base_x + 12, base_y + 16, base_x + base_w - 12, base_y + base_h + 24), radius=24, fill=pal["shadow_2"])
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(radius=30)))

    # 顶盖银白/深空灰金属外缘 + 黑色显示面板
    lid_grad = linear_gradient(lid_w, lid_h, pal["stops"], horizontal=True)
    lid_mask = Image.new("L", (lid_w, lid_h), 0)
    ImageDraw.Draw(lid_mask).rounded_rectangle((0, 0, lid_w - 1, lid_h - 1), radius=38, fill=255)
    lid_layer = Image.new("RGBA", (lid_w, lid_h), (0, 0, 0, 0))
    lid_layer.paste(lid_grad, (0, 0), lid_mask)
    canvas.alpha_composite(lid_layer, (lid_x, lid_y))

    draw = ImageDraw.Draw(canvas)
    gx, gy = lid_x + lid_frame, lid_y + lid_frame
    gw, gh = lid_w - lid_frame * 2, lid_h - lid_frame
    draw.rounded_rectangle((gx, gy, gx + gw - 1, gy + gh - 1), radius=30, fill=(10, 12, 16, 255))

    # 屏幕贴图（左上/右上微圆角）
    sx, sy = gx + lid_bezel_x, gy + lid_bezel_top
    scr_mask = Image.new("L", (scr_w, scr_h), 0)
    ImageDraw.Draw(scr_mask).rounded_rectangle((0, 0, scr_w - 1, scr_h - 1), radius=14, fill=255)
    canvas.paste(content, (sx, sy), scr_mask)

    # 顶部刘海 + 摄像头圆点
    notch_w, notch_h = 200, 32
    nx = sx + (scr_w - notch_w) // 2
    draw.rounded_rectangle((nx, sy - 6, nx + notch_w, sy + notch_h), radius=10, fill=(10, 12, 16, 255))
    cam_cx, cam_cy = sx + scr_w // 2, sy + 14
    draw.ellipse((cam_cx - 7, cam_cy - 7, cam_cx + 7, cam_cy + 7), fill=(24, 30, 44, 255))
    draw.ellipse((cam_cx - 3, cam_cy - 3, cam_cx + 3, cam_cy + 3), fill=(64, 108, 178, 225))

    # 底部铝金属机身底座 + 中央开合指槽
    base_grad = linear_gradient(base_w, base_h, pal["base_stops"], horizontal=True)
    b_mask = Image.new("L", (base_w, base_h), 0)
    ImageDraw.Draw(b_mask).rounded_rectangle((0, -16, base_w - 1, base_h - 1), radius=24, fill=255)
    b_layer = Image.new("RGBA", (base_w, base_h), (0, 0, 0, 0))
    b_layer.paste(base_grad, (0, 0), b_mask)
    canvas.alpha_composite(b_layer, (base_x, base_y))
    draw.line((base_x + 4, base_y + 1, base_x + base_w - 5, base_y + 1), fill=pal["outer_hi"], width=2)

    lip_w, lip_h = round(base_w * 0.14), 13
    lx = base_x + (base_w - lip_w) // 2
    draw.rounded_rectangle((lx, base_y, lx + lip_w, base_y + lip_h), radius=7, fill=pal["inner_edge"])

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def wrap_iphone(src: Path, dst: Path, is_light: bool, target_w: int = 560) -> None:
    raw = Image.open(src).convert("RGBA")
    scr_w = 1200
    scr_h = round(scr_w * (raw.height / raw.width))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)
    pal = get_palette("iphone", is_light)
    scr_r = 132
    canvas, bx, by, body_w, body_h, sx, sy = make_base_shell(scr_w, scr_h, 26, 19, scr_r, 84, 48, 88, pal)

    draw = ImageDraw.Draw(canvas)
    for top_y, h_btn in [(by + 420, 74), (by + 545, 148), (by + 725, 148)]:
        draw.rounded_rectangle((bx - 9, top_y, bx + 4, top_y + h_btn), radius=5, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx + body_w - 4, by + 590, bx + body_w + 9, by + 800), radius=5, fill=pal["btn_fill"])

    mask = Image.new("L", (scr_w, scr_h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, scr_w - 1, scr_h - 1), radius=scr_r, fill=255)
    canvas.paste(content, (sx, sy), mask)

    di_w, di_h = 236, 70
    di_x, di_y = sx + (scr_w - di_w) // 2, sy + 72 - di_h // 2
    draw.rounded_rectangle((di_x, di_y, di_x + di_w, di_y + di_h), radius=di_h // 2, fill=(5, 7, 10, 255))
    cam_cx, cam_cy = di_x + di_w - 38, di_y + di_h // 2
    draw.ellipse((cam_cx - 13, cam_cy - 13, cam_cx + 13, cam_cy + 13), fill=(18, 24, 38, 255))
    draw.ellipse((cam_cx - 5, cam_cy - 5, cam_cx + 5, cam_cy + 5), fill=(62, 98, 158, 210))
    draw.rounded_rectangle((sx, sy, sx + scr_w - 1, sy + scr_h - 1), radius=scr_r, outline=(255, 255, 255, 36), width=2)

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def wrap_ipad(src: Path, dst: Path, is_light: bool, target_w: int = 860) -> None:
    raw = Image.open(src).convert("RGBA")
    scr_w = 1380
    scr_h = round(scr_w * (raw.height / raw.width))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)
    pal = get_palette("ipad", is_light)
    scr_r = 46
    canvas, bx, by, body_w, body_h, sx, sy = make_base_shell(scr_w, scr_h, 38, 14, scr_r, 64, 44, 72, pal)

    draw = ImageDraw.Draw(canvas)
    draw.rounded_rectangle((bx + body_w - 130, by - 5, bx + body_w - 58, by + 4), radius=3, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx + body_w - 4, by + 95, bx + body_w + 5, by + 160), radius=3, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx + body_w - 4, by + 178, bx + body_w + 5, by + 243), radius=3, fill=pal["btn_fill"])

    mask = Image.new("L", (scr_w, scr_h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, scr_w - 1, scr_h - 1), radius=scr_r, fill=255)
    canvas.paste(content, (sx, sy), mask)

    cam_x, cam_y = sx + scr_w // 2, sy - 19
    draw.ellipse((cam_x - 8, cam_y - 8, cam_x + 8, cam_y + 8), fill=(18, 24, 34, 255))
    draw.ellipse((cam_x - 3, cam_y - 3, cam_x + 3, cam_y + 3), fill=(54, 92, 148, 200))
    draw.rounded_rectangle((sx, sy, sx + scr_w - 1, sy + scr_h - 1), radius=scr_r, outline=(255, 255, 255, 32), width=2)

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def wrap_watch(src: Path, dst: Path, is_light: bool, target_w: int = 380) -> None:
    raw = Image.open(src).convert("RGBA")
    scr_w = 520
    scr_h = round(scr_w * (raw.height / raw.width))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)
    pal = get_palette("watch", is_light)
    scr_r = 114
    canvas, bx, by, body_w, body_h, sx, sy = make_base_shell(scr_w, scr_h, 36, 30, scr_r, 82, 48, 72, pal)

    draw = ImageDraw.Draw(canvas)
    draw.rounded_rectangle((bx - 12, by + 220, bx + 4, by + 350), radius=6, fill=pal["accent_btn"])
    draw.rounded_rectangle((bx + body_w - 8, by + 165, bx + body_w + 26, by + 315), radius=10, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx + body_w + 18, by + 180, bx + body_w + 34, by + 300), radius=6, fill=pal["btn_hi"])
    draw.rounded_rectangle((bx + body_w - 4, by + 365, bx + body_w + 14, by + 485), radius=6, fill=pal["btn_fill"])

    mask = Image.new("L", (scr_w, scr_h), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, scr_w - 1, scr_h - 1), radius=scr_r, fill=255)
    canvas.paste(content, (sx, sy), mask)
    draw.rounded_rectangle((sx, sy, sx + scr_w - 1, sy + scr_h - 1), radius=scr_r, outline=(255, 255, 255, 42), width=2)

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def wrap_ipod_touch(src: Path, dst: Path, is_light: bool, target_w: int = 440) -> None:
    """渲染经典 iPod touch（第 7 代）铝金属机身与实体圆形 Home 键。"""
    raw = Image.open(src).convert("RGBA")
    scr_w = 720
    if raw.height / raw.width > 1.85:
        raw = raw.crop((0, round(raw.height * 0.055), raw.width, round(raw.height * 0.968)))
    scr_h = round(scr_w * (1136 / 640))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)

    pal = get_palette("ipad", is_light)
    forehead, chin, side_bezel, frame_t = 148, 154, 46, 16
    glass_w, glass_h = scr_w + side_bezel * 2, scr_h + forehead + chin
    body_w, body_h = glass_w + frame_t * 2, glass_h + frame_t * 2
    body_r, glass_r = 96, 82
    pad_x, pad_top, pad_bot = 68, 44, 72
    w_all, h_all = body_w + pad_x * 2, body_h + pad_top + pad_bot

    canvas = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    bx, by = (w_all - body_w) // 2, pad_top
    shadow = Image.new("RGBA", (w_all, h_all), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle((bx + 10, by + 22, bx + body_w - 10, by + body_h + 30), radius=body_r, fill=pal["shadow_1"])
    canvas.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(radius=26)))

    grad = linear_gradient(body_w, body_h, pal["stops"], horizontal=True)
    bmask = Image.new("L", (body_w, body_h), 0)
    ImageDraw.Draw(bmask).rounded_rectangle((0, 0, body_w - 1, body_h - 1), radius=body_r, fill=255)
    body_layer = Image.new("RGBA", (body_w, body_h), (0, 0, 0, 0))
    body_layer.paste(grad, (0, 0), bmask)
    canvas.alpha_composite(body_layer, (bx, by))

    draw = ImageDraw.Draw(canvas)
    draw.rounded_rectangle((bx + body_w - 140, by - 6, bx + body_w - 72, by + 4), radius=3, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx - 6, by + 240, bx + 4, by + 320), radius=3, fill=pal["btn_fill"])
    draw.rounded_rectangle((bx - 6, by + 340, bx + 4, by + 420), radius=3, fill=pal["btn_fill"])

    gx, gy = bx + frame_t, by + frame_t
    panel_fill = (246, 248, 252, 255) if is_light else (12, 14, 18, 255)
    draw.rounded_rectangle((gx, gy, gx + glass_w - 1, gy + glass_h - 1), radius=glass_r, fill=panel_fill)
    draw.rounded_rectangle((bx + 2, by + 2, bx + body_w - 3, by + body_h - 3), radius=body_r - 2, outline=pal["outer_hi"], width=3)

    cam_cx, cam_cy = gx + glass_w // 2, gy + forehead // 2
    draw.ellipse((cam_cx - 10, cam_cy - 10, cam_cx + 10, cam_cy + 10), fill=(20, 24, 34, 255))
    draw.ellipse((cam_cx - 4, cam_cy - 4, cam_cx + 4, cam_cy + 4), fill=(64, 102, 162, 220))

    sx, sy = gx + side_bezel, gy + forehead
    canvas.paste(content, (sx, sy))
    draw.rectangle((sx, sy, sx + scr_w - 1, sy + scr_h - 1), outline=(120, 128, 140, 90), width=2)

    hx, hy = gx + glass_w // 2, sy + scr_h + chin // 2
    home_fill = (234, 238, 244, 255) if is_light else (22, 24, 30, 255)
    home_ring = (176, 184, 198, 220) if is_light else (86, 92, 106, 210)
    draw.ellipse((hx - 48, hy - 48, hx + 48, hy + 48), fill=home_fill, outline=home_ring, width=4)
    draw.rounded_rectangle((hx - 15, hy - 15, hx + 15, hy + 15), radius=5, outline=home_ring, width=3)

    out_h = round(target_w * canvas.height / canvas.width)
    dst.parent.mkdir(parents=True, exist_ok=True)
    canvas.resize((target_w, out_h), Image.Resampling.LANCZOS).save(dst, optimize=True)


def wrap_android_phone(src: Path, dst: Path, is_light: bool, target_w: int = 560) -> None:
    """渲染旗舰全面屏 Android 机身（钛银 / 深空黑金属中框 + 极窄四等边 + 居中微孔前摄）。"""
    raw = Image.open(src).convert("RGBA")
    scr_w = 1080
    scr_h = round(scr_w * (raw.height / raw.width))
    content = raw.resize((scr_w, scr_h), Image.Resampling.LANCZOS)
    pal = get_palette("ipad", is_light)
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
    """为 Windows / macOS / Linux 原生桌面截屏增加透明圆角阴影框。"""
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
    parser.add_argument("raw_dir", type=Path, help="包含 web-*.png / ios-*.png / ipad-*.png / touch-*.png / watch-*.png / win-*.png 的目录")
    parser.add_argument("--out-root", type=Path, default=ROOT / "docs" / "images" / "screenshots")
    args = parser.parse_args()

    handlers = (
        ("web", "web-", wrap_macbook),
        ("ios", "ios-", wrap_iphone),
        ("android", "android-", wrap_android_phone),
        ("ipad", "ipad-", wrap_ipad),
        ("touch", "touch-", wrap_ipod_touch),
        ("watch", "watch-", wrap_watch),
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
