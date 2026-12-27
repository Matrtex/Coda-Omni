"""严格校验 Coda-Omni 正式发布 Android 与 Wear OS APK 的 apksigner 签名与可信证书 SHA-256 基线。"""

from __future__ import annotations

import argparse
import hmac
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

# 官方 v0.1.17 正式发布 APK 核验后固定的可信发布签名证书 SHA-256 基线（仅公有证书指纹，非密钥）。
# Android APK (v0.1.17) SHA-256: b009513e37156ed40608bbeaa9b0d653140fbdcf02b842cb7fc13b95506c18a4
# Wear OS APK (v0.1.17) SHA-256: 53919d4e5f959da05cb5d73ff000e595ffe603a5d5820c6bdd2a72216c941d4e
TRUSTED_CERT_SHA256: dict[str, str] = {
    'android': '156b8a6db74a77309f65e786040766edd7c8fb1b479c07dc6acc5dc0c50df2e5',
    'wear': '156b8a6db74a77309f65e786040766edd7c8fb1b479c07dc6acc5dc0c50df2e5',
}

_SIGNER_INDEX_RE = re.compile(r'^\s*Signer\s+#(\d+)\b', re.IGNORECASE)
_SIGNER_SHA256_RE = re.compile(
    r'^\s*Signer\s+#(\d+)\s+certificate\s+SHA-256\s+digest:\s*([0-9a-fA-F]+)\s*$',
    re.IGNORECASE,
)
_ANY_CERT_SHA256_RE = re.compile(r'certificate\s+SHA-256\s+digest:', re.IGNORECASE)
_HEX64_RE = re.compile(r'^[0-9a-f]{64}$')


class ApkSignatureError(RuntimeError):
    """APK 签名核验失败异常。"""


def _version_sort_key(path: Path) -> tuple[tuple[int, str], ...]:
    parts: list[tuple[int, str]] = []
    for token in re.split(r'[.-]', path.parent.name):
        if token.isdigit():
            parts.append((int(token), ''))
        else:
            parts.append((0, token))
    return tuple(parts)


def find_apksigner(explicit: str | None = None) -> Path:
    """严格定位 apksigner 可执行文件；缺失时立即报错，严禁回退 keytool。"""
    candidate = explicit if explicit is not None else os.environ.get('APKSIGNER')
    if candidate is not None:
        path = Path(candidate)
        if not path.is_file():
            raise ApkSignatureError(f'指定的 apksigner 不存在或非文件: {candidate}')
        return path

    names = ['apksigner.bat', 'apksigner'] if os.name == 'nt' else ['apksigner']
    sdk_roots: list[Path] = []
    for env_key in ('ANDROID_HOME', 'ANDROID_SDK_ROOT'):
        val = os.environ.get(env_key, '').strip()
        if val:
            sdk_roots.append(Path(val))
    sdk_roots.append(Path('/usr/local/lib/android/sdk'))

    found: list[Path] = []
    for sdk in sdk_roots:
        bt = sdk / 'build-tools'
        if not bt.is_dir():
            continue
        for child in bt.iterdir():
            if not child.is_dir():
                continue
            for name in names:
                exe = child / name
                if exe.is_file():
                    found.append(exe)
                    break

    if found:
        found.sort(key=_version_sort_key)
        return found[-1]

    for name in names:
        which = shutil.which(name)
        if which:
            return Path(which)

    raise ApkSignatureError('未找到 apksigner 工具，拒绝在缺少正式验签工具时继续发布')


def parse_single_signer_sha256(output: str) -> str:
    """解析 apksigner verify --print-certs 输出，仅允许存在且仅存在 1 个有效签名证书 SHA-256。"""
    signer_indices: set[int] = set()
    digests_by_signer: dict[int, list[str]] = {}
    all_sha256_lines = 0

    for raw_line in output.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        idx_match = _SIGNER_INDEX_RE.match(line)
        if idx_match:
            signer_indices.add(int(idx_match.group(1)))
        if _ANY_CERT_SHA256_RE.search(line):
            all_sha256_lines += 1
            sha_match = _SIGNER_SHA256_RE.match(line)
            if not sha_match:
                raise ApkSignatureError(f'检测到非预期证书摘要行（可能包含多余签名或源戳）: {line}')
            idx = int(sha_match.group(1))
            digest = sha_match.group(2).lower()
            if not _HEX64_RE.fullmatch(digest):
                raise ApkSignatureError(f'证书 SHA-256 格式无效: {digest}')
            digests_by_signer.setdefault(idx, []).append(digest)

    if not signer_indices or all_sha256_lines == 0:
        raise ApkSignatureError('未在 apksigner 输出中发现有效签名证书（缺失签名）')
    if signer_indices != {1} or len(digests_by_signer) != 1 or 1 not in digests_by_signer:
        raise ApkSignatureError(f'检测到异常或多余签名者集合: {sorted(signer_indices)}')
    if len(digests_by_signer[1]) != 1 or all_sha256_lines != 1:
        raise ApkSignatureError(f'检测到重复或多余证书 SHA-256 摘要行（共 {all_sha256_lines} 条）')

    return digests_by_signer[1][0]


