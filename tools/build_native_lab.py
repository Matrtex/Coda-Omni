"""构建独立 Windows 原生测试版并用安装引擎核对完整载荷与增量恢复。"""

from __future__ import annotations

import argparse
import ctypes as ct
import os
import shutil
import struct
import subprocess
import tomllib
from pathlib import Path

if __package__:
    from .build_windows import ROOT, TARGET, bundle_notices, configure_stdio, digest, package, safe_print
    from .measure_native_lab import inspect_pe
else:
    from build_windows import ROOT, TARGET, bundle_notices, configure_stdio, digest, package, safe_print
    from measure_native_lab import inspect_pe

LAB = ROOT / 'clients/windows/NativeLab'
TARGET_ROOT = LAB / 'target'
UNITS = {
    'clients/windows/NativeLab': ('CodaNativeLab.exe', TARGET_ROOT),
    'server/bridge-rs': ('coda-bridge.exe', ROOT / 'server/bridge-rs/target'),
    'clients/windows/Installer': ('CodaOmniSetup.exe', TARGET_ROOT / 'lab-setup'),
}


def check_brand_icon(image: Path, group: int) -> None:
    """逐帧检查 PE 内的图标目录和图像字节，数据映射不会执行被检查的程序。"""
    kernel = ct.WinDLL('kernel32', use_last_error=True)
    ptr, u32 = ct.c_void_p, ct.c_uint32
    kernel.LoadLibraryExW.argtypes, kernel.LoadLibraryExW.restype = (ct.c_wchar_p, ptr, u32), ptr
    kernel.FindResourceW.argtypes, kernel.FindResourceW.restype = (ptr, ptr, ptr), ptr
    kernel.LoadResource.argtypes, kernel.LoadResource.restype = (ptr, ptr), ptr
    kernel.SizeofResource.argtypes, kernel.SizeofResource.restype = (ptr, ptr), u32
    kernel.LockResource.argtypes, kernel.LockResource.restype = (ptr,), ptr
    kernel.FreeLibrary.argtypes = (ptr,)
    module = kernel.LoadLibraryExW(str(image.resolve()), None, 0x02 | 0x20)
    if not module:
        raise ct.WinError(ct.get_last_error())

    def resource(kind: int, number: int) -> bytes:
        info = kernel.FindResourceW(module, number, kind)
        handle = kernel.LoadResource(module, info) if info else None
        data = kernel.LockResource(handle) if handle else None
        if not data:
            raise ValueError(f'{image.name} 缺少图标资源 {kind}/{number}')
        return ct.string_at(data, kernel.SizeofResource(module, info))

    try:
        original = (LAB.parent / 'CodaOmni.Windows/Assets/app.ico').read_bytes()
        directory = resource(14, group)
        count = struct.unpack_from('<H', original, 4)[0]
        if not count or original[:6] != directory[:6] or len(directory) < 6 + count * 14:
            raise ValueError(f'{image.name} 的图标组与原版不一致')
        for i in range(count):
            src, dst = 6 + i * 16, 6 + i * 14
            size, start = struct.unpack_from('<II', original, src + 8)
            number = struct.unpack_from('<H', directory, dst + 12)[0]
            if (original[src:src + 12] != directory[dst:dst + 12]
                    or resource(3, number) != original[start:start + size]):
                raise ValueError(f'{image.name} 第 {i + 1} 档应用图标不匹配')
        safe_print(f'{image.name} 应用图标逐帧一致，共 {count} 档')
    finally:
        kernel.FreeLibrary(module)


def build(out: Path) -> None:
    version = tomllib.loads((LAB / 'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
    env = os.environ.copy()
    env['CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS'] = '-C target-feature=+crt-static'
    binaries = {}
    for location, (name, target) in UNITS.items():
        args = ['cargo', 'build', '--release', '--target', TARGET, '--locked', '--target-dir', str(target)]
        if location in ('clients/windows/Installer', 'clients/windows/NativeLab'):
            args.extend(['--features', 'native-lab'])
        subprocess.run(args, cwd=ROOT / location, env=env, check=True)
        path = target / TARGET / 'release' / ('CodaOmni.exe' if name == 'CodaNativeLab.exe' else name)
        info = inspect_pe(path.read_bytes())
        if info['clr_directory'] or info['dotnet_imports'] or info['vc_runtime_imports']:
            raise ValueError(f'{name} 带有额外运行库依赖')
        safe_print(name, info['raw_bytes'], info['sha256'])
        binaries[name] = path
    stub = binaries.pop('CodaOmniSetup.exe')
    app = out / 'app'
    app.mkdir(parents=True)
    for name, binary in binaries.items():
        shutil.copyfile(binary, app / name)
    for doc in ('LICENSE', 'PRIVACY.md', 'THIRD_PARTY_LICENSES.md'):
        shutil.copyfile(ROOT / doc, app / doc)
    for doc in ('README.md', 'AUDIT.md', 'GLASS.md'):
        shutil.copyfile(LAB / doc, app / doc)
    bundle_notices(app, tuple(UNITS))
    files = package(app, stub, out, version, native_lab=True)
    check_brand_icon(app / 'CodaNativeLab.exe', 101)
    check_brand_icon(files[0], 1)
    safe_print('Full SHA-256', digest(files[0]))


if __name__ == '__main__':
    configure_stdio()
    parser = argparse.ArgumentParser(description='构建与正式版隔离的 NativeLab x64 Full 测试包')
    parser.add_argument('--out-dir', type=Path, required=True, help='新的输出目录')
    build(parser.parse_args().out_dir.resolve())
