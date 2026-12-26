"""只读检查实验客户端的 Windows x64 PE 导入，与正式打包器相同口径估算压缩体积。"""

from __future__ import annotations

import argparse
import hashlib
import json
import lzma
import re
import struct
import sys
import tempfile
from pathlib import Path

if __package__:
    from .build_windows import MAGIC, MANIFEST, ROOT, configure_stdio, make_payload, safe_print
else:
    from build_windows import MAGIC, MANIFEST, ROOT, configure_stdio, make_payload, safe_print

# Windows 10/11 提供 ucrtbase、msvcrt 和 msvcp_win，版本化 VC 运行时必须另外提供。
VC_RUNTIME = re.compile(r'(?:(?:vcruntime|msvc[pr]|vccorlib|vcomp|concrt|vcamp|mfcm?|atl)\d+\w*|ucrtbased)\.dll')
DOTNET_RUNTIME = {'mscoree.dll', 'clr.dll', 'coreclr.dll', 'clrjit.dll', 'hostfxr.dll', 'hostpolicy.dll'}


def inspect_pe(data: bytes) -> dict:
    """仅检查静态导入、延迟导入及 CLR 目录，无法判定运行时加载或传递依赖。"""
    if data[:2] != b'MZ':
        raise ValueError('缺少 DOS 文件头')
    pe, = struct.unpack_from('<I', data, 0x3C)
    signature, machine, count, optional_size = struct.unpack_from('<4sHH12xH', data, pe)
    optional = pe + 24
    if (signature, machine) != (b'PE\0\0', 0x8664) or struct.unpack_from('<H', data, optional)[0] != 0x20B:
        raise ValueError('仅支持 Windows x64 PE32+ 文件')
    directory_count, = struct.unpack_from('<I', data, optional + 108)
    if optional_size < 112 + directory_count * 8 or not 1 <= count <= 96:
        raise ValueError('PE 可选头或节数非法')
    sections = []
    for i in range(count):
        rva, length, raw = struct.unpack_from('<III', data, optional + optional_size + 40 * i + 12)
        if raw + length > len(data):
            raise ValueError('PE 节超出文件')
        sections.append((rva, length, raw))

    def locate(address: int, size: int) -> int:
        for rva, length, raw in sections:
            delta = address - rva
            if 0 <= delta <= length - size:
                return raw + delta
        raise ValueError('PE 数据目录或 DLL 名称地址越界')

    def directory(index: int) -> tuple[int, int]:
        if index >= directory_count:
            return 0, 0
        return struct.unpack_from('<II', data, optional + 112 + 8 * index)

    def imports(delayed: bool) -> list[str]:
        # 普通导入表的名称在描述符偏移 12，延迟导入表的名称在偏移 4。
        rva, size = directory(13 if delayed else 1)
        if not rva and not size:
            return []
        start = locate(rva, size)
        stride = 32 if delayed else 20
        names = set()
        for offset in range(start, start + size - stride + 1, stride):
            if not any(data[offset:offset + stride]):
                return sorted(names)
            if delayed and not (data[offset] & 1):
                raise ValueError('不支持旧式延迟导入表地址')
            name_rva, = struct.unpack_from('<I', data, offset + (4 if delayed else 12))
            name = locate(name_rva, 1)
            end = data.find(b'\0', name, name + 1024)
            if end <= name:
                raise ValueError('无效的 PE 导入名称')
            locate(name_rva, end - name + 1)
            names.add(data[name:end].decode('ascii').lower())
        raise ValueError('PE 导入表缺少结束标记')

    immediate = imports(False)
    delayed = imports(True)
    libraries = set(immediate + delayed)
    return {
        'raw_bytes': len(data),
        'sha256': hashlib.sha256(data).hexdigest(),
        'imports': immediate,
        'delay_imports': delayed,
        'clr_directory': any(directory(14)),
        'dotnet_imports': sorted(libraries & DOTNET_RUNTIME),
        'vc_runtime_imports': sorted(name for name in libraries if VC_RUNTIME.fullmatch(name)),
    }


def measure(client: Path, bridge: Path | None, stub: Path | None) -> dict:
    images = {'client': client.read_bytes()}
    if bridge:
        images['bridge'] = bridge.read_bytes()
    if stub:
        images['stub'] = stub.read_bytes()
        if images['stub'].endswith(MAGIC):
            raise ValueError('--stub 需要无载荷向导，不能使用已组装的 Full 或增量包')
    info = {key: inspect_pe(data) for key, data in images.items()}
    blocked = [
        key for key, pe in info.items()
        if pe['clr_directory'] or pe['dotnet_imports'] or pe['vc_runtime_imports']
    ]
    version = json.loads((ROOT / 'package.json').read_bytes())['version']
    with tempfile.TemporaryDirectory(prefix='coda-native-measure-') as tmp:
        root = Path(tmp)
        archive = root / 'payload.tar.xz'
        files = {}

        def payload_bytes(key: str, name: str) -> int:
            (root / name).write_bytes(images[key])
            files[name] = info[key]['sha256']
            manifest = {'version': version, 'files': files}
            (root / MANIFEST).write_bytes(json.dumps(manifest, sort_keys=True).encode())
            make_payload(root, archive, files, {})
            return archive.stat().st_size

        single_size = payload_bytes('client', 'CodaOmni.exe')
        combined_size = payload_bytes('bridge', 'coda-bridge.exe') if bridge else single_size

    # 仅求和，不调用 assemble、verify 或任何待测程序。
    trailer = hashlib.sha256().digest_size + struct.calcsize('<Q') + len(MAGIC)
    return {
        'pe': info,
        'runtime_flags': blocked,
        'client_xz_bytes': len(lzma.compress(images['client'], preset=6)),
        'client_tar_xz_with_manifest_bytes': single_size,
        'payload_tar_xz_with_manifest_bytes': combined_size,
        'estimated_setup_bytes': combined_size + len(images['stub']) + trailer if stub and bridge else None,
        'note': '仅含指定二进制和模拟清单，未计许可、附加资源及未来功能。静态检查无法覆盖动态加载和传递依赖。',
    }


def main() -> int:
    configure_stdio()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('client', type=Path, help='Release 实验客户端 x64 exe')
    parser.add_argument('--bridge', type=Path, help='可选的 Rust Bridge x64 exe')
    parser.add_argument('--stub', type=Path, help='可选的无载荷 Rust 安装向导 x64 exe')
    args = parser.parse_args()
    try:
        result = measure(args.client, args.bridge, args.stub)
    except (OSError, ValueError, struct.error, lzma.LZMAError) as error:
        safe_print(f'无法测量指定文件，{error}', file=sys.stderr)
        return 2
    safe_print(json.dumps(result, indent=2))
    return 1 if result['runtime_flags'] else 0


if __name__ == '__main__':
    sys.exit(main())
