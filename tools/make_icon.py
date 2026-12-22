"""Coda-Omni 全平台高清应用图标生成器：统一采用简洁纯色填充「02 破界飞跃双音」+ 细腻胶片颗粒质感（已彻底移除液态玻璃版 Logo）。"""

from __future__ import annotations

import argparse
import io
import json
import shutil
import struct
from pathlib import Path
from PIL import Image, ImageDraw

from icon_glass_renderer import IconMasterCache, MASTER_SIZE

ROOT = Path(__file__).resolve().parent.parent


def write_json(path: Path, data: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


def save_multi_source_ico(out_path: Path, main_master: Image.Image, small_master: Image.Image) -> None:
    """打包多分辨率 PNG-in-ICO：全尺寸统一采用简洁纯色填充 + 细腻微颗粒版本（小图自动收轻颗粒防糊化）。"""
    sizes = [16, 24, 32, 48, 64, 128, 256]
    blobs: list[bytes] = []
    for sz in sizes:
        src = small_master if sz <= 32 else main_master
        frame = src.resize((sz, sz), Image.Resampling.LANCZOS)
        buf = io.BytesIO()
        frame.save(buf, format="PNG", optimize=True)
        blobs.append(buf.getvalue())

    header = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    entries = bytearray()
    for sz, blob in zip(sizes, blobs):
        dim = 0 if sz >= 256 else sz
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(header + bytes(entries) + b"".join(blobs))


def export_apple_assets(
    full_light: Image.Image,
    full_dark: Image.Image,
    full_tinted: Image.Image,
    squircle_main_dark: Image.Image,
    squircle_small_dark: Image.Image,
) -> None:
    xcassets = ROOT / "apple" / "Resources" / "Assets.xcassets"
    write_json(xcassets / "Contents.json", {"info": {"author": "xcode", "version": 1}})

    app_icon_dir = xcassets / "AppIcon.appiconset"
    app_icon_dir.mkdir(parents=True, exist_ok=True)
    full_dark.convert("RGB").save(app_icon_dir / "icon-1024.png", optimize=True)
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
            src = squircle_small_dark if px <= 32 else squircle_main_dark
            src.resize((px, px), Image.Resampling.LANCZOS).save(app_icon_dir / fname, optimize=True)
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

    for set_name, img in (("AppIconJade", full_light), ("AppIconInk", full_tinted)):
        alt_dir = xcassets / f"{set_name}.appiconset"
        alt_dir.mkdir(parents=True, exist_ok=True)
        img.convert("RGB").save(alt_dir / "icon-1024.png", optimize=True)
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
    cache = IconMasterCache()

    # 全平台统一使用简洁纯色填充 + 细腻微颗粒版本（大/中图与小图保持视觉完全一致）
    clean_sq_dark = cache.render_clean_solid("dark", squircle=True, inset_ratio=0.03125)
    clean_sq_dark_tight = cache.render_clean_solid("dark", squircle=True, inset_ratio=0.036)
    clean_full_dark = cache.render_clean_solid("dark", squircle=False)
    clean_sq_light_tight = cache.render_clean_solid("light", squircle=True, inset_ratio=0.036)
    clean_full_light = cache.render_clean_solid("light", squircle=False)
    clean_full_tinted = cache.render_clean_solid("tinted", squircle=False)

    small_sq_dark = cache.render_flat_platinum("dark", squircle=True, inset_ratio=0.03125)
    small_sq_dark_tight = cache.render_flat_platinum("dark", squircle=True, inset_ratio=0.036)
    small_sq_light_tight = cache.render_flat_platinum("light", squircle=True, inset_ratio=0.036)
    small_sq_light = cache.render_flat_platinum("light", squircle=True, inset_ratio=0.03125)

    docs_img = ROOT / "docs" / "images"
    docs_img.mkdir(parents=True, exist_ok=True)
    clean_sq_dark.save(docs_img / "logo-squircle.png", optimize=True)
    clean_sq_dark.save(docs_img / "logo-squircle-dark.png", optimize=True)
    clean_full_dark.convert("RGB").save(docs_img / "coda-omni-icon.png", optimize=True)
    small_sq_dark.save(docs_img / "logo-flat-dark.png", optimize=True)
    small_sq_light.save(docs_img / "logo-flat-light.png", optimize=True)

    web_pub = ROOT / "clients" / "web" / "public"
    web_pub.mkdir(parents=True, exist_ok=True)
    clean_full_dark.convert("RGB").resize((180, 180), Image.Resampling.LANCZOS).save(
        web_pub / "apple-touch-icon.png", optimize=True
    )
    clean_sq_dark.resize((192, 192), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-192.png", optimize=True)
    clean_sq_dark.resize((512, 512), Image.Resampling.LANCZOS).save(web_pub / "pwa-icon-512.png", optimize=True)
    clean_full_dark.convert("RGB").resize((512, 512), Image.Resampling.LANCZOS).save(
        web_pub / "pwa-icon-maskable.png", optimize=True
    )
    logo_svg = docs_img / "logo.svg"
    if logo_svg.exists():
        shutil.copy2(logo_svg, web_pub / "icon.svg")

    export_apple_assets(clean_full_light, clean_full_dark, clean_full_tinted, clean_sq_dark, small_sq_dark)
    export_android_mipmaps(ROOT / "clients" / "android" / "app" / "src" / "main" / "res", clean_full_dark, clean_sq_dark_tight)
    export_android_mipmaps(ROOT / "clients" / "android" / "wear" / "src" / "main" / "res", clean_full_dark, clean_sq_dark_tight)

    win_assets = ROOT / "clients" / "windows" / "CodaOmni.Windows" / "Assets"
    win_assets.mkdir(parents=True, exist_ok=True)
    save_multi_source_ico(win_assets / "app.ico", clean_sq_dark_tight, small_sq_dark_tight)
    clean_sq_dark_tight.resize((128, 128), Image.Resampling.LANCZOS).save(win_assets / "logo-dark.png", optimize=True)
    clean_sq_light_tight.resize((128, 128), Image.Resampling.LANCZOS).save(win_assets / "logo-light.png", optimize=True)
    small_sq_dark_tight.resize((128, 128), Image.Resampling.LANCZOS).save(win_assets / "logo-mark-dark.png", optimize=True)
    small_sq_light_tight.resize((128, 128), Image.Resampling.LANCZOS).save(win_assets / "logo-mark-light.png", optimize=True)

    linux_png = ROOT / "clients" / "linux" / "assets" / "coda-omni.png"
    linux_png.parent.mkdir(parents=True, exist_ok=True)
    clean_sq_dark_tight.resize((256, 256), Image.Resampling.LANCZOS).save(linux_png, optimize=True)

    qa_logo = ROOT / "miniapps" / "quickapp" / "src" / "common" / "logo.png"
    qa_logo.parent.mkdir(parents=True, exist_ok=True)
    clean_sq_dark_tight.resize((192, 192), Image.Resampling.LANCZOS).save(qa_logo, optimize=True)

    hm_app = ROOT / "miniapps" / "harmonyos-atomic" / "AppScope" / "resources" / "base" / "media" / "app_icon.png"
    hm_start = ROOT / "miniapps" / "harmonyos-atomic" / "entry" / "src" / "main" / "resources" / "base" / "media" / "startIcon.png"
    hm_app.parent.mkdir(parents=True, exist_ok=True)
    hm_start.parent.mkdir(parents=True, exist_ok=True)
    clean_sq_dark_tight.resize((256, 256), Image.Resampling.LANCZOS).save(hm_app, optimize=True)
    clean_sq_dark_tight.resize((256, 256), Image.Resampling.LANCZOS).save(hm_start, optimize=True)

    print("[OK] 已统一生成简洁纯色微颗粒「02 破界飞跃双音」全平台高清应用图标。")


def main() -> None:
    parser = argparse.ArgumentParser(description="生成 Coda-Omni 全平台应用图标资产")
    parser.add_argument("--palette", choices=["dark", "light", "tinted"], default="dark")
    parser.add_argument("--flat", action="store_true", help="输出轻颗粒纯平面小尺寸版本")
    parser.add_argument("--out", type=Path, help="仅导出单个指定路径（缺省生成全平台资产）")
    args = parser.parse_args()
    if args.out:
        cache = IconMasterCache()
        args.out.parent.mkdir(parents=True, exist_ok=True)
        img = cache.render_flat_platinum(args.palette) if args.flat else cache.render_clean_solid(args.palette)
        img.resize((MASTER_SIZE, MASTER_SIZE), Image.Resampling.LANCZOS).save(args.out, optimize=True)
        print(f"[OK] 已生成单图标: {args.out}")
        return
    export_all()


if __name__ == "__main__":
    main()
