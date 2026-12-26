"""构建 Windows x64 离线完整版、可校验的文件清单和可选的增量更新数据。"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
CRATES = {
    'server/bridge-rs': 'coda-bridge.exe',
    'clients/windows/NativeLab': 'CodaOmni.exe',
    'clients/windows/Installer': 'CodaOmniSetup.exe',
}
TARGET = 'x86_64-pc-windows-msvc'
MANIFEST = 'coda-manifest.json'
MAGIC = b'CODAFUL1'


def configure_stdio() -> None:
    """在 Windows 非 UTF-8 控制台下尽量切换为 UTF-8，避免中文日志触发编码异常。"""
    for stream in (sys.stdout, sys.stderr):
        reconfigure = getattr(stream, 'reconfigure', None)
        if callable(reconfigure):
            try:
                reconfigure(encoding='utf-8', errors='replace')
            except (AttributeError, OSError, ValueError):
                pass


def safe_print(*values: object, sep: str = ' ', end: str = '\n', file: Any = None, flush: bool = False) -> None:
    """输出日志并在窄字符集流上安全降级，避免 cp1252 等环境下抛出 UnicodeEncodeError。"""
    stream = sys.stdout if file is None else file
    text = sep.join(str(value) for value in values) + end
    try:
        stream.write(text)
    except UnicodeEncodeError:
        encoding = getattr(stream, 'encoding', None) or 'ascii'
        try:
            fallback = text.encode(encoding, errors='replace').decode(encoding, errors='replace')
        except LookupError:
            fallback = text.encode('ascii', errors='replace').decode('ascii')
        try:
            stream.write(fallback)
        except UnicodeEncodeError:
            stream.write(text.encode('ascii', errors='replace').decode('ascii'))
    if flush:
        stream.flush()


def digest(path: Path) -> str:
    with path.open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def hashes(folder: Path) -> dict[str, str]:
    return {
        path.relative_to(folder).as_posix(): digest(path)
        for path in sorted(folder.rglob('*'))
        if path.is_file() and path != folder / MANIFEST
    }


def make_payload(folder: Path, archive: Path, files: dict[str, str], previous: dict[str, str]) -> None:
    selected = [name for name, value in files.items() if previous.get(name) != value]
    selected.sort(key=lambda name: (Path(name).suffix, Path(name).name, name))
    with tarfile.open(archive, 'w:xz', format=tarfile.GNU_FORMAT, preset=6) as tar:
        for name in [MANIFEST, *selected]:
            path = folder / name
            info = tarfile.TarInfo(name)
            info.size = path.stat().st_size
            with path.open('rb') as source:
                tar.addfile(info, source)


def assemble(stub: Path, payload: Path, output: Path) -> None:
    with output.open('wb') as dest:
        for part in (stub, payload):
            with part.open('rb') as source:
                shutil.copyfileobj(source, dest)
        dest.write(bytes.fromhex(digest(payload)))
        dest.write(struct.pack('<Q', payload.stat().st_size))
        dest.write(MAGIC)


def verify(exe: Path, target: Path, expected: dict[str, str], base: Path | None = None) -> None:
    target.mkdir()
    cmd = [str(exe), f'/VERIFY={target}']
    if base:
        cmd.append(f'/BASE={base}')
    subprocess.run(cmd, check=True, timeout=180)
    if hashes(target) != expected:
        raise ValueError('安装器校验输出与输入包不一致')


def package(
    folder: Path, stub: Path, out: Path, version: str, previous: Path | None = None, *, native_lab: bool = False,
) -> list[Path]:
    # 卸载器由安装时单独生成，禁止把已安装目录当作打包源并改写其清单。
    if any(path.name.lower() == 'uninstall.exe' for path in folder.iterdir()):
        raise ValueError('打包源包含保留路径 Uninstall.exe，请使用干净的构建目录')
    out.mkdir(exist_ok=True, parents=True)
    product, exe = ('CodaNativeLab', 'CodaNativeLab.exe') if native_lab else ('Coda-Omni', 'CodaOmni.exe')
    prefix = f'{product}-{version}-Windows-x64'
    full = out / f'{prefix}-Full-Setup.exe'
    manifest = out / f'{prefix}-manifest.json'
    files = hashes(folder)
    manifest.write_bytes(json.dumps({'version': version, 'files': files}, sort_keys=True).encode())
    shutil.copyfile(manifest, folder / MANIFEST)
    outputs = [full, manifest]
    with tempfile.TemporaryDirectory(prefix='coda-offline-') as work:
        temp = Path(work)
        payload = temp / 'payload.tar.xz'
        make_payload(folder, payload, files, {})
        assemble(stub, payload, full)
        unpacked = temp / '完整安装验证'
        verify(full, unpacked, files)
        if digest(unpacked / MANIFEST) != digest(manifest):
            raise ValueError('安装清单不一致')
        # 以真实安装器验证缺少未变化文件时的重建路径，无需访问用户安装目录。
        test_base = dict(files)
        test_base.pop(exe)
        make_payload(folder, payload, files, test_base)
        test_patch = temp / 'test-update.exe'
        assemble(stub, payload, test_patch)
        verify(test_patch, temp / '增量验证', files, unpacked)
        if previous and previous.is_file():
            old = json.loads(previous.read_bytes())
            if old['version'] != version and isinstance(old.get('files'), dict):
                make_payload(folder, payload, files, old['files'])
                if payload.stat().st_size + stub.stat().st_size + 48 < full.stat().st_size:
                    patch = out / f'{prefix}-from-{digest(previous)}.codadelta'
                    assemble(stub, payload, patch)
                    outputs.append(patch)
    for output in outputs:
        safe_print(f'{output.name}  {output.stat().st_size / 1_000_000:.2f} MB')
    return outputs


def bundle_notices(app: Path, crates: tuple[str, ...] = tuple(CRATES)) -> None:
    # 从锁定的依赖版本收集许可原文，并保留对应源码下载位置，便于离线查阅和复核。
    packages = {}
    for location in crates:
        raw = subprocess.check_output([
            'cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', TARGET,
            '--manifest-path', f'{location}/Cargo.toml',
        ], cwd=ROOT)
        for package_info in json.loads(raw)['packages']:
            if package_info['source']:
                packages[package_info['id']] = package_info
    lines = ['Coda-Omni Windows x64 · Rust 构建依赖与第三方许可', '']
    for _, item in sorted(packages.items()):
        name, version = item['name'], item['version']
        lines.extend([f"{name} {version}    {item['license']}",
                      f'https://crates.io/api/v1/crates/{name}/{version}/download'])
        for path in sorted(Path(item['manifest_path']).parent.iterdir()):
            if path.is_file() and path.name.upper().startswith(('LICENSE', 'LICENCE', 'NOTICE', 'COPYING')):
                lines.extend([path.name, path.read_text(encoding='utf-8', errors='replace')])
        lines.append('')
    (app / 'RUST-NOTICES.txt').write_bytes('\n'.join(lines).encode())


def build_windows(
    out: Path, previous: Path | None = None, run_tests: bool = False, build_env: dict[str, str] | None = None,
) -> list[Path]:
    version = json.loads((ROOT / 'package.json').read_bytes())['version']
    with tempfile.TemporaryDirectory(prefix='coda-win-full-') as work:
        app = Path(work) / 'app'
        binaries = {}
        env = (os.environ if build_env is None else build_env).copy()
        # 仅为目标平台静态链接 VC 运行库，宿主过程宏须保留动态链接。
        env['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS'] = '-C target-feature=+crt-static'
        app.mkdir()
        for location, name in CRATES.items():
            args = ['--target', TARGET, '--locked', '--manifest-path', f'{location}/Cargo.toml']
            if run_tests:
                subprocess.run(['cargo', 'test', *args, '--', '--test-threads=1'], cwd=ROOT, check=True, env=env)
            subprocess.run(['cargo', 'build', '--release', *args], cwd=ROOT, check=True, env=env)
            binaries[name] = ROOT / location / 'target' / TARGET / 'release' / name
        if run_tests:
            # 用实际发布的子进程测试离线插件、会话隔离、分页和异常退出，不依赖 GPU 或扬声器。
            bridge_env = {**env, 'TEST_LAB_BRIDGE': str(binaries['coda-bridge.exe'])}
            subprocess.run(['cargo', 'test', '--locked', '--target', TARGET,
                            '--manifest-path', 'clients/windows/NativeLab/Cargo.toml',
                            'online::tests::', '--', '--ignored', '--test-threads=1'],
                           cwd=ROOT, check=True, env=bridge_env)
            for unit in ('core/native', 'core/library'):
                subprocess.run(['cargo', 'test', '--locked', '--target', TARGET,
                                '--manifest-path', f'{unit}/Cargo.toml'], cwd=ROOT, check=True, env=env)
        # 正式包只分发播放器与桥接，音频引擎和曲库已静态链接至播放器。
        if __package__:
            from .measure_native_lab import inspect_pe
            from .build_native_lab import check_brand_icon
        else:
            from measure_native_lab import inspect_pe
            from build_native_lab import check_brand_icon
        for name, binary in binaries.items():
            info = inspect_pe(binary.read_bytes())
            if info['clr_directory'] or info['dotnet_imports'] or info['vc_runtime_imports']:
                raise ValueError(f'{name} 带有额外运行库依赖')
        check_brand_icon(binaries['CodaOmni.exe'], 101)
        check_brand_icon(binaries['CodaOmniSetup.exe'], 1)
        stub = binaries.pop('CodaOmniSetup.exe')
        for name, source in binaries.items():
            shutil.copyfile(source, app / name)
        for doc in ('LICENSE', 'THIRD_PARTY_LICENSES.md', 'PRIVACY.md'):
            shutil.copyfile(ROOT / doc, app / doc)
        bundle_notices(app)
        return package(app, stub, out.resolve(), version, previous)


if __name__ == '__main__':
    configure_stdio()
    parser = argparse.ArgumentParser(description='打包并验证 Windows x64 Full 离线安装程序')
    parser.add_argument('--out-dir', type=Path, required=True)
    parser.add_argument('--previous-manifest', type=Path)
    parser.add_argument('--test', action='store_true')
    options = parser.parse_args()
    build_windows(options.out_dir, options.previous_manifest, options.test)
