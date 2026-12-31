"""Linux 原生 Debian/Ubuntu (.deb) 安装包纯 Python 构建器：跨平台生成含桌面菜单、品牌图标与可执行入口的标准安装包。"""

from __future__ import annotations

import io
import re
import tarfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
AR_MAGIC = b'!<arch>\n'
LAUNCHER_MODULE_RE = re.compile(r'python3\s+-m\s+([A-Za-z0-9_.]+)')


def _ar_entry(name: str, data: bytes, mtime: int) -> bytes:
    header = (
        f'{name:<16}'
        f'{mtime:<12}'
        f'{"0":<6}'
        f'{"0":<6}'
        f'{"100644":<8}'
        f'{len(data):<10}'
        '`\n'
    ).encode('ascii')
    pad = b'\n' if len(data) % 2 == 1 else b''
    return header + data + pad


def _add_bytes(tf: tarfile.TarFile, arcname: str, data: bytes, mode: int, mtime: int) -> None:
    info = tarfile.TarInfo(name=arcname)
    info.size = len(data)
    info.mode = mode
    info.mtime = mtime
    info.uid = 0
    info.gid = 0
    info.uname = 'root'
    info.gname = 'root'
    tf.addfile(info, io.BytesIO(data))


def parse_ar_entries(raw: bytes) -> dict[str, bytes]:
    """解析标准 Debian .deb (ar 归档) 内的成员文件名与字节内容。"""
    if not raw.startswith(AR_MAGIC):
        raise ValueError('无效的 .deb 归档：缺少 !<arch> 文件头')
    entries: dict[str, bytes] = {}
    offset = len(AR_MAGIC)
    while offset < len(raw):
        if offset + 60 > len(raw):
            raise ValueError('无效的 .deb 归档：ar 成员头被截断')
        header = raw[offset:offset + 60]
        if header[58:60] != b'`\n':
            raise ValueError('无效的 .deb 归档：ar 成员头结束标记异常')
        name = header[0:16].decode('ascii').strip().rstrip('/')
        size = int(header[48:58].decode('ascii').strip())
        offset += 60
        if offset + size > len(raw):
            raise ValueError(f'无效的 .deb 归档：成员 {name} 内容长度越界')
        entries[name] = raw[offset:offset + size]
        offset += size + (size % 2)
    return entries


def verify_linux_deb(deb_path: Path) -> None:
    """离线校验 .deb 归档结构、默认启动器与 Python 包执行入口（拦截缺失 __main__.py 等回归）。"""
    entries = parse_ar_entries(deb_path.read_bytes())
    if entries.get('debian-binary') != b'2.0\n':
        raise ValueError('无效的 .deb 归档：debian-binary 版本必须为 2.0')
    for required_ar in ('control.tar.gz', 'data.tar.gz'):
        if required_ar not in entries:
            raise ValueError(f'无效的 .deb 归档：缺少 {required_ar}')

    with tarfile.open(fileobj=io.BytesIO(entries['control.tar.gz']), mode='r:gz') as ctrl_tf:
        ctrl_names = set(ctrl_tf.getnames())
        for req in ('./control', './postinst'):
            if req not in ctrl_names:
                raise ValueError(f'.deb control.tar.gz 缺少必要文件: {req}')

    with tarfile.open(fileobj=io.BytesIO(entries['data.tar.gz']), mode='r:gz') as data_tf:
        data_names = set(data_tf.getnames())
        for req in (
            './usr/bin/coda-omni',
            './usr/share/applications/coda-omni.desktop',
            './opt/coda-omni/coda_omni_linux/__init__.py',
            './opt/coda-omni/coda_omni_linux/__main__.py',
            './opt/coda-omni/coda_omni_linux/app.py',
        ):
            if req not in data_names:
                raise ValueError(f'.deb data.tar.gz 缺少必要文件: {req}')

        launcher_member = data_tf.getmember('./usr/bin/coda-omni')
        if (launcher_member.mode & 0o111) == 0:
            raise ValueError('.deb 启动器 ./usr/bin/coda-omni 缺少可执行权限')
        launcher_fp = data_tf.extractfile(launcher_member)
        launcher_text = launcher_fp.read().decode('utf-8') if launcher_fp is not None else ''
        match = LAUNCHER_MODULE_RE.search(launcher_text)
        if not match:
            raise ValueError('.deb 启动器 ./usr/bin/coda-omni 未声明有效的 python3 -m 启动入口')
        module_rel = match.group(1).replace('.', '/')
        pkg_main = f'./opt/coda-omni/{module_rel}/__main__.py'
        mod_file = f'./opt/coda-omni/{module_rel}.py'
        if pkg_main not in data_names and mod_file not in data_names:
            raise ValueError(f'.deb 启动器目标 {match.group(1)} 缺少可执行入口: {pkg_main}')

        desktop_fp = data_tf.extractfile('./usr/share/applications/coda-omni.desktop')
        desktop_text = desktop_fp.read().decode('utf-8') if desktop_fp is not None else ''
        if 'Exec=/usr/bin/coda-omni' not in desktop_text:
            raise ValueError('.deb 桌面快捷方式未指向 /usr/bin/coda-omni')


