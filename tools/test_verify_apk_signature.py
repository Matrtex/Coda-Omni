"""验证 tools/verify_apk_signature.py 的正反例（新旧 apksigner 输出、缺失工具、异常退出、缺文件、缺签名、多签/源戳/轮换、证书不匹配）。"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import verify_apk_signature as verifier

GOOD_CERT = verifier.TRUSTED_CERT_SHA256['android']
OTHER_CERT = 'f' * 64
LEGACY_GOOD_STDOUT = (
    'Signer #1 certificate DN: CN=Coda-Omni, OU=OpenSource, O=Coda-Omni, L=Beijing, ST=Beijing, C=CN\n'
    f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
    'Signer #1 certificate SHA-1 digest: 3a1066ef3e530aa42311e7b8263cb96601395be5\n'
    'Signer #1 certificate MD5 digest: f48d099043d62013d16feb1cfc56741\n'
)
# 复现 GitHub Actions ubuntu-latest (build-tools 36+) 真实失败日志中的 apksigner verify --print-certs 输出格式。
V2_REAL_CI_STDOUT = (
    'V2 Signer: certificate DN: CN=Coda-Omni, OU=OpenSource, O=Coda-Omni, L=Beijing, ST=Beijing, C=CN\n'
    f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
    'V2 Signer: certificate SHA-1 digest: 3a1066ef3e530aa42311e7b8263cb96601395be5\n'
    'V2 Signer: certificate MD5 digest: f48d099043d62013d16feb1cfc56741\n'
)


class VerifyApkSignatureTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.android_apk = self.root / 'Coda-Omni-0.1.18-Android.apk'
        self.wear_apk = self.root / 'Coda-Omni-0.1.18-WearOS.apk'
        self.android_apk.write_bytes(b'PK\x03\x04android')
        self.wear_apk.write_bytes(b'PK\x03\x04wear')
        self.fake_tool = self.root / 'apksigner'
        self.fake_tool.write_text('stub', encoding='utf-8')

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_positive_legacy_pair_passes(self) -> None:
        ok = mock.Mock(returncode=0, stdout=LEGACY_GOOD_STDOUT, stderr='')
        with mock.patch.object(verifier.subprocess, 'run', return_value=ok):
            res = verifier.verify_release_pair(self.android_apk, self.wear_apk, apksigner=self.fake_tool)
        self.assertEqual(res, {'android': GOOD_CERT, 'wear': verifier.TRUSTED_CERT_SHA256['wear']})

    def test_positive_v36_scheme_prefixed_ci_format_passes(self) -> None:
        ok = mock.Mock(returncode=0, stdout=V2_REAL_CI_STDOUT, stderr='')
        with mock.patch.object(verifier.subprocess, 'run', return_value=ok):
            res = verifier.verify_release_pair(self.android_apk, self.wear_apk, apksigner=self.fake_tool)
        self.assertEqual(res, {'android': GOOD_CERT, 'wear': verifier.TRUSTED_CERT_SHA256['wear']})

    def test_positive_v36_multi_scheme_same_cert_passes(self) -> None:
        v2_and_v3 = (
            'V2 Signer: certificate DN: CN=Coda-Omni\n'
            f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
            'V3 Signer: certificate DN: CN=Coda-Omni\n'
            f'V3 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
        )
        self.assertEqual(verifier.parse_single_signer_sha256(v2_and_v3), GOOD_CERT)
        v1_numbered = (
            'V1 Signer #1: certificate DN: CN=Coda-Omni\n'
            f'V1 Signer #1: certificate SHA-256 digest: {GOOD_CERT}\n'
        )
        self.assertEqual(verifier.parse_single_signer_sha256(v1_numbered), GOOD_CERT)

    def test_missing_apksigner_fails_without_keytool_fallback(self) -> None:
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.find_apksigner(str(self.root / 'missing-apksigner'))
        with mock.patch.dict(os.environ, {'ANDROID_HOME': '', 'ANDROID_SDK_ROOT': ''}, clear=False):
            with mock.patch.object(verifier.shutil, 'which', return_value=None):
                with mock.patch.object(verifier.Path, 'is_dir', return_value=False):
                    with self.assertRaises(verifier.ApkSignatureError):
                        verifier.find_apksigner(None)

    def test_apksigner_nonzero_exit_or_oserror_fails(self) -> None:
        bad = mock.Mock(returncode=1, stdout=V2_REAL_CI_STDOUT, stderr='DOES NOT VERIFY')
        with mock.patch.object(verifier.subprocess, 'run', return_value=bad):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.android_apk, GOOD_CERT, self.fake_tool, 'Android')
        with mock.patch.object(verifier.subprocess, 'run', side_effect=OSError('exec error')):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.android_apk, GOOD_CERT, self.fake_tool, 'Android')

    def test_missing_or_empty_or_duplicate_apk_fails(self) -> None:
        self.wear_apk.unlink()
        ok = mock.Mock(returncode=0, stdout=V2_REAL_CI_STDOUT, stderr='')
        with mock.patch.object(verifier.subprocess, 'run', return_value=ok):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_release_pair(self.android_apk, self.wear_apk, apksigner=self.fake_tool)
        self.wear_apk.write_bytes(b'')
        with mock.patch.object(verifier.subprocess, 'run', return_value=ok):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_release_pair(self.android_apk, self.wear_apk, apksigner=self.fake_tool)
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.verify_release_pair(self.android_apk, self.android_apk, apksigner=self.fake_tool)

    def test_missing_signature_in_output_fails(self) -> None:
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256('Verifies\nVerified using v2 scheme (APK Signature Scheme v2): true\n')
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256('')

    def test_extra_signer_or_source_stamp_or_lineage_fails(self) -> None:
        cases = [
            (
                f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
                f'Signer #2 certificate SHA-256 digest: {OTHER_CERT}\n'
            ),
            (
                f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
                f'Source Stamp Signer certificate SHA-256 digest: {OTHER_CERT}\n'
            ),
            (
                f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
                'Signer #2 certificate DN: CN=Other\n'
            ),
            (
                f'V2 Signer: certificate DN: CN=Coda-Omni\n'
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                f'V2 Signer: certificate DN: CN=Other\n'
                f'V2 Signer: certificate SHA-256 digest: {OTHER_CERT}\n'
            ),
            (
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
            ),
            (
                f'V2 Signer #1: certificate SHA-256 digest: {GOOD_CERT}\n'
                f'V2 Signer #2: certificate SHA-256 digest: {OTHER_CERT}\n'
            ),
            (
                f'V1 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                f'V2 Signer: certificate SHA-256 digest: {OTHER_CERT}\n'
            ),
            (
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                f'Source Stamp: certificate SHA-256 digest: {OTHER_CERT}\n'
            ),
            (
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                'V3 Signer (minSdkVersion=28): certificate SHA-256 digest: '
                f'{GOOD_CERT}\n'
            ),
            (
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                'Signing Certificate Lineage:\n'
            ),
            (
                f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
            ),
            (
                f'V2 Signer: certificate SHA-256 digest: {GOOD_CERT}\n'
                'V1 Signer: certificate DN: CN=Partial\n'
            ),
        ]
        for sample in cases:
            with self.subTest(sample=sample):
                with self.assertRaises(verifier.ApkSignatureError):
                    verifier.parse_single_signer_sha256(sample)

    def test_mismatched_or_malformed_cert_fails(self) -> None:
        wrong_legacy = mock.Mock(
            returncode=0,
            stdout=f'Signer #1 certificate SHA-256 digest: {OTHER_CERT}\n',
            stderr='',
        )
        with mock.patch.object(verifier.subprocess, 'run', return_value=wrong_legacy):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.android_apk, GOOD_CERT, self.fake_tool, 'Android')
        wrong_v2 = mock.Mock(
            returncode=0,
            stdout=f'V2 Signer: certificate SHA-256 digest: {OTHER_CERT}\n',
            stderr='',
        )
        with mock.patch.object(verifier.subprocess, 'run', return_value=wrong_v2):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.wear_apk, GOOD_CERT, self.fake_tool, 'WearOS')
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256('V2 Signer: certificate SHA-256 digest: not-hex\n')


if __name__ == '__main__':
    unittest.main()
