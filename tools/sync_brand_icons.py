"""全平台统一 iOS 纯色填充微颗粒图标与官方平台 Logo 同步分发脚本：分发至 Web、Apple、Android、Linux 与小程序。"""

from __future__ import annotations

import json
import shutil
import numpy as np
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SRC_LOGOS = ROOT / 'clients' / 'windows' / 'CodaOmni.Windows' / 'Assets' / 'Platforms'
PLATFORM_IDS = ('netease', 'qqmusic', 'kugou', 'kuwo', 'qishui', 'itunes', 'bilibili')

# 与 core/src/design/icons.ts 1:1 完全一致的 24×24 iOS 纯色实心填充几何图标规范
ICON_SPECS: dict[str, list[str]] = {
    'home': [
        'M 11.3,3.8 L 3.8,10.3 C 3.2,10.8 3.6,11.8 4.4,11.8 H 5.6 V 18.6 C 5.6,19.6 6.4,20.4 7.4,20.4 H 9.8 V 15.2 C 9.8,14.4 10.4,13.8 11.2,13.8 H 12.8 C 13.6,13.8 14.2,14.4 14.2,15.2 V 20.4 H 16.6 C 17.6,20.4 18.4,19.6 18.4,18.6 V 11.8 H 19.6 C 20.4,11.8 20.8,10.8 20.2,10.3 L 12.7,3.8 C 12.3,3.4 11.7,3.4 11.3,3.8 Z',
    ],
    'search': [
        'M 10.4,3.5 A 6.9,6.9 0 1 0 10.4,17.3 A 6.9,6.9 0 1 0 10.4,3.5 Z M 10.4,6.1 A 4.3,4.3 0 1 1 10.4,14.7 A 4.3,4.3 0 1 1 10.4,6.1 Z',
        'M 16.05,14.15 L 20.45,18.55 A 1.35,1.35 0 0 1 18.55,20.45 L 14.15,16.05 A 1.35,1.35 0 0 1 16.05,14.15 Z',
    ],
    'explore': [
        'M 12,3.5 A 8.5,8.5 0 1 0 12,20.5 A 8.5,8.5 0 1 0 12,3.5 Z M 15.6,8.4 L 13.7,13.7 L 8.4,15.6 L 10.3,10.3 Z',
    ],
    'cover_flow': [
        'M 9.2,4.8 H 14.8 A 2.0,2.0 0 0 1 16.8,6.8 V 17.2 A 2.0,2.0 0 0 1 14.8,19.2 H 9.2 A 2.0,2.0 0 0 1 7.2,17.2 V 6.8 A 2.0,2.0 0 0 1 9.2,4.8 Z',
        'M 4.3,6.8 A 1.3,1.3 0 0 1 5.6,8.1 V 15.9 A 1.3,1.3 0 0 1 3.0,15.9 V 8.1 A 1.3,1.3 0 0 1 4.3,6.8 Z',
        'M 19.7,6.8 A 1.3,1.3 0 0 1 21.0,8.1 V 15.9 A 1.3,1.3 0 0 1 18.4,15.9 V 8.1 A 1.3,1.3 0 0 1 19.7,6.8 Z',
    ],
    'now_playing': [
        'M 6.8,9.6 A 1.5,1.5 0 0 1 8.3,11.1 V 17.9 A 1.5,1.5 0 0 1 5.3,17.9 V 11.1 A 1.5,1.5 0 0 1 6.8,9.6 Z',
        'M 12.0,5.2 A 1.5,1.5 0 0 1 13.5,6.7 V 17.9 A 1.5,1.5 0 0 1 10.5,17.9 V 6.7 A 1.5,1.5 0 0 1 12.0,5.2 Z',
        'M 17.2,8.0 A 1.5,1.5 0 0 1 18.7,9.5 V 17.9 A 1.5,1.5 0 0 1 15.7,17.9 V 9.5 A 1.5,1.5 0 0 1 17.2,8.0 Z',
    ],
    'liked': [
        'M 12,20.3 C 12,20.3 3.8,15.1 3.8,9.3 C 3.8,6.2 6.2,4.0 9.0,4.0 C 10.7,4.0 12,5.1 12,5.1 C 12,5.1 13.3,4.0 15.0,4.0 C 17.8,4.0 20.2,6.2 20.2,9.3 C 20.2,15.1 12,20.3 12,20.3 Z',
    ],
    'report': [
        'M 12,3.5 A 8.5,8.5 0 1 0 12,20.5 A 8.5,8.5 0 1 0 12,3.5 Z M 11.0,7.4 C 11.0,6.8 11.4,6.4 12.0,6.4 C 12.6,6.4 13.0,6.8 13.0,7.4 V 11.5 L 15.7,13.1 C 16.2,13.4 16.3,14.0 16.0,14.5 C 15.7,15.0 15.1,15.1 14.6,14.8 L 11.5,12.9 C 11.2,12.7 11.0,12.4 11.0,12.0 Z',
    ],
    'all_platforms': [
        'M 5.6,3.8 H 9.0 A 1.8,1.8 0 0 1 10.8,5.6 V 9.0 A 1.8,1.8 0 0 1 9.0,10.8 H 5.6 A 1.8,1.8 0 0 1 3.8,9.0 V 5.6 A 1.8,1.8 0 0 1 5.6,3.8 Z',
        'M 15.0,3.8 H 18.4 A 1.8,1.8 0 0 1 20.2,5.6 V 9.0 A 1.8,1.8 0 0 1 18.4,10.8 H 15.0 A 1.8,1.8 0 0 1 13.2,9.0 V 5.6 A 1.8,1.8 0 0 1 15.0,3.8 Z',
        'M 5.6,13.2 H 9.0 A 1.8,1.8 0 0 1 10.8,15.0 V 18.4 A 1.8,1.8 0 0 1 9.0,20.2 H 5.6 A 1.8,1.8 0 0 1 3.8,18.4 V 15.0 A 1.8,1.8 0 0 1 5.6,13.2 Z',
        'M 15.0,13.2 H 18.4 A 1.8,1.8 0 0 1 20.2,15.0 V 18.4 A 1.8,1.8 0 0 1 18.4,20.2 H 15.0 A 1.8,1.8 0 0 1 13.2,18.4 V 15.0 A 1.8,1.8 0 0 1 15.0,13.2 Z',
    ],
    'platforms': [
        'M 12,4.0 A 3.8,3.8 0 1 0 12,11.6 A 3.8,3.8 0 1 0 12,4.0 Z',
        'M 4.8,19.4 C 5.3,15.5 8.3,13.5 12,13.5 C 15.7,13.5 18.7,15.5 19.2,19.4 C 19.3,20.0 18.8,20.4 18.2,20.4 H 5.8 C 5.2,20.4 4.7,20.0 4.8,19.4 Z',
    ],
    'desktop_lyrics': [
        'M 6.0,4.6 H 18.0 A 2.8,2.8 0 0 1 20.8,7.4 V 14.8 A 2.8,2.8 0 0 1 18.0,17.6 H 10.8 L 6.4,20.6 C 5.9,20.9 5.3,20.6 5.3,20.0 V 17.6 C 4.0,17.3 3.2,16.2 3.2,14.8 V 7.4 A 2.8,2.8 0 0 1 6.0,4.6 Z M 8.1,8.9 H 15.9 A 0.9,0.9 0 0 1 15.9,10.7 H 8.1 A 0.9,0.9 0 0 1 8.1,8.9 Z M 8.1,12.1 H 12.9 A 0.9,0.9 0 0 1 12.9,13.9 H 8.1 A 0.9,0.9 0 0 1 8.1,12.1 Z',
    ],
    'local_music': [
        'M 12,3.5 A 8.5,8.5 0 1 0 12,20.5 A 8.5,8.5 0 1 0 12,3.5 Z M 11.0,7.5 C 11.0,6.9 11.4,6.5 12.0,6.5 C 12.6,6.5 13.0,6.9 13.0,7.5 V 12.9 L 14.8,11.1 C 15.2,10.7 15.8,10.7 16.2,11.1 C 16.6,11.5 16.6,12.1 16.2,12.5 L 12.7,16.0 C 12.3,16.4 11.7,16.4 11.3,16.0 L 7.8,12.5 C 7.4,12.1 7.4,11.5 7.8,11.1 C 8.2,10.7 8.8,10.7 9.2,11.1 L 11.0,12.9 Z',
    ],
    'settings': [
        'M 19.4,15.0 A 1.65,1.65 0 0 0 19.7,16.8 L 19.8,16.9 A 2.0,2.0 0 0 1 16.9,19.8 L 16.8,19.7 A 1.65,1.65 0 0 0 15.0,19.4 A 1.65,1.65 0 0 0 14.0,20.9 V 21.1 A 2.0,2.0 0 0 1 10.0,21.1 V 21.0 A 1.65,1.65 0 0 0 8.9,19.5 A 1.65,1.65 0 0 0 7.1,19.8 L 7.0,19.9 A 2.0,2.0 0 0 1 4.1,17.0 L 4.2,16.9 A 1.65,1.65 0 0 0 4.5,15.1 A 1.65,1.65 0 0 0 3.0,14.1 H 2.9 A 2.0,2.0 0 0 1 2.9,10.1 H 3.0 A 1.65,1.65 0 0 0 4.5,9.0 A 1.65,1.65 0 0 0 4.2,7.2 L 4.1,7.1 A 2.0,2.0 0 0 1 7.0,4.2 L 7.1,4.3 A 1.65,1.65 0 0 0 8.9,4.6 H 9.0 A 1.65,1.65 0 0 0 10.0,3.1 V 2.9 A 2.0,2.0 0 0 1 14.0,2.9 V 3.0 A 1.65,1.65 0 0 0 15.0,4.5 A 1.65,1.65 0 0 0 16.8,4.2 L 16.9,4.1 A 2.0,2.0 0 0 1 19.8,7.0 L 19.7,7.1 A 1.65,1.65 0 0 0 19.4,8.9 V 9.0 A 1.65,1.65 0 0 0 20.9,10.0 H 21.1 A 2.0,2.0 0 0 1 21.1,14.0 H 21.0 A 1.65,1.65 0 0 0 19.4,15.0 Z M 12,8.7 A 3.3,3.3 0 1 1 12,15.3 A 3.3,3.3 0 1 1 12,8.7 Z',
    ],
    'theme_light': [
        'M 12,7.8 A 4.2,4.2 0 1 0 12,16.2 A 4.2,4.2 0 1 0 12,7.8 Z',
        'M 12,2.8 A 1.0,1.0 0 0 1 13.0,3.8 V 5.2 A 1.0,1.0 0 0 1 11.0,5.2 V 3.8 A 1.0,1.0 0 0 1 12,2.8 Z',
        'M 12,17.8 A 1.0,1.0 0 0 1 13.0,18.8 V 20.2 A 1.0,1.0 0 0 1 11.0,20.2 V 18.8 A 1.0,1.0 0 0 1 12,17.8 Z',
        'M 2.8,12 A 1.0,1.0 0 0 1 3.8,11.0 H 5.2 A 1.0,1.0 0 0 1 5.2,13.0 H 3.8 A 1.0,1.0 0 0 1 2.8,12 Z',
        'M 17.8,12 A 1.0,1.0 0 0 1 18.8,11.0 H 20.2 A 1.0,1.0 0 0 1 20.2,13.0 H 18.8 A 1.0,1.0 0 0 1 17.8,12 Z',
        'M 6.21,4.79 L 7.61,6.19 A 1.0,1.0 0 0 1 6.19,7.61 L 4.79,6.21 A 1.0,1.0 0 0 1 6.21,4.79 Z',
        'M 17.81,16.39 L 19.21,17.79 A 1.0,1.0 0 0 1 17.79,19.21 L 16.39,17.81 A 1.0,1.0 0 0 1 17.81,16.39 Z',
        'M 16.39,6.19 L 17.79,4.79 A 1.0,1.0 0 0 1 19.21,6.21 L 17.81,7.61 A 1.0,1.0 0 0 1 16.39,6.19 Z',
        'M 4.79,17.79 L 6.19,16.39 A 1.0,1.0 0 0 1 7.61,17.81 L 6.21,19.21 A 1.0,1.0 0 0 1 4.79,17.79 Z',
    ],
    'theme_dark': [
        'M 19.4,14.6 A 7.6,7.6 0 1 1 9.4,4.6 A 6.1,6.1 0 0 0 19.4,14.6 Z',
    ],
}


