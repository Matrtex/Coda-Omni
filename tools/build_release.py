"""C 端极简发行打包脚本：每个平台仅生成 1 个开箱即用成品包，并支持发布期注入默认云端平台目录。"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def run_cmd(cmd: list[str], env: dict[str, str] | None = None) -> None:
    print(f'[RUN] {" ".join(cmd)}')
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)


def zip_dir(src_dir: Path, out_zip: Path) -> None:
    if out_zip.exists():
        out_zip.unlink()
    with zipfile.ZipFile(out_zip, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for file_path in sorted(src_dir.rglob('*')):
            if file_path.is_file():
                zf.write(file_path, file_path.relative_to(src_dir).as_posix())


def tar_gz_dir(src_dir: Path, out_tar: Path) -> None:
    if out_tar.exists():
        out_tar.unlink()
    with tarfile.open(out_tar, 'w:gz') as tf:
        for file_path in sorted(src_dir.rglob('*')):
            if any(part in {'__pycache__', '.pytest_cache', 'build', 'dist'} for part in file_path.parts):
                continue
            if file_path.is_file():
                tf.add(file_path, arcname=file_path.relative_to(src_dir).as_posix())


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open('rb') as fp:
        for chunk in iter(lambda: fp.read(65536), b''):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description='构建 Coda-Omni C 端每平台单一成品包')
    parser.add_argument('--out-dir', required=True, help='输出发行目录（建议放在仓库外）')
    parser.add_argument('--bootstrap-repo', default='', help='可选：发布期注入的默认云端音乐平台目录 URL')
    args = parser.parse_args()

    version = str(json.loads((ROOT / 'package.json').read_text(encoding='utf-8')).get('version', '0.0.1'))
    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    bootstrap_url = args.bootstrap_repo.strip() or env.get('CODA_BOOTSTRAP_REPO_URL', '').strip()
    if bootstrap_url:
        env['CODA_BOOTSTRAP_REPO_URL'] = bootstrap_url
        print(f'[INFO] 已注入发布期云端默认平台目录: {bootstrap_url}')
    else:
        print('[INFO] 未指定 --bootstrap-repo，构建纯净开源标准版（首次打开支持绑定目录）')

    # 1. 构建单文件 Rust 轻量音源引擎（内嵌至 Windows 单文件主程序）
    run_cmd(['cargo', 'build', '--release', '--manifest-path', 'server/bridge-rs/Cargo.toml'], env=env)

    # 2. Windows：仅 1 个开箱即用单文件 EXE（内置 .NET 运行时 + 内嵌 Rust 音源引擎）
    with tempfile.TemporaryDirectory(prefix='coda-win-pub-') as tmp:
        tmp_path = Path(tmp)
        run_cmd(
            [
                'dotnet',
                'publish',
                'clients/windows/CodaOmni.Windows/CodaOmni.Windows.csproj',
                '-c',
                'Release',
                '-r',
                'win-x64',
                '--self-contained',
                'true',
                '-p:PublishSingleFile=true',
                '-p:IncludeNativeLibrariesForSelfExtract=true',
                '-o',
                str(tmp_path),
                '-v',
                'quiet',
            ],
            env=env,
        )
        win_exe = out_dir / f'Coda-Omni-{version}-Windows-x64.exe'
        shutil.copy2(tmp_path / 'CodaOmni.exe', win_exe)

    # 3. Web / PWA：仅 1 个生产静态包
    npm_bin = 'npm.cmd' if os.name == 'nt' else 'npm'
    run_cmd([npm_bin, 'run', 'build:web'], env=env)
    web_zip = out_dir / f'Coda-Omni-{version}-Web.zip'
    zip_dir(ROOT / 'clients' / 'web' / 'dist', web_zip)

    # 4. Linux：仅 1 个原生 GTK4 发行包
    linux_tar = out_dir / f'Coda-Omni-{version}-Linux-x64.tar.gz'
    tar_gz_dir(ROOT / 'clients' / 'linux', linux_tar)

    # 5. 全平台小程序与轻应用：派生同步后打包为 1 个成品包
    run_cmd([sys.executable, 'tools/build_miniapp_targets.py'], env=env)
    mini_zip = out_dir / f'Coda-Omni-{version}-Miniapps.zip'
    zip_dir(ROOT / 'miniapps', mini_zip)

    # 6. 生成校验和清单
    artifacts = [win_exe, web_zip, linux_tar, mini_zip]
    lines = [f'{sha256_file(p)}  {p.name}' for p in artifacts]
    (out_dir / 'SHA256SUMS.txt').write_text('\n'.join(lines) + '\n', encoding='utf-8')

    print('\n[OK] C 端每平台单一成品包构建完成：')
    for p in artifacts:
        size_mb = p.stat().st_size / (1024 * 1024)
        print(f'  - {p.name} ({size_mb:.2f} MB)')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
