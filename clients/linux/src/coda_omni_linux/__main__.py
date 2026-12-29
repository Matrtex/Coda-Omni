"""Coda-Omni Linux 原生客户端模块执行入口（供 python3 -m coda_omni_linux 与 .deb 启动器调用）。"""

from __future__ import annotations

from .app import main


if __name__ == '__main__':
    raise SystemExit(main())
