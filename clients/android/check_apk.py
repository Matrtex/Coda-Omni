"""核对 Android APK 中图形与脚本库的 ABI、ELF 加载段及直接映射对齐。"""

import argparse
import struct
import zipfile
from pathlib import Path


TARGETS = {"arm64-v8a": (2, 183), "armeabi-v7a": (1, 40), "x86_64": (2, 62), "x86": (1, 3)}
EXPECTED = {"libquickjs.so", "libandroidx.graphics.path.so"}


def inspect_elf(data, abi):
    elf_class, machine = TARGETS[abi]
    if data[:6] != b"\x7fELF" + bytes([elf_class, 1]) or struct.unpack_from("<HH", data, 16) != (3, machine):
        raise ValueError(f"{abi}: ELF 类型、字节序或架构不匹配")
    wide = elf_class == 2
    start = struct.unpack_from("<Q" if wide else "<I", data, 32 if wide else 28)[0]
    size, count = struct.unpack_from("<HH", data, 54 if wide else 42)
    alignments = []
    for i in range(count):
        segment = struct.unpack_from("<IIQQQQQQ" if wide else "<IIIIIIII", data, start + i * size)
        if segment[0] == 1:
            offset, address = segment[2:4] if wide else segment[1:3]
            if wide and (address - offset) % 16384:
                raise ValueError(f"{abi}: LOAD 地址与文件偏移不同余")
            alignments.append(segment[-1])
    if not alignments or (wide and min(alignments) < 16384):
        raise ValueError(f"{abi}: LOAD 对齐不足 {alignments}")
    return alignments


def check_apk(path, required):
    found = {}
    with zipfile.ZipFile(path) as apk, path.open("rb") as raw:
        for entry in apk.infolist():
            if not entry.filename.startswith("lib/") or not entry.filename.endswith(".so"):
                continue
            _, abi, name = entry.filename.split("/")
            align = inspect_elf(apk.read(entry), abi)
            raw.seek(entry.header_offset + 26)
            offset = entry.header_offset + 30 + sum(struct.unpack("<HH", raw.read(4)))
            stored = entry.compress_type == zipfile.ZIP_STORED
            if stored and TARGETS[abi][0] == 2 and offset % 16384:
                raise ValueError(f"{entry.filename}: APK 数据未按 16 KiB 对齐")
            print(entry.filename, "LOAD", align, "ZIP", offset if stored else "compressed")
            found.setdefault(abi, set()).add(name)
    missing = {abi: EXPECTED - found.get(abi, set()) for abi in set(required) | found.keys()}
    if any(missing.values()):
        raise ValueError(f"缺少原生库 {missing}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("apk", type=Path)
    parser.add_argument("--abi", choices=TARGETS, action="append")
    args = parser.parse_args()
    check_apk(args.apk, args.abi or ["arm64-v8a", "armeabi-v7a", "x86_64"])
