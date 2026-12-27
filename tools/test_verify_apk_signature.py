"""验证 tools/verify_apk_signature.py 的正反例（缺失工具、异常退出、缺文件、缺签名、多余签名、证书不匹配）。"""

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
GOOD_STDOUT = (
    'Signer #1 certificate DN: CN=Coda-Omni, OU=OpenSource, O=Coda-Omni, L=Beijing, ST=Beijing, C=CN\n'
    f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
    'Signer #1 certificate SHA-1 digest: 3a1066ef3e530aa42311e7b8263cb96601395be5\n'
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

    def test_positive_pair_passes(self) -> None:
        ok = mock.Mock(returncode=0, stdout=GOOD_STDOUT, stderr='')
        with mock.patch.object(verifier.subprocess, 'run', return_value=ok):
            res = verifier.verify_release_pair(self.android_apk, self.wear_apk, apksigner=self.fake_tool)
        self.assertEqual(res, {'android': GOOD_CERT, 'wear': verifier.TRUSTED_CERT_SHA256['wear']})

    def test_missing_apksigner_fails_without_keytool_fallback(self) -> None:
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.find_apksigner(str(self.root / 'missing-apksigner'))
        with mock.patch.dict(os.environ, {'ANDROID_HOME': '', 'ANDROID_SDK_ROOT': ''}, clear=False):
            with mock.patch.object(verifier.shutil, 'which', return_value=None):
                with mock.patch.object(verifier.Path, 'is_dir', return_value=False):
                    with self.assertRaises(verifier.ApkSignatureError):
                        verifier.find_apksigner(None)

    def test_apksigner_nonzero_exit_or_oserror_fails(self) -> None:
        bad = mock.Mock(returncode=1, stdout='', stderr='DOES NOT VERIFY')
        with mock.patch.object(verifier.subprocess, 'run', return_value=bad):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.android_apk, GOOD_CERT, self.fake_tool, 'Android')
        with mock.patch.object(verifier.subprocess, 'run', side_effect=OSError('exec error')):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.android_apk, GOOD_CERT, self.fake_tool, 'Android')

    def test_missing_or_empty_or_duplicate_apk_fails(self) -> None:
        self.wear_apk.unlink()
        ok = mock.Mock(returncode=0, stdout=GOOD_STDOUT, stderr='')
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

    def test_extra_signer_or_source_stamp_fails(self) -> None:
        two_signers = (
            f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
            f'Signer #2 certificate SHA-256 digest: {OTHER_CERT}\n'
        )
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256(two_signers)
        with_stamp = (
            f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
            f'Source Stamp Signer certificate SHA-256 digest: {OTHER_CERT}\n'
        )
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256(with_stamp)
        signer_two_dn = (
            f'Signer #1 certificate SHA-256 digest: {GOOD_CERT}\n'
            'Signer #2 certificate DN: CN=Other\n'
        )
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256(signer_two_dn)

    def test_mismatched_or_malformed_cert_fails(self) -> None:
        wrong = mock.Mock(returncode=0, stdout=f'Signer #1 certificate SHA-256 digest: {OTHER_CERT}\n', stderr='')
        with mock.patch.object(verifier.subprocess, 'run', return_value=wrong):
            with self.assertRaises(verifier.ApkSignatureError):
                verifier.verify_apk(self.android_apk, GOOD_CERT, self.fake_tool, 'Android')
        with self.assertRaises(verifier.ApkSignatureError):
            verifier.parse_single_signer_sha256('Signer #1 certificate SHA-256 digest: not-hex\n')


if __name__ == '__main__':
    unittest.main()
