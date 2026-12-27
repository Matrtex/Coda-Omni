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

_LEGACY_SIGNER_LINE_RE = re.compile(
    r'^\s*Signer\s+#(?P<index>\d+)\s+certificate\s+'
    r'(?P<field>DN|SHA-256 digest|SHA-1 digest|MD5 digest):\s*(?P<value>.*?)\s*$',
    re.IGNORECASE,
)
_SCHEME_SIGNER_LINE_RE = re.compile(
    r'^\s*(?P<scheme>V(?:1|2|3|3\.1))\s+Signer(?::|\s+#(?P<index>\d+):?)\s+certificate\s+'
    r'(?P<field>DN|SHA-256 digest|SHA-1 digest|MD5 digest):\s*(?P<value>.*?)\s*$',
    re.IGNORECASE,
)
_SUSPICIOUS_CERT_LINE_RE = re.compile(
    r'(?:certificate|signer|stamp|lineage|sha-?256\s+digest|does\s+not\s+verify)',
    re.IGNORECASE,
)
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
    """解析 apksigner verify --print-certs 输出，兼容新旧格式且仅允许存在唯一有效签名证书 SHA-256。"""
    seen_fields_by_scheme: dict[str, set[str]] = {}
    digests_by_scheme: dict[str, str] = {}
    dns_by_scheme: dict[str, str] = {}

    for raw_line in output.splitlines():
        line = raw_line.strip()
        if not line:
            continue

        legacy_match = _LEGACY_SIGNER_LINE_RE.match(line)
        scheme_match = None if legacy_match else _SCHEME_SIGNER_LINE_RE.match(line)
        if not legacy_match and not scheme_match:
            if _SUSPICIOUS_CERT_LINE_RE.search(line):
                raise ApkSignatureError(f'检测到非预期证书或签名者输出（可能包含多签、源戳或证书轮换）: {line}')
            continue

        if legacy_match:
            scheme = 'LEGACY'
            index = int(legacy_match.group('index'))
            field = legacy_match.group('field').lower()
            value = legacy_match.group('value').strip()
        else:
            assert scheme_match is not None
            scheme = scheme_match.group('scheme').upper()
            raw_index = scheme_match.group('index')
            index = int(raw_index) if raw_index is not None else 1
            field = scheme_match.group('field').lower()
            value = scheme_match.group('value').strip()

        if index != 1:
            raise ApkSignatureError(f'检测到多余或异常签名者序号 ({scheme} #{index}): {line}')

        fields = seen_fields_by_scheme.setdefault(scheme, set())
        if field in fields:
            raise ApkSignatureError(f'检测到同一签名方案内重复字段（可能存在多个签名者）: {line}')
        fields.add(field)

        if field == 'sha-256 digest':
            digest = value.lower()
            if not _HEX64_RE.fullmatch(digest):
                raise ApkSignatureError(f'证书 SHA-256 格式无效: {digest}')
            digests_by_scheme[scheme] = digest
        elif field == 'dn':
            dns_by_scheme[scheme] = value

    if not seen_fields_by_scheme or not digests_by_scheme:
        raise ApkSignatureError('未在 apksigner 输出中发现有效签名证书（缺失签名）')
    if 'LEGACY' in seen_fields_by_scheme and len(seen_fields_by_scheme) > 1:
        raise ApkSignatureError(f'检测到混杂的新旧格式异常签名输出: {sorted(seen_fields_by_scheme)}')
    if set(seen_fields_by_scheme.keys()) != set(digests_by_scheme.keys()):
        missing = sorted(set(seen_fields_by_scheme.keys()) - set(digests_by_scheme.keys()))
        raise ApkSignatureError(f'检测到缺少 SHA-256 摘要的不完整签名者信息: {missing}')

    unique_digests = set(digests_by_scheme.values())
    if len(unique_digests) != 1:
        raise ApkSignatureError(f'检测到多个不同签名证书 SHA-256: {sorted(unique_digests)}')
    if len(set(dns_by_scheme.values())) > 1:
        raise ApkSignatureError('检测到多个不同签名证书 DN，拒绝继续发布')

    return next(iter(unique_digests))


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
