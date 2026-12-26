"""C 端全平台正式安装包构建脚本：生成 Windows 安装向导 Setup.exe、Linux .deb 安装包及 Web/小程序发行包。"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import zipfile
from pathlib import Path

from build_linux_deb import build_linux_deb
from build_windows import build_windows, configure_stdio, safe_print

ROOT = Path(__file__).resolve().parent.parent


def run_cmd(cmd: list[str], env: dict[str, str] | None = None) -> None:
    safe_print(f'[RUN] {" ".join(cmd)}')
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)


def zip_dir(src_dir: Path, out_zip: Path, compresslevel: int = 6) -> None:
    if out_zip.exists():
        out_zip.unlink()
    with zipfile.ZipFile(out_zip, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=compresslevel) as zf:
        for file_path in sorted(src_dir.rglob('*')):
            if file_path.is_file():
                zf.write(file_path, file_path.relative_to(src_dir).as_posix())


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open('rb') as fp:
        for chunk in iter(lambda: fp.read(65536), b''):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    configure_stdio()
    parser = argparse.ArgumentParser(description='构建 Coda-Omni 全平台正式安装包')
    parser.add_argument('--out-dir', required=True, help='输出发行目录（建议放在仓库外）')
    parser.add_argument('--bootstrap-repo', default='', help='可选：发布期注入的默认云端音乐平台目录 URL')
    args = parser.parse_args()

    version = str(json.loads((ROOT / 'package.json').read_text(encoding='utf-8')).get('version', '0.1.17'))
    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    env = os.environ.copy()
    bootstrap_url = args.bootstrap_repo.strip() or env.get('CODA_BOOTSTRAP_REPO_URL', '').strip()
    if bootstrap_url:
        env['CODA_BOOTSTRAP_REPO_URL'] = bootstrap_url
        safe_print(f'[INFO] 已注入发布期云端默认平台目录: {bootstrap_url}')
    else:
        safe_print('[INFO] 构建 Coda-Omni 全平台原生安装包（纯插件模式与热更新支持）')

    # 1. Windows 仅发离线完整版，依赖运行时随应用分发一次。
    win_artifacts = build_windows(out_dir, build_env=env)

    # 2. Linux 标准 Debian/Ubuntu (.deb) 原生安装包
    linux_deb = build_linux_deb(version, out_dir / f'Coda-Omni-{version}-Linux-amd64.deb')

    # 3. Web / PWA 生产安装包
    npm_bin = 'npm.cmd' if os.name == 'nt' else 'npm'
    run_cmd([npm_bin, 'run', 'build:web'], env=env)
    web_zip = out_dir / f'Coda-Omni-{version}-Web.zip'
    zip_dir(ROOT / 'clients' / 'web' / 'dist', web_zip)

    # 4. 全平台小程序与轻应用成品包
    run_cmd([sys.executable, 'tools/build_miniapp_targets.py'], env=env)
    mini_zip = out_dir / f'Coda-Omni-{version}-Miniapps.zip'
    zip_dir(ROOT / 'miniapps', mini_zip)

    # 5. 生成 SHA-256 校验清单
    artifacts = [*win_artifacts, linux_deb, web_zip, mini_zip]
    lines = [f'{sha256_file(p)}  {p.name}' for p in artifacts]
    (out_dir / 'SHA256SUMS.txt').write_text('\n'.join(lines) + '\n', encoding='utf-8')

    safe_print('\n[OK] Coda-Omni 全平台安装包构建完成：')
    for p in artifacts:
        size_mb = p.stat().st_size / (1024 * 1024)
        safe_print(f'  - {p.name} ({size_mb:.2f} MB)')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
