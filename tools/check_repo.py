"""Coda-Omni 仓库自动化静态门禁脚本：校验目录边界、编码换行、单文件行数、中文文件头、防套壳红线与小程序派生一致性。"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# 允许存在的顶层业务目录与标准配置文件白名单
ALLOWED_TOP_DIRS = {
    '.git',
    '.github',
    '.vscode',
    'node_modules',
    '.coda-omni-data',
    'core',
    'server',
    'clients',
    'miniapps',
    'tools',
    'docs',
}

ALLOWED_TOP_FILES = {
    '.editorconfig',
    '.git',
    '.gitattributes',
    '.gitignore',
    '.prettierignore',
    '.prettierrc.json',
    'AGENTS.md',
    'CODE_OF_CONDUCT.md',
    'CONTRIBUTING.md',
    'LICENSE',
    'PRIVACY.md',
    'README.md',
    'RELEASE_NOTES.md',
    'SECURITY.md',
    'THIRD_PARTY_LICENSES.md',
    'TODO.md',
    'package.json',
    'package-lock.json',
    'tsconfig.base.json',
}

SOURCE_EXTS = {
    '.ts', '.tsx', '.js', '.jsx', '.mjs', '.cjs', '.css', '.py', '.kt', '.kts',
    '.cs', '.rs', '.ets', '.ux', '.wxml', '.wxss', '.axml', '.acss', '.ttml', '.ttss',
}
TEXT_EXTS = SOURCE_EXTS | {
    '.json', '.json5', '.yml', '.yaml', '.html', '.md', '.webmanifest', '.svg',
    '.xml', '.xaml', '.csproj', '.sln', '.toml', '.properties', '.desktop',
}
IGNORED_DIR_NAMES = {
    'node_modules', 'dist', 'build', 'bin', 'obj', 'target', '.gradle', '.git',
    '.coda-omni-data', '__pycache__', '.vite',
}

# 非 Web 原生客户端严禁出现的 WebView 套壳特征（正则匹配代码行，忽略注释）
FORBIDDEN_WEBVIEW_PATTERNS = [
    (re.compile(r'<\s*web-view\b', re.IGNORECASE), '<web-view> 套壳标签'),
    (re.compile(r'\b(?:I?Core)?WebView2(?:_[0-9]+)?\b'), 'WebView2 套壳控件'),
    (re.compile(r'\bWKWebView\b'), 'WKWebView 套壳控件'),
    (re.compile(r'\bandroid\.webkit\.WebView\b'), 'Android WebView 套壳控件'),
    (re.compile(r'\bWeb\s*\(\s*\{'), '鸿蒙 ArkUI Web 套壳组件'),
]

# 只有列出的隔离授权弹窗可以使用对应控件，继续禁止注入脚本、任意读取 Cookie 和开放原生对象。
AUTH_DIALOGS = {
    'clients/windows/NativeLab/src/online/plugin_web_auth_window.rs': 'WebView2 套壳控件',
    'clients/windows/NativeLab/src/online/plugin_web_auth_window/capture.rs': 'WebView2 套壳控件',
    'clients/windows/NativeLab/src/online/plugin_web_auth_window/pane.rs': 'WebView2 套壳控件',
    'clients/windows/CodaOmni.Windows/Views/Dialogs/PluginWebAuthWindow.cs': 'WebView2 套壳控件',
    'clients/android/app/src/main/kotlin/dev/codaomni/android/ui/components/PluginWebAuthDialog.kt':
        'Android WebView 套壳控件',
}
# 只有已声明 webLoginCookie 的隔离捕获实现可以调用 WebView2 Cookie 查询，仍按名称过滤。
AUTH_COOKIE_CAPTURE = {
    'clients/windows/NativeLab/src/online/plugin_web_auth_window/capture.rs',
}
AUTH_UNSAFE_ACCESS = re.compile(
    r'\b(?:ExecuteScript(?:Async)?|AddScriptToExecuteOnDocumentCreated(?:Async)?|AddHostObjectToScript|'
    r'getCookie|evaluateJavascript|addJavascriptInterface|loadDataWithBaseURL)\s*\('
)
AUTH_UNSAFE_COOKIE = re.compile(r'\bGetCookies(?:Async)?\s*\(')

# 主仓库严禁内置任何商业音乐平台接口域名（所有商业平台适配器须拆至外部独立插件包按需下载）
FORBIDDEN_COMMERCIAL_HOSTS = (
    'music.163.com',
    'interface.music.163.com',
    'interface3.music.163.com',
    'u.y.qq.com',
    'c.y.qq.com',
    'ssl.ptlogin2.qq.com',
    'login-user.kugou.com',
    'complexsearch.kugou.com',
    'mobilecdn.kugou.com',
    'kuwo.cn',
    'api.qishui.com',
    'amp-api.music.apple.com',
    'api.bilibili.com',
    'passport.bilibili.com',
)

FORBIDDEN_PLATFORM_ASSET_DIRS = (
    'assets/platforms',
    'public/platforms',
)

NATIVE_ONLY_ROOTS = {
    'miniapps',
}
NATIVE_CLIENT_SUBDIRS = {'windows', 'linux', 'android'}

MAX_SOURCE_LINES = 600


def should_skip(path: Path) -> bool:
    return any(part in IGNORED_DIR_NAMES for part in path.parts)


def is_native_only_file(rel_parts: tuple[str, ...]) -> bool:
    if not rel_parts:
        return False
    if rel_parts[0] in NATIVE_ONLY_ROOTS:
        return True
    if rel_parts[0] == 'clients' and len(rel_parts) >= 2 and rel_parts[1] in NATIVE_CLIENT_SUBDIRS:
        return True
    return False


def is_comment_line(stripped: str) -> bool:
    return (
        stripped.startswith('//')
        or stripped.startswith('/*')
        or stripped.startswith('*')
        or stripped.startswith('#')
        or stripped.startswith('<!--')
        or stripped.startswith('"""')
    )


