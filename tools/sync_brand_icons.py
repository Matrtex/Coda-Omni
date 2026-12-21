"""全平台统一极简几何图标与官方平台 Logo 同步分发脚本：分发至 Web、Apple、Android、Linux 与小程序。"""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SRC_LOGOS = ROOT / 'clients' / 'windows' / 'CodaOmni.Windows' / 'Assets' / 'Platforms'
PLATFORM_IDS = ('netease', 'qqmusic', 'bilibili', 'kugou', 'itunes')

# 与 core/src/design/icons.ts 完全一致的 24×24 极简纯净单色几何图标规范 (filled_paths, stroke_paths)
ICON_SPECS: dict[str, tuple[list[str], list[str]]] = {
    'home': (
        ['M 12,3.6 L 3.8,10.6 C 3.3,11.0 3.6,11.8 4.3,11.8 H 5.6 V 18.8 C 5.6,19.7 6.3,20.4 7.2,20.4 H 10.0 V 15.2 C 10.0,14.5 10.6,14.0 11.3,14.0 H 12.7 C 13.4,14.0 14.0,14.5 14.0,15.2 V 20.4 H 16.8 C 17.7,20.4 18.4,19.7 18.4,18.8 V 11.8 H 19.7 C 20.4,11.8 20.7,11.0 20.2,10.6 Z'],
        [],
    ),
    'search': (
        [],
        [
            'M 10.8,4.5 A 6.3,6.3 0 1 0 10.8,17.1 A 6.3,6.3 0 1 0 10.8,4.5 Z',
            'M 15.5,15.5 L 19.8,19.8',
        ],
    ),
    'now_playing': (
        [
            'M 5.4,10.0 A 1.4,1.4 0 0 1 8.2,10.0 V 18.0 A 1.4,1.4 0 0 1 5.4,18.0 Z',
            'M 10.6,5.6 A 1.4,1.4 0 0 1 13.4,5.6 V 18.0 A 1.4,1.4 0 0 1 10.6,18.0 Z',
            'M 15.8,8.4 A 1.4,1.4 0 0 1 18.6,8.4 V 18.0 A 1.4,1.4 0 0 1 15.8,18.0 Z',
        ],
        [],
    ),
    'liked': (
        ['M 12,20.2 C 12,20.2 4.0,15.1 4.0,9.4 C 4.0,6.4 6.3,4.2 9.1,4.2 C 10.7,4.2 12,5.3 12,5.3 C 12,5.3 13.3,4.2 14.9,4.2 C 17.7,4.2 20.0,6.4 20.0,9.4 C 20.0,15.1 12,20.2 12,20.2 Z'],
        [],
    ),
    'report': (
        ['M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 11.1,7.5 C 11.1,7.0 11.5,6.6 12.0,6.6 C 12.5,6.6 12.9,7.0 12.9,7.5 V 11.6 L 15.6,13.2 C 16.0,13.5 16.2,14.0 15.9,14.5 C 15.6,14.9 15.1,15.0 14.6,14.7 L 11.5,12.8 C 11.3,12.6 11.1,12.3 11.1,12.0 Z'],
        [],
    ),
    'all_platforms': (
        [
            'M 5.6,4.2 H 9.0 A 1.6,1.6 0 0 1 10.6,5.8 V 9.2 A 1.6,1.6 0 0 1 9.0,10.8 H 5.6 A 1.6,1.6 0 0 1 4.0,9.2 V 5.8 A 1.6,1.6 0 0 1 5.6,4.2 Z',
            'M 15.0,4.2 H 18.4 A 1.6,1.6 0 0 1 20.0,5.8 V 9.2 A 1.6,1.6 0 0 1 18.4,10.8 H 15.0 A 1.6,1.6 0 0 1 13.4,9.2 V 5.8 A 1.6,1.6 0 0 1 15.0,4.2 Z',
            'M 5.6,13.4 H 9.0 A 1.6,1.6 0 0 1 10.6,15.0 V 18.4 A 1.6,1.6 0 0 1 9.0,20.0 H 5.6 A 1.6,1.6 0 0 1 4.0,18.4 V 15.0 A 1.6,1.6 0 0 1 5.6,13.4 Z',
            'M 15.0,13.4 H 18.4 A 1.6,1.6 0 0 1 20.0,15.0 V 18.4 A 1.6,1.6 0 0 1 18.4,20.0 H 15.0 A 1.6,1.6 0 0 1 13.4,18.4 V 15.0 A 1.6,1.6 0 0 1 15.0,13.4 Z',
        ],
        [],
    ),
    'platforms': (
        [
            'M 12,4.2 A 3.7,3.7 0 1 0 12,11.6 A 3.7,3.7 0 1 0 12,4.2 Z',
            'M 5.0,19.4 C 5.5,15.6 8.4,13.6 12,13.6 C 15.6,13.6 18.5,15.6 19.0,19.4 C 19.1,19.9 18.7,20.3 18.1,20.3 H 5.9 C 5.3,20.3 4.9,19.9 5.0,19.4 Z',
        ],
        [],
    ),
    'desktop_lyrics': (
        [],
        [
            'M 6.0,5.2 H 18.0 A 2.4,2.4 0 0 1 20.4,7.6 V 15.0 A 2.4,2.4 0 0 1 18.0,17.4 H 10.6 L 6.4,20.4 V 17.4 H 6.0 A 2.4,2.4 0 0 1 3.6,15.0 V 7.6 A 2.4,2.4 0 0 1 6.0,5.2 Z',
            'M 8.0,10.0 H 16.0',
            'M 8.0,13.2 H 13.2',
        ],
    ),
    'local_music': (
        ['M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 11.1,7.6 C 11.1,7.1 11.5,6.7 12,6.7 C 12.5,6.7 12.9,7.1 12.9,7.6 V 13.0 L 14.8,11.1 C 15.1,10.8 15.7,10.8 16.0,11.1 C 16.3,11.4 16.3,12.0 16.0,12.3 L 12.6,15.7 C 12.3,16.0 11.7,16.0 11.4,15.7 L 8.0,12.3 C 7.7,12.0 7.7,11.4 8.0,11.1 C 8.3,10.8 8.9,10.8 9.2,11.1 L 11.1,13.0 Z'],
        [],
    ),
    'settings': (
        [],
        [
            'M 12,8.8 A 3.2,3.2 0 1 0 12,15.2 A 3.2,3.2 0 1 0 12,8.8 Z',
            'M 19.4,15.0 A 1.65,1.65 0 0 0 19.7,16.8 L 19.8,16.9 A 2.0,2.0 0 0 1 16.9,19.8 L 16.8,19.7 A 1.65,1.65 0 0 0 15.0,19.4 A 1.65,1.65 0 0 0 14.0,20.9 V 21.1 A 2.0,2.0 0 0 1 10.0,21.1 V 21.0 A 1.65,1.65 0 0 0 8.9,19.5 A 1.65,1.65 0 0 0 7.1,19.8 L 7.0,19.9 A 2.0,2.0 0 0 1 4.1,17.0 L 4.2,16.9 A 1.65,1.65 0 0 0 4.5,15.1 A 1.65,1.65 0 0 0 3.0,14.1 H 2.9 A 2.0,2.0 0 0 1 2.9,10.1 H 3.0 A 1.65,1.65 0 0 0 4.5,9.0 A 1.65,1.65 0 0 0 4.2,7.2 L 4.1,7.1 A 2.0,2.0 0 0 1 7.0,4.2 L 7.1,4.3 A 1.65,1.65 0 0 0 8.9,4.6 H 9.0 A 1.65,1.65 0 0 0 10.0,3.1 V 2.9 A 2.0,2.0 0 0 1 14.0,2.9 V 3.0 A 1.65,1.65 0 0 0 15.0,4.5 A 1.65,1.65 0 0 0 16.8,4.2 L 16.9,4.1 A 2.0,2.0 0 0 1 19.8,7.0 L 19.7,7.1 A 1.65,1.65 0 0 0 19.4,8.9 V 9.0 A 1.65,1.65 0 0 0 20.9,10.0 H 21.1 A 2.0,2.0 0 0 1 21.1,14.0 H 21.0 A 1.65,1.65 0 0 0 19.4,15.0 Z',
        ],
    ),
    'theme_light': (
        ['M 12,8.0 A 4.0,4.0 0 1 0 12,16.0 A 4.0,4.0 0 1 0 12,8.0 Z'],
        [
            'M 12,3.4 V 5.2',
            'M 12,18.8 V 20.6',
            'M 3.4,12 H 5.2',
            'M 18.8,12 H 20.6',
            'M 5.9,5.9 L 7.2,7.2',
            'M 16.8,16.8 L 18.1,18.1',
            'M 18.1,5.9 L 16.8,7.2',
            'M 7.2,16.8 L 5.9,18.1',
        ],
    ),
    'theme_dark': (
        ['M 19.2,14.6 A 7.4,7.4 0 1 1 9.4,4.8 A 6.0,6.0 0 0 0 19.2,14.6 Z'],
        [],
    ),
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


def _render_svg_file(
    path: Path,
    filled: list[str],
    strokes: list[str],
    color: str,
) -> None:
    lines = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none">']
    for d in filled:
        lines.append(f'  <path d="{d}" fill="{color}" fill-rule="evenodd" clip-rule="evenodd" />')
    for d in strokes:
        lines.append(
            f'  <path d="{d}" stroke="{color}" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />'
        )
    lines.append('</svg>')
    path.write_text('\n'.join(lines) + '\n', encoding='utf-8', newline='\n')


def write_linux_svg_icons() -> None:
    icons_dir = ROOT / 'clients' / 'linux' / 'src' / 'coda_omni_linux' / 'assets' / 'icons'
    icons_dir.mkdir(parents=True, exist_ok=True)
    for name, (filled, strokes) in ICON_SPECS.items():
        _render_svg_file(icons_dir / f'{name}.svg', filled, strokes, '#8C8F98')
        _render_svg_file(icons_dir / f'{name}_active.svg', filled, strokes, '#F6F7FA')


def render_miniapp_tab_icon(kind: str, active: bool, out_path: Path) -> None:
    size = 256
    im = Image.new('RGBA', (size, size), (0, 0, 0, 0))
    dr = ImageDraw.Draw(im)
    col = (20, 21, 24, 255) if active else (138, 142, 152, 255)
    sw = int(round(1.9 * size / 24.0))

    def sc(v: float) -> float:
        return v * size / 24.0

    if kind == 'home':
        dr.polygon([(sc(12), sc(3.8)), (sc(3.8), sc(11.2)), (sc(20.2), sc(11.2))], fill=col)
        dr.rounded_rectangle([sc(5.6), sc(10.6), sc(18.4), sc(20.2)], radius=sc(1.8), fill=col)
        dr.rounded_rectangle([sc(10.0), sc(14.2), sc(14.0), sc(20.4)], radius=sc(1.0), fill=(0, 0, 0, 0))
    elif kind == 'search':
        dr.ellipse([sc(4.5), sc(4.5), sc(17.1), sc(17.1)], outline=col, width=sw)
        dr.line([sc(15.5), sc(15.5), sc(19.8), sc(19.8)], fill=col, width=sw)
    elif kind == 'player':
        dr.rounded_rectangle([sc(5.4), sc(9.6), sc(8.2), sc(19.2)], radius=sc(1.4), fill=col)
        dr.rounded_rectangle([sc(10.6), sc(5.2), sc(13.4), sc(19.2)], radius=sc(1.4), fill=col)
        dr.rounded_rectangle([sc(15.8), sc(8.0), sc(18.6), sc(19.2)], radius=sc(1.4), fill=col)
    elif kind == 'library':
        dr.rounded_rectangle([sc(4.4), sc(4.4), sc(19.6), sc(19.6)], radius=sc(2.6), outline=col, width=sw)
        dr.line([sc(8.4), sc(9.6), sc(15.6), sc(9.6)], fill=col, width=sw)
        dr.line([sc(8.4), sc(13.4), sc(13.6), sc(13.4)], fill=col, width=sw)

    im = im.resize((64, 64), Image.Resampling.LANCZOS)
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
    print('[OK] 已完成全平台极简矢量图标与官方平台 Logo 同步分发。')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
