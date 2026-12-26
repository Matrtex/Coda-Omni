"""从微信原生小程序主源 (miniapps/wechat) 自动派生支付宝与抖音原生小程序目标工程。"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WECHAT_DIR = ROOT / 'miniapps' / 'wechat'
ALIPAY_DIR = ROOT / 'miniapps' / 'alipay'
DOUYIN_DIR = ROOT / 'miniapps' / 'douyin'
BINARY_EXTS = {'.png', '.jpg', '.jpeg', '.webp', '.gif', '.ico'}

ALIPAY_EVENTS = {
    'bindtap=': 'onTap=',
    'catchtap=': 'catchTap=',
    'bindinput=': 'onInput=',
    'bindconfirm=': 'onConfirm=',
    'bindchange=': 'onChange=',
}


def transform_to_alipay_axml(wxml: str) -> str:
    text = wxml.replace('wx:for=', 'a:for=')
    text = text.replace('wx:key=', 'a:key=')
    text = text.replace('wx:if=', 'a:if=')
    text = text.replace('wx:elif=', 'a:elif=')
    text = text.replace('wx:else', 'a:else')
    for src, dst in ALIPAY_EVENTS.items():
        text = text.replace(src, dst)
    # 支付宝小程序模板中把注释里的“微信”替换为“支付宝”
    text = text.replace('微信小程序', '支付宝小程序')
    return text


def transform_to_douyin_ttml(wxml: str) -> str:
    text = re.sub(r'\bwx:(for|key|if|elif|else)\b', r'tt:\1', wxml)
    text = text.replace('微信小程序', '抖音小程序')
    return text


def build_alipay_app_json(wx_app_json: dict) -> str:
    win = wx_app_json.get('window', {})
    tab_list = wx_app_json.get('tabBar', {}).get('list', [])
    out = {
        'pages': wx_app_json.get('pages', []),
        'window': {
            'defaultTitle': win.get('navigationBarTitleText', 'Coda-Omni'),
            'titleBarColor': win.get('navigationBarBackgroundColor', '#0B0D14'),
            'backgroundColor': win.get('backgroundColor', '#0B0D14'),
        },
        'tabBar': {
            'textColor': wx_app_json.get('tabBar', {}).get('color', '#8E96A8'),
            'selectedColor': wx_app_json.get('tabBar', {}).get('selectedColor', '#2B6EF2'),
            'backgroundColor': wx_app_json.get('tabBar', {}).get('backgroundColor', '#111420'),
            'items': [
                {
                    'pagePath': item['pagePath'],
                    'name': item['text'],
                    **({'icon': item['iconPath']} if item.get('iconPath') else {}),
                    **({'activeIcon': item['selectedIconPath']} if item.get('selectedIconPath') else {}),
                }
                for item in tab_list
            ],
        },
    }
    return json.dumps(out, ensure_ascii=False, indent=2) + '\n'


def build_alipay_page_json(wx_page_json: dict) -> str:
    out = {
        'defaultTitle': wx_page_json.get('navigationBarTitleText', 'Coda-Omni'),
    }
    return json.dumps(out, ensure_ascii=False, indent=2) + '\n'


REFERENCE_NOTICE = (
    '本分支支持 [Windows 和 Android](../../README.md#支持平台)。此目录保留小程序参考工程，'
    '联调时请查阅 [Bridge API 契约](../../docs/bridge-api-contract.md)。\n\n'
)


def build_alipay_readme() -> str:
    return (
        '# Coda-Omni 支付宝原生小程序（自动派生）\n\n'
        f'{REFERENCE_NOTICE}'
        '> 本目录由 `python tools/build_miniapp_targets.py` 从 `miniapps/wechat/` 自动派生生成，请勿直接手工修改。\n\n'
        '- 纯原生 AXML / ACSS / JS 实现，零 `<web-view>` 套壳。\n'
        '- 通过 `utils/platform.js` 自动切换至 `my.request`、`my.getStorageSync` 与原生后台音频接口。\n'
        '- 请使用「支付宝小程序开发者工具」导入本目录调试，并连接自托管 Coda-Omni Bridge。\n'
    )


def build_douyin_readme() -> str:
    return (
        '# Coda-Omni 抖音原生小程序（自动派生）\n\n'
        f'{REFERENCE_NOTICE}'
        '> 本目录由 `python tools/build_miniapp_targets.py` 从 `miniapps/wechat/` 自动派生生成，请勿直接手工修改。\n\n'
        '- 纯原生 TTML / TTSS / JS 实现，零 `<web-view>` 套壳。\n'
        '- 通过 `utils/platform.js` 自动切换至 `tt.request`、`tt.getStorageSync` 与 `tt.getBackgroundAudioManager()`。\n'
        '- 请使用「抖音开发者工具」导入本目录调试，并连接自托管 Coda-Omni Bridge。\n'
    )


def collect_target_files(target: str) -> dict[str, str | bytes]:
    files: dict[str, str | bytes] = {}
    for src_path in sorted(WECHAT_DIR.rglob('*')):
        if not src_path.is_file():
            continue
        rel = src_path.relative_to(WECHAT_DIR).as_posix()
        if src_path.suffix.lower() in BINARY_EXTS:
            files[rel] = src_path.read_bytes()
            continue
        content = src_path.read_text(encoding='utf-8')

        if rel == 'README.md':
            files[rel] = build_alipay_readme() if target == 'alipay' else build_douyin_readme()
            continue
        if rel == 'sitemap.json':
            if target == 'douyin':
                continue
            continue
        if rel == 'project.config.json':
            if target == 'alipay':
                files['mini.project.json'] = (
                    json.dumps(
                        {
                            'format': 2,
                            'compileOptions': {
                                'component2': True,
                                'typescript': False,
                            },
                        },
                        ensure_ascii=False,
                        indent=2,
                    )
                    + '\n'
                )
            else:
                cfg = json.loads(content)
                cfg['description'] = 'Coda-Omni 抖音小程序原生工程配置'
                cfg['projectname'] = 'coda-omni-douyin'
                files['project.config.json'] = json.dumps(cfg, ensure_ascii=False, indent=2) + '\n'
            continue
        if rel == 'app.json':
            if target == 'alipay':
                files[rel] = build_alipay_app_json(json.loads(content))
            else:
                cfg = json.loads(content)
                cfg.pop('sitemapLocation', None)
                files[rel] = json.dumps(cfg, ensure_ascii=False, indent=2) + '\n'
            continue

        if rel.endswith('.wxml'):
            if target == 'alipay':
                files[rel[:-5] + '.axml'] = transform_to_alipay_axml(content)
            else:
                files[rel[:-5] + '.ttml'] = transform_to_douyin_ttml(content)
            continue

        if rel.endswith('.wxss'):
            dst_ext = '.acss' if target == 'alipay' else '.ttss'
            label = '支付宝小程序' if target == 'alipay' else '抖音小程序'
            files[rel[:-5] + dst_ext] = content.replace('微信小程序', label)
            continue

        if rel.endswith('.json') and rel.startswith('pages/'):
            if target == 'alipay':
                files[rel] = build_alipay_page_json(json.loads(content))
            else:
                files[rel] = content
            continue

        label = '支付宝小程序' if target == 'alipay' else '抖音小程序'
        files[rel] = content.replace('微信小程序', label)

    return files


def sync_target(target_dir: Path, expected: dict[str, str | bytes], check_only: bool) -> list[str]:
    diffs: list[str] = []
    if check_only:
        if not target_dir.exists():
            return [f'缺少自动派生目录: {target_dir.relative_to(ROOT).as_posix()}']
        actual_rels = {
            p.relative_to(target_dir).as_posix()
            for p in target_dir.rglob('*')
            if p.is_file()
        }
        expected_rels = set(expected.keys())
        for missing in sorted(expected_rels - actual_rels):
            diffs.append(f'派生文件缺失: {(target_dir / missing).relative_to(ROOT).as_posix()}')
        for extra in sorted(actual_rels - expected_rels):
            diffs.append(f'派生目录存在多余文件: {(target_dir / extra).relative_to(ROOT).as_posix()}')
        for rel in sorted(expected_rels & actual_rels):
            exp_val = expected[rel]
            if isinstance(exp_val, bytes):
                if (target_dir / rel).read_bytes() != exp_val:
                    diffs.append(f'派生二进制资源未同步（请运行 build_miniapp_targets.py）: {(target_dir / rel).relative_to(ROOT).as_posix()}')
            else:
                actual_text = (target_dir / rel).read_text(encoding='utf-8')
                if actual_text != exp_val:
                    diffs.append(f'派生文件未同步（请运行 build_miniapp_targets.py）: {(target_dir / rel).relative_to(ROOT).as_posix()}')
        return diffs

    if target_dir.exists():
        shutil.rmtree(target_dir)
    for rel, payload in expected.items():
        dst = target_dir / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(payload, bytes):
            dst.write_bytes(payload)
        else:
            dst.write_text(payload, encoding='utf-8', newline='\n')
    return diffs


def main() -> int:
    parser = argparse.ArgumentParser(description='派生支付宝与抖音原生小程序目标目录')
    parser.add_argument('--check', action='store_true', help='仅校验派生目录与微信主源是否同步一致')
    args = parser.parse_args()

    if not WECHAT_DIR.exists():
        print('[FAIL] 缺少微信主源目录 miniapps/wechat', file=sys.stderr)
        return 1

    alipay_files = collect_target_files('alipay')
    douyin_files = collect_target_files('douyin')

    diffs = []
    diffs.extend(sync_target(ALIPAY_DIR, alipay_files, args.check))
    diffs.extend(sync_target(DOUYIN_DIR, douyin_files, args.check))

    if args.check:
        if diffs:
            print('[FAIL] 小程序自动派生一致性检查未通过：')
            for d in diffs:
                print(f'  - {d}')
            return 1
        print('[OK] 支付宝与抖音小程序派生目录与微信主源完全一致。')
        return 0

    print(
        f'[OK] 已从 miniapps/wechat 成功派生 miniapps/alipay ({len(alipay_files)} 文件) '
        f'与 miniapps/douyin ({len(douyin_files)} 文件)。'
    )
    return 0


if __name__ == '__main__':
    sys.exit(main())