def distribute_official_platform_logos() -> None:
    plain_targets = [
        ROOT / 'clients' / 'web' / 'public' / 'platforms',
        ROOT / 'clients' / 'linux' / 'src' / 'coda_omni_linux' / 'assets' / 'platforms',
        ROOT / 'miniapps' / 'wechat' / 'assets' / 'platforms',
    ]
    for dst_dir in plain_targets:
        dst_dir.mkdir(parents=True, exist_ok=True)
        for pid in PLATFORM_IDS:
            shutil.copy2(SRC_LOGOS / f'{pid}.png', dst_dir / f'{pid}.png')

    android_dir = ROOT / 'clients' / 'android' / 'app' / 'src' / 'main' / 'res' / 'drawable'
    android_dir.mkdir(parents=True, exist_ok=True)
    for pid in PLATFORM_IDS:
        shutil.copy2(SRC_LOGOS / f'{pid}.png', android_dir / f'platform_{pid}.png')

    xcassets = ROOT / 'apple' / 'Resources' / 'Assets.xcassets'
    for pid in PLATFORM_IDS:
        imgset = xcassets / f'platform_{pid}.imageset'
        imgset.mkdir(parents=True, exist_ok=True)
        shutil.copy2(SRC_LOGOS / f'{pid}.png', imgset / f'{pid}.png')
        contents = {
            'images': [{'filename': f'{pid}.png', 'idiom': 'universal', 'scale': '2x'}],
            'info': {'author': 'xcode', 'version': 1},
        }
        (imgset / 'Contents.json').write_text(json.dumps(contents, indent=2) + '\n', encoding='utf-8', newline='\n')