def build_linux_deb(version: str, out_deb: Path) -> Path:
    """构建标准 Debian/Ubuntu (.deb) 安装包（内置 /opt/coda-omni、/usr/bin/coda-omni 与桌面快捷方式）。"""
    mtime = int(time.time())
    linux_src = ROOT / 'clients' / 'linux' / 'src' / 'coda_omni_linux'
    brand_png = ROOT / 'clients' / 'linux' / 'assets' / 'coda-omni.png'

    for required_src in ('__init__.py', '__main__.py', 'app.py'):
        if not (linux_src / required_src).is_file():
            raise FileNotFoundError(f'Linux 客户端源码缺少必要入口文件: {linux_src / required_src}')

    # 1. 构建 data.tar.gz
    data_buf = io.BytesIO()
    installed_size_bytes = 0
    with tarfile.open(fileobj=data_buf, mode='w:gz') as tf:
        for fp in sorted(linux_src.rglob('*')):
            if any(part in {'__pycache__', '.pytest_cache'} for part in fp.parts):
                continue
            if fp.is_file():
                rel = fp.relative_to(ROOT / 'clients' / 'linux' / 'src').as_posix()
                raw = fp.read_bytes()
                installed_size_bytes += len(raw)
                _add_bytes(tf, f'./opt/coda-omni/{rel}', raw, 0o644, mtime)

        launcher = (
            '#!/usr/bin/env sh\n'
            'export PYTHONPATH="/opt/coda-omni${PYTHONPATH:+:$PYTHONPATH}"\n'
            'exec python3 -m coda_omni_linux "$@"\n'
        ).encode('utf-8')
        _add_bytes(tf, './usr/bin/coda-omni', launcher, 0o755, mtime)

        desktop = (
            '[Desktop Entry]\n'
            'Type=Application\n'
            'Name=Coda-Omni\n'
            'Comment=跨平台纯净原生音乐客户端\n'
            'Exec=/usr/bin/coda-omni\n'
            'Icon=coda-omni\n'
            'Terminal=false\n'
            'Categories=AudioVideo;Audio;Music;Player;\n'
            'StartupNotify=true\n'
        ).encode('utf-8')
        _add_bytes(tf, './usr/share/applications/coda-omni.desktop', desktop, 0o644, mtime)

        if brand_png.exists():
            icon_raw = brand_png.read_bytes()
            installed_size_bytes += len(icon_raw)
            _add_bytes(tf, './usr/share/icons/hicolor/256x256/apps/coda-omni.png', icon_raw, 0o644, mtime)
    data_tar_gz = data_buf.getvalue()

    # 2. 构建 control.tar.gz
    installed_kb = max(128, installed_size_bytes // 1024)
    control_text = (
        'Package: coda-omni\n'
        f'Version: {version}\n'
        'Section: sound\n'
        'Priority: optional\n'
        'Architecture: all\n'
        f'Installed-Size: {installed_kb}\n'
        'Depends: python3 (>= 3.10), python3-gi, python3-pil, gir1.2-gtk-4.0, gir1.2-adw-1, gir1.2-gstreamer-1.0\n'
        'Maintainer: Coda-Omni Contributors <https://github.com/Matrtex/Coda-Omni>\n'
        'Homepage: https://github.com/Matrtex/Coda-Omni\n'
        'Description: Coda-Omni 原生全平台音乐客户端 (GTK4 + Libadwaita)\n'
        ' 零 WebView 高性能原生音乐播放器，内置多平台合规音源与液态玻璃视觉体系。\n'
    ).encode('utf-8')
    postinst = (
        '#!/bin/sh\n'
        'set -e\n'
        'command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q || true\n'
        'command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true\n'
    ).encode('utf-8')

    ctrl_buf = io.BytesIO()
    with tarfile.open(fileobj=ctrl_buf, mode='w:gz') as tf:
        _add_bytes(tf, './control', control_text, 0o644, mtime)
        _add_bytes(tf, './postinst', postinst, 0o755, mtime)
    ctrl_tar_gz = ctrl_buf.getvalue()

    # 3. 拼装标准 ar .deb 归档
    out_deb.parent.mkdir(parents=True, exist_ok=True)
    deb_bytes = (
        AR_MAGIC
        + _ar_entry('debian-binary', b'2.0\n', mtime)
        + _ar_entry('control.tar.gz', ctrl_tar_gz, mtime)
        + _ar_entry('data.tar.gz', data_tar_gz, mtime)
    )
    out_deb.write_bytes(deb_bytes)
    verify_linux_deb(out_deb)
    return out_deb


def main() -> int:
    import argparse

    parser = argparse.ArgumentParser(description='构建 Coda-Omni Linux .deb 原生安装包')
    parser.add_argument('--version', default='0.1.22', help='安装包版本号')
    parser.add_argument('--out', required=True, help='输出 .deb 文件路径')
    args = parser.parse_args()
    out_path = build_linux_deb(args.version, Path(args.out).resolve())
    print(f'[OK] 已生成 Linux 安装包: {out_path.name} ({out_path.stat().st_size / 1024:.1f} KB)')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