def check_top_level_layout(errors: list[str]) -> None:
    for item in ROOT.iterdir():
        name = item.name
        if item.is_dir():
            if name not in ALLOWED_TOP_DIRS:
                errors.append(f'根目录存在未授权顶层目录（违反分类铁律）: {name}/')
        else:
            if name not in ALLOWED_TOP_FILES:
                errors.append(f'根目录存在未授权平铺文件: {name}')


def _extract_regex_version(path: Path, pattern: str) -> str:
    text = path.read_text(encoding='utf-8')
    m = re.search(pattern, text)
    return m.group(1) if m else ''


def check_workspace_versions(errors: list[str], expected_version: str | None = None) -> None:
    versions: dict[str, str] = {}
    json_pkg_paths = [
        ROOT / 'package.json',
        ROOT / 'core' / 'package.json',
        ROOT / 'server' / 'bridge' / 'package.json',
        ROOT / 'clients' / 'web' / 'package.json',
        ROOT / 'miniapps' / 'quickapp' / 'package.json',
        ROOT / 'miniapps' / 'harmonyos-atomic' / 'entry' / 'oh-package.json5',
    ]
    for p in json_pkg_paths:
        if not p.exists():
            errors.append(f'缺少必要配置文件: {p.relative_to(ROOT)}')
            continue
        data = json.loads(p.read_text(encoding='utf-8'))
        versions[str(p.relative_to(ROOT).as_posix())] = str(data.get('version', ''))

    qa_manifest = ROOT / 'miniapps' / 'quickapp' / 'src' / 'manifest.json'
    if qa_manifest.exists():
        versions['miniapps/quickapp/src/manifest.json'] = str(
            json.loads(qa_manifest.read_text(encoding='utf-8')).get('versionName', '')
        )
    hm_scope = ROOT / 'miniapps' / 'harmonyos-atomic' / 'AppScope' / 'app.json5'
    if hm_scope.exists():
        versions['miniapps/harmonyos-atomic/AppScope/app.json5'] = str(
            json.loads(hm_scope.read_text(encoding='utf-8')).get('app', {}).get('versionName', '')
        )

    regex_targets = [
        ('clients/windows/CodaOmni.Windows/CodaOmni.Windows.csproj', r'<Version>([^<]+)</Version>'),
        ('clients/linux/pyproject.toml', r'version\s*=\s*"([^"]+)"'),
        ('clients/linux/src/coda_omni_linux/__init__.py', r"__version__\s*=\s*'([^']+)'"),
        ('clients/android/app/build.gradle.kts', r'versionName\s*=\s*"([^"]+)"'),
        ('clients/android/wear/build.gradle.kts', r'versionName\s*=\s*"([^"]+)"'),
        ('miniapps/wechat/app.js', r"version:\s*'([^']+)'"),
        ('server/bridge/src/server.ts', r"version:\s*'([^']+)'"),
        ('server/bridge-rs/Cargo.toml', r'version\s*=\s*"([^"]+)"'),
    ]
    for rel_str, pattern in regex_targets:
        fpath = ROOT / rel_str
        if fpath.exists():
            versions[rel_str] = _extract_regex_version(fpath, pattern)

    unique = set(versions.values())
    if len(unique) > 1 or '' in unique:
        errors.append(f'全平台版本号不一致或存在缺失: {versions}')
    elif expected_version and next(iter(unique), '') != expected_version:
        errors.append(f'仓库版本号 {next(iter(unique))} 与目标发布版本号 {expected_version} 不一致')