def _render_svg_file(path: Path, filled: list[str], color: str) -> None:
    lines = [
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none">',
        '  <defs>',
        '    <filter id="g" x="0%" y="0%" width="100%" height="100%" color-interpolation-filters="sRGB">',
        '      <feTurbulence type="fractalNoise" baseFrequency="1.45" numOctaves="2" seed="9" result="n" />',
        '      <feColorMatrix type="saturate" values="0" in="n" result="m" />',
        '      <feComponentTransfer in="m" result="s"><feFuncA type="linear" slope="0.16" /></feComponentTransfer>',
        '      <feComposite in="s" in2="SourceGraphic" operator="in" result="clipped" />',
        '      <feBlend mode="overlay" in="clipped" in2="SourceGraphic" />',
        '    </filter>',
        '  </defs>',
        '  <g filter="url(#g)">',
    ]
    for d in filled:
        lines.append(f'    <path d="{d}" fill="{color}" fill-rule="evenodd" clip-rule="evenodd" />')
    lines.append('  </g>')
    lines.append('</svg>')
    path.write_text('\n'.join(lines) + '\n', encoding='utf-8', newline='\n')


def write_linux_svg_icons() -> None:
    icons_dir = ROOT / 'clients' / 'linux' / 'src' / 'coda_omni_linux' / 'assets' / 'icons'
    icons_dir.mkdir(parents=True, exist_ok=True)
    for name, filled in ICON_SPECS.items():
        _render_svg_file(icons_dir / f'{name}.svg', filled, '#8C8F98')
        _render_svg_file(icons_dir / f'{name}_active.svg', filled, '#F6F7FA')


