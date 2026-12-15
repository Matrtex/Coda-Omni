"""从 RELEASE_NOTES.md 提取指定版本发布说明正文供 GitHub Releases 自动发版使用。"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def extract_notes(version: str) -> str:
    notes_path = ROOT / "RELEASE_NOTES.md"
    if not notes_path.is_file():
        return f"## Coda-Omni {version}\n\n详见仓库 README 与文档说明。\n"

    text = notes_path.read_text(encoding="utf-8")
    pattern = re.compile(rf"^##\s+(?:Coda-Omni\s+)?v?{re.escape(version)}\b.*$", re.MULTILINE)
    match = pattern.search(text)
    if not match:
        return f"## Coda-Omni {version}\n\n全平台原生音乐播放器宿主 {version} 正式发布。\n"

    start = match.start()
    next_heading = re.search(r"^##\s+", text[match.end() :], re.MULTILINE)
    end = match.end() + next_heading.start() if next_heading else len(text)
    section = text[start:end].strip()
    if section.endswith("---"):
        section = section[:-3].strip()
    return section + "\n"


def main() -> int:
    if len(sys.argv) < 3:
        print("用法: python tools/extract_release_notes.py <version> <out_path>", file=sys.stderr)
        return 1
    version = sys.argv[1].lstrip("vV")
    out_path = Path(sys.argv[2])
    out_path.write_text(extract_notes(version), encoding="utf-8", newline="\n")
    print(f"[OK] 已提取 {version} 发布说明至 {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