def check_miniapp_sync(errors: list[str]) -> None:
    script = ROOT / 'tools' / 'build_miniapp_targets.py'
    if not script.exists():
        errors.append('缺少小程序多端自动派生脚本: tools/build_miniapp_targets.py')
        return
    proc = subprocess.run(
        [sys.executable, str(script), '--check'],
        capture_output=True,
        text=True,
        cwd=str(ROOT),
    )
    if proc.returncode != 0:
        detail = (proc.stdout or proc.stderr).strip()
        errors.append(f'小程序自动派生一致性校验失败:\n{detail}')

    # 校验快应用 manifest.json 引用的图标资产存在且有效
    qa_manifest = ROOT / 'miniapps' / 'quickapp' / 'src' / 'manifest.json'
    if qa_manifest.exists():
        data = json.loads(qa_manifest.read_text(encoding='utf-8'))
        icon_rel = str(data.get('icon', '')).lstrip('/')
        if icon_rel and not (ROOT / 'miniapps' / 'quickapp' / 'src' / icon_rel).is_file():
            errors.append(f'快应用 manifest.json 引用的图标不存在: miniapps/quickapp/src/{icon_rel}')


def check_source_files(errors: list[str]) -> int:
    checked = 0
    for path in ROOT.rglob('*'):
        if not path.is_file() or should_skip(path):
            continue
        ext = path.suffix.lower()
        if ext not in TEXT_EXTS:
            continue

        rel_path = path.relative_to(ROOT)
        rel = rel_path.as_posix()
        raw = path.read_bytes()

        # 1. 严禁 UTF-8 BOM
        if raw.startswith(b'\xef\xbb\xbf'):
            errors.append(f'文件包含 UTF-8 BOM（应为无 BOM UTF-8）: {rel}')

        # 2. 强制 LF 换行
        if b'\r\n' in raw:
            errors.append(f'文件包含 CRLF 换行符（必须统一 LF）: {rel}')

        try:
            text = raw.decode('utf-8')
        except UnicodeDecodeError as exc:
            errors.append(f'文件非有效 UTF-8 编码: {rel} ({exc})')
            continue

        if text and not text.endswith('\n'):
            errors.append(f'文件末尾缺少单换行符: {rel}')

        # 校验标准 JSON 文件合法性
        if ext == '.json':
            try:
                json.loads(text)
            except json.JSONDecodeError as exc:
                errors.append(f'JSON 语法解析失败: {rel} ({exc})')

        lines = text.splitlines()
        is_vendor = 'vendor' in path.parts
        if ext in SOURCE_EXTS and not is_vendor:
            checked += 1
            # 3. 业务源码体积红线 <= 600 行
            if len(lines) > MAX_SOURCE_LINES:
                errors.append(f'文件超过 {MAX_SOURCE_LINES} 行红线（当前 {len(lines)} 行）: {rel}')

            # 4. 检查首行是否存在中文模块职责说明注释
            if lines:
                first = lines[0].strip()
                has_comment = (
                    first.startswith('//')
                    or first.startswith('/*')
                    or first.startswith('"""')
                    or first.startswith('<!--')
                )
                has_cjk = any('\u4e00' <= ch <= '\u9fff' for ch in first)
                if not (has_comment and has_cjk):
                    errors.append(f'首行缺少简体中文模块职责说明注释: {rel}')

            # 5. 检查行尾多余空格
            for idx, line in enumerate(lines, start=1):
                if line.endswith(' ') or line.endswith('\t'):
                    errors.append(f'存在行尾多余空格: {rel}:{idx}')
                    break

            # 6. 非 Web 原生端严禁 WebView 套壳
            if is_native_only_file(rel_path.parts):
                for idx, line in enumerate(lines, start=1):
                    stripped = line.strip()
                    if not stripped or is_comment_line(stripped):
                        continue
                    allowed_control = AUTH_DIALOGS.get(rel)
                    if allowed_control and AUTH_UNSAFE_ACCESS.search(stripped):
                        errors.append(f'授权弹窗禁止脚本注入或开放原生对象: {rel}:{idx}')
                    if (
                        allowed_control
                        and rel not in AUTH_COOKIE_CAPTURE
                        and AUTH_UNSAFE_COOKIE.search(stripped)
                    ):
                        errors.append(f'授权弹窗禁止读取 Cookie: {rel}:{idx}')
                    for pattern, label in FORBIDDEN_WEBVIEW_PATTERNS:
                        if label != allowed_control and pattern.search(stripped):
                            errors.append(f'检测到违规 WebView 套壳（{label}）: {rel}:{idx}')

    return checked