def _apply_miniapp_grain(im: Image.Image, seed: int) -> Image.Image:
    """在纯色实心剪影内部叠加细微银盐颗粒，提升小程序 Tab 图标质感。"""
    arr = np.asarray(im, dtype=np.float32)
    alpha = arr[..., 3]
    rng = np.random.default_rng(seed)
    noise = ((rng.random(alpha.shape, dtype=np.float32) + rng.random(alpha.shape, dtype=np.float32)) - 1.0) * 18.0
    mask = alpha > 20.0
    for c in range(3):
        ch = arr[..., c]
        ch[mask] = np.clip(ch[mask] + noise[mask], 0.0, 255.0)
        arr[..., c] = ch
    return Image.fromarray(arr.astype(np.uint8), mode='RGBA')


def render_miniapp_tab_icon(kind: str, active: bool, out_path: Path) -> None:
    size = 256
    im = Image.new('RGBA', (size, size), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    col = (20, 21, 24, 255) if active else (138, 142, 152, 255)

    def sc(v: float) -> float:
        return v * size / 24.0

    if kind == 'home':
        dr.polygon([(sc(12), sc(3.8)), (sc(3.8), sc(11.4)), (sc(20.2), sc(11.4))], fill=col)
        dr.rounded_rectangle([sc(5.6), sc(10.6), sc(18.4), sc(20.2)], radius=sc(2.0), fill=col)
        dr.rounded_rectangle([sc(9.8), sc(14.0), sc(14.2), sc(20.4)], radius=sc(1.4), fill=(0, 0, 0, 0))
    elif kind == 'search':
        dr.ellipse([sc(3.5), sc(3.5), sc(17.3), sc(17.3)], fill=col)
        dr.ellipse([sc(6.1), sc(6.1), sc(14.7), sc(14.7)], fill=(0, 0, 0, 0))
        dr.line([sc(15.2), sc(15.2), sc(19.5), sc(19.5)], fill=col, width=int(round(sc(2.7))))
        dr.ellipse([sc(18.15), sc(18.15), sc(20.85), sc(20.85)], fill=col)
    elif kind == 'player':
        dr.rounded_rectangle([sc(5.3), sc(9.6), sc(8.3), sc(19.4)], radius=sc(1.5), fill=col)
        dr.rounded_rectangle([sc(10.5), sc(5.2), sc(13.5), sc(19.4)], radius=sc(1.5), fill=col)
        dr.rounded_rectangle([sc(15.7), sc(8.0), sc(18.7), sc(19.4)], radius=sc(1.5), fill=col)
    elif kind == 'library':
        dr.rounded_rectangle([sc(3.8), sc(3.8), sc(20.2), sc(20.2)], radius=sc(2.8), fill=col)
        dr.rounded_rectangle([sc(7.6), sc(8.8), sc(16.4), sc(10.6)], radius=sc(0.9), fill=(0, 0, 0, 0))
        dr.rounded_rectangle([sc(7.6), sc(12.2), sc(14.2), sc(14.0)], radius=sc(0.9), fill=(0, 0, 0, 0))

    im = im.resize((64, 64), Image.Resampling.LANCZOS)
    im = _apply_miniapp_grain(im, seed=sum(ord(ch) for ch in kind) + (100 if active else 0))
    im.save(out_path, format='PNG', optimize=True)


def write_miniapp_icons() -> None:
    wx_icons = ROOT / 'miniapps' / 'wechat' / 'assets' / 'icons'
    wx_icons.mkdir(parents=True, exist_ok=True)
    for kind in ('home', 'search', 'player', 'library'):
        render_miniapp_tab_icon(kind, False, wx_icons / f'{kind}.png')
        render_miniapp_tab_icon(kind, True, wx_icons / f'{kind}-active.png')


def main() -> int:
    distribute_official_platform_logos()
    write_linux_svg_icons()
    write_miniapp_icons()
    print('[OK] 已完成全平台 iOS 纯色填充微颗粒矢量图标与官方平台 Logo 同步分发。')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
