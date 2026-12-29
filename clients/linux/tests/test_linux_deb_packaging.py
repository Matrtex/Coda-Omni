"""Linux .deb 打包结构与默认启动器入口离线回归测试：防止缺失 __main__.py 或启动器目标失配。"""

from __future__ import annotations

import io
import os
import runpy
import subprocess
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'tools'))

import build_linux_deb as deb_builder  # noqa: E402


class LinuxDebPackagingTest(unittest.TestCase):
    def test_module_main_entry_invokes_app_main(self) -> None:
        with mock.patch('coda_omni_linux.app.main', return_value=0) as mocked_main:
            with self.assertRaises(SystemExit) as ctx:
                runpy.run_module('coda_omni_linux', run_name='__main__')
        self.assertEqual(ctx.exception.code, 0)
        mocked_main.assert_called_once_with()

    def test_build_and_verify_linux_deb_packaged_entrypoint(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            deb_path = tmp_dir / 'Coda-Omni-test-Linux-amd64.deb'
            built = deb_builder.build_linux_deb('0.1.21', deb_path)
            self.assertEqual(built, deb_path)
            self.assertTrue(deb_path.is_file())

            # 校验 .deb 归档完整结构与默认启动器目标
            deb_builder.verify_linux_deb(deb_path)

            ar_entries = deb_builder.parse_ar_entries(deb_path.read_bytes())
            extract_root = tmp_dir / 'extracted'
            with tarfile.open(fileobj=io.BytesIO(ar_entries['data.tar.gz']), mode='r:gz') as tf:
                names = set(tf.getnames())
                self.assertIn('./opt/coda-omni/coda_omni_linux/__main__.py', names)
                self.assertIn('./usr/bin/coda-omni', names)
                self.assertIn('./usr/share/applications/coda-omni.desktop', names)

                launcher_member = tf.getmember('./usr/bin/coda-omni')
                self.assertTrue(launcher_member.mode & 0o111)
                launcher_text = tf.extractfile(launcher_member).read().decode('utf-8')  # type: ignore[union-attr]
                self.assertIn('exec python3 -m coda_omni_linux "$@"', launcher_text)

                for member in tf.getmembers():
                    if member.name.startswith('./opt/coda-omni/'):
                        rel = member.name.removeprefix('./')
                        target = extract_root / rel
                        target.parent.mkdir(parents=True, exist_ok=True)
                        extracted = tf.extractfile(member)
                        if extracted is not None:
                            target.write_bytes(extracted.read())

            # 从解包后的 /opt/coda-omni 隔离执行 python -m coda_omni_linux，验证不报缺失 __main__.py
            env = {k: v for k, v in os.environ.items() if k != 'PYTHONPATH'}
            env['PYTHONPATH'] = str(extract_root / 'opt' / 'coda-omni')
            probe_code = (
                'import runpy, unittest.mock; '
                'p = unittest.mock.patch("coda_omni_linux.app.main", return_value=0); '
                'm = p.start(); '
                'runpy.run_module("coda_omni_linux", run_name="__main__")'
            )
            proc = subprocess.run(
                [sys.executable, '-c', probe_code],
                env=env,
                cwd=str(tmp_dir),
                capture_output=True,
                text=True,
            )
            self.assertEqual(proc.returncode, 0, msg=f'stdout={proc.stdout}\nstderr={proc.stderr}')

            # 直接执行 python -m coda_omni_linux（不打桩），确认绝不出现缺少 __main__.py 错误
            direct = subprocess.run(
                [sys.executable, '-m', 'coda_omni_linux'],
                env=env,
                cwd=str(tmp_dir),
                capture_output=True,
                text=True,
            )
            self.assertNotIn('No module named coda_omni_linux.__main__', direct.stderr)
            self.assertNotIn('cannot be directly executed', direct.stderr)

    def test_verify_linux_deb_rejects_missing_main_py(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            good_deb = deb_builder.build_linux_deb('0.1.21', tmp_dir / 'good.deb')
            entries = deb_builder.parse_ar_entries(good_deb.read_bytes())

            # 从 data.tar.gz 中移除 __main__.py，构造回归缺陷包
            broken_data = io.BytesIO()
            with (
                tarfile.open(fileobj=io.BytesIO(entries['data.tar.gz']), mode='r:gz') as src_tf,
                tarfile.open(fileobj=broken_data, mode='w:gz') as dst_tf,
            ):
                for member in src_tf.getmembers():
                    if member.name == './opt/coda-omni/coda_omni_linux/__main__.py':
                        continue
                    extracted = src_tf.extractfile(member)
                    dst_tf.addfile(member, extracted)

            broken_deb = tmp_dir / 'broken.deb'
            broken_deb.write_bytes(
                deb_builder.AR_MAGIC
                + deb_builder._ar_entry('debian-binary', entries['debian-binary'], 0)
                + deb_builder._ar_entry('control.tar.gz', entries['control.tar.gz'], 0)
                + deb_builder._ar_entry('data.tar.gz', broken_data.getvalue(), 0)
            )
            with self.assertRaisesRegex(ValueError, r'__main__\.py'):
                deb_builder.verify_linux_deb(broken_deb)

    def test_build_linux_deb_fails_when_source_missing_main_py(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            fake_pkg = tmp_dir / 'clients' / 'linux' / 'src' / 'coda_omni_linux'
            fake_pkg.mkdir(parents=True)
            (fake_pkg / '__init__.py').write_text('"""pkg"""\n', encoding='utf-8')
            (fake_pkg / 'app.py').write_text('"""app"""\n', encoding='utf-8')
            with mock.patch.object(deb_builder, 'ROOT', tmp_dir):
                with self.assertRaisesRegex(FileNotFoundError, r'__main__\.py'):
                    deb_builder.build_linux_deb('0.1.21', tmp_dir / 'out.deb')


if __name__ == '__main__':
    unittest.main()