def check_commercial_platform_isolation(errors: list[str]) -> None:
    """校验主仓库零内置商业音乐平台：禁止商业平台图标资产目录与商业接口域名残留。"""
    self_rel = 'tools/check_repo.py'
    for path in ROOT.rglob('*'):
        if should_skip(path):
            continue
        rel = path.relative_to(ROOT).as_posix()
        rel_lower = rel.lower()
        if path.is_file():
            for bad_dir in FORBIDDEN_PLATFORM_ASSET_DIRS:
                if f'/{bad_dir}/' in f'/{rel_lower}':
                    errors.append(f'禁止在主仓库打包商业音乐平台图标资产: {rel}')
                    break
            if path.name.lower().startswith('platform_') and path.suffix.lower() in {'.png', '.jpg', '.webp'}:
                errors.append(f'禁止在主仓库打包商业平台图标文件: {rel}')
            if rel != self_rel and path.suffix.lower() in SOURCE_EXTS and 'vendor' not in path.parts:
                try:
                    content = path.read_text(encoding='utf-8')
                except UnicodeDecodeError:
                    continue
                lower_content = content.lower()
                for host in FORBIDDEN_COMMERCIAL_HOSTS:
                    if host in lower_content:
                        errors.append(f'检测到主仓库源码残留商业平台接口域名 ({host}): {rel}')
                        break


def main() -> int:
    parser = argparse.ArgumentParser(description='Coda-Omni 仓库全量门禁与版本号校验')
    parser.add_argument('--expected-version', help='要求全端版本号严格等于指定版本（如 0.0.1）')
    args = parser.parse_args()

    errors: list[str] = []
    check_top_level_layout(errors)
    check_workspace_versions(errors, expected_version=args.expected_version)
    checked_count = check_source_files(errors)
    check_commercial_platform_isolation(errors)
    check_miniapp_sync(errors)

    if errors:
        print(f'[FAIL] Coda-Omni 仓库门禁检查未通过（共 {len(errors)} 项问题）：')
        for err in errors:
            print(f'  - {err}')
        return 1

    print(f'[OK] Coda-Omni 仓库门禁检查全部通过（已校验 {checked_count} 个业务源码文件，含全端版本、零商业内置与防套壳校验）。')
    return 0


if __name__ == '__main__':
    sys.exit(main())
