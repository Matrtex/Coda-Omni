"""核对已构建的 iOS 和 macOS 应用包版本，防止生成的属性列表沿用默认值。"""

import argparse
import json
import plistlib
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def check_bundle(app: Path) -> None:
    if app.suffix != '.app' or not app.is_dir():
        raise SystemExit(f'未找到 Apple 应用包 {app}')
    folder = app / 'Contents' if (app / 'Contents').is_dir() else app
    with (folder / 'Info.plist').open('rb') as source:
        info = plistlib.load(source)
    version = json.loads((ROOT / 'package.json').read_bytes())['version']
    project = (ROOT / 'apple/project.yml').read_text(encoding='utf-8')
    build = re.search(r'^\s*CURRENT_PROJECT_VERSION:\s*"(\d+)"\s*$', project, re.MULTILINE)
    if not build:
        raise SystemExit('未找到 Apple 工程构建号')
    actual = (info.get('CFBundleShortVersionString'), info.get('CFBundleVersion'))
    expected = (version, build.group(1))
    if actual != expected:
        raise SystemExit(f'{app.name} 应用包版本不一致，期望 {expected}，实际 {actual}')
    print(f'[OK] {app.name} {version} ({build.group(1)})')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description='校验 Apple 应用包版本号与构建号')
    parser.add_argument('app', type=Path)
    check_bundle(parser.parse_args().app)