def verify_apk(
    apk_path: Path,
    expected_sha256: str,
    apksigner: Path,
    label: str = 'apk',
) -> str:
    """调用 apksigner verify --print-certs 校验单个 APK 并比对固定证书 SHA-256。"""
    expected = expected_sha256.strip().lower()
    if not _HEX64_RE.fullmatch(expected):
        raise ApkSignatureError(f'{label} 预期证书 SHA-256 基线格式无效')
    if not apk_path.is_file():
        raise ApkSignatureError(f'{label} APK 文件缺失: {apk_path}')
    if apk_path.stat().st_size <= 0:
        raise ApkSignatureError(f'{label} APK 文件为空: {apk_path}')

    try:
        proc = subprocess.run(
            [str(apksigner), 'verify', '--print-certs', str(apk_path)],
            capture_output=True,
            text=True,
            check=False,
        )
    except OSError as exc:
        raise ApkSignatureError(f'执行 apksigner 失败 ({label}): {exc}') from exc

    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or '').strip().splitlines()
        summary = detail[0] if detail else f'退出码 {proc.returncode}'
        raise ApkSignatureError(f'apksigner 验签失败 ({label}, {apk_path.name}): {summary}')

    actual = parse_single_signer_sha256(proc.stdout)
    if not hmac.compare_digest(actual, expected):
        raise ApkSignatureError(
            f'{label} APK 签名证书不匹配 ({apk_path.name}): 实际 {actual} != 预期 {expected}'
        )
    return actual


def verify_release_pair(
    android_apk: Path,
    wear_apk: Path,
    apksigner: Path | None = None,
    expected_android: str | None = None,
    expected_wear: str | None = None,
) -> dict[str, str]:
    """同时核验最终手机 APK 与 Wear OS APK 各自签名与固定基线。"""
    tool = apksigner if apksigner is not None else find_apksigner()
    if android_apk.is_file() and wear_apk.is_file() and android_apk.resolve() == wear_apk.resolve():
        raise ApkSignatureError('手机与 Wear OS APK 指向同一文件，拒绝继续发布')

    android_cert = verify_apk(
        android_apk,
        expected_android or TRUSTED_CERT_SHA256['android'],
        tool,
        label='Android',
    )
    wear_cert = verify_apk(
        wear_apk,
        expected_wear or TRUSTED_CERT_SHA256['wear'],
        tool,
        label='WearOS',
    )
    return {'android': android_cert, 'wear': wear_cert}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description='严格校验最终发布 Android 与 Wear OS APK 的 apksigner 签名及可信证书 SHA-256 基线'
    )
    parser.add_argument('--android', type=Path, required=True, help='最终手机 APK 路径')
    parser.add_argument('--wear', type=Path, required=True, help='最终 Wear OS APK 路径')
    parser.add_argument('--apksigner', default=None, help='可选：显式指定 apksigner 路径')
    parser.add_argument('--expected-android-sha256', default=None, help='可选：覆盖 Android 预期证书 SHA-256（仅测试）')
    parser.add_argument('--expected-wear-sha256', default=None, help='可选：覆盖 Wear OS 预期证书 SHA-256（仅测试）')
    args = parser.parse_args(argv)

    try:
        tool = find_apksigner(args.apksigner)
        results = verify_release_pair(
            args.android,
            args.wear,
            apksigner=tool,
            expected_android=args.expected_android_sha256,
            expected_wear=args.expected_wear_sha256,
        )
    except ApkSignatureError as exc:
        print(f'[FAIL] APK 签名门禁未通过: {exc}', file=sys.stderr)
        return 1

    print(f'[OK] Android APK 验签通过 ({args.android.name}): cert-sha256={results["android"]}')
    print(f'[OK] WearOS  APK 验签通过 ({args.wear.name}): cert-sha256={results["wear"]}')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
