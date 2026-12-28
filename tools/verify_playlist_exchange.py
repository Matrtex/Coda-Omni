"""跨端统一歌单 JSON（v1）Schema 校验与双向往返验证脚本（Core/Web TS ↔ Linux Python ↔ 外部原生端产物）。"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
SCHEMA_PATH = ROOT / 'core' / 'schemas' / 'playlist-exchange.v1.schema.json'
FIXTURES_DIR = ROOT / 'core' / 'fixtures' / 'playlist-exchange'

sys.path.insert(0, str(ROOT / 'clients' / 'linux' / 'src'))
from coda_omni_linux.core.playlist_exchange import (  # noqa: E402
    PLAYLIST_EXCHANGE_SCHEMA,
    PLAYLIST_EXCHANGE_VERSION,
    decode_playlist_exchange,
    encode_all_playlists,
    encode_single_playlist,
    merge_playlists,
)

FORBIDDEN_MARKERS = (
    'SESSION=secret',
    'SUQzAwAAAA==',
    'should-be-removed',
    'tok-123',
    'ticket=',
    'Bearer ',
    'private.flac',
    'secret.flac',
    'stream.mp3',
    'stream.flac',
    'content://',
    'file://',
    '"localPath"',
    '"localUri"',
    '"audioBase64"',
    '"cookie"',
    'user:pass@',
    'X-Amz-Signature',
    'vkey=',
    '/Users/alice',
    '/storage/emulated',
    'eyJhbGciOiJIUzI1NiJ9',
    '/api/proxy/',
    'sig=deadbeef',
    'emptyAfterStrip',
)


def validate_v1_envelope(raw: str, label: str, expected_kind: str | None = None) -> dict[str, Any]:
    for marker in FORBIDDEN_MARKERS:
        if marker in raw:
            raise AssertionError(f'[{label}] 导出 JSON 残留禁止字段或凭据/音频/路径标记: {marker}')
    data = json.loads(raw)
    if not isinstance(data, dict):
        raise AssertionError(f'[{label}] 根必须是 JSON 对象')
    if data.get('schema') != PLAYLIST_EXCHANGE_SCHEMA:
        raise AssertionError(f'[{label}] schema 不匹配: {data.get("schema")}')
    if data.get('schemaVersion') != PLAYLIST_EXCHANGE_VERSION:
        raise AssertionError(f'[{label}] schemaVersion 不匹配: {data.get("schemaVersion")}')
    kind = data.get('kind')
    if kind not in ('playlist', 'playlists'):
        raise AssertionError(f'[{label}] 非法 kind: {kind}')
    if expected_kind and kind != expected_kind:
        raise AssertionError(f'[{label}] 期望 kind={expected_kind}，实际 {kind}')
    if not isinstance(data.get('exportedAt'), int) or isinstance(data.get('exportedAt'), bool) or data['exportedAt'] < 0:
        raise AssertionError(f'[{label}] exportedAt 必须为非负整数')
    playlists = data.get('playlists')
    if not isinstance(playlists, list):
        raise AssertionError(f'[{label}] playlists 必须为数组')
    if kind == 'playlist' and len(playlists) != 1:
        raise AssertionError(f'[{label}] 单歌单导出 playlists 长度必须为 1')
    for pl in playlists:
        if not isinstance(pl, dict):
            raise AssertionError(f'[{label}] playlist 条目必须为对象')
        for req in ('id', 'title', 'createdAt', 'updatedAt', 'songs'):
            if req not in pl:
                raise AssertionError(f'[{label}] playlist 缺少必填字段 {req}')
        if not isinstance(pl['songs'], list):
            raise AssertionError(f'[{label}] playlist.songs 必须为数组')
        for song in pl['songs']:
            for req in ('id', 'sourceId', 'title'):
                if req not in song or not isinstance(song[req], str) or not song[req].strip():
                    raise AssertionError(f'[{label}] song 字段 {req} 必须为非空字符串: {song.get(req)!r}')
            skind = song.get('kind')
            if skind is not None and skind not in ('song', 'cloud', 'local'):
                raise AssertionError(f'[{label}] song.kind 非法: {skind}')
            cover = song.get('coverUrl')
            if cover is not None and not (str(cover).startswith('https://') or str(cover).startswith('http://')):
                raise AssertionError(f'[{label}] song.coverUrl 必须为纯净 http(s) URL: {cover}')
    return data


def run_node_core_roundtrip(input_path: Path, out_single: Path, out_all: Path) -> None:
    core_entry = ROOT / 'core' / 'dist' / 'src' / 'index.js'
    if not core_entry.is_file():
        raise FileNotFoundError(f'缺少已构建的核心产物，请先运行 npm run build:core: {core_entry}')
    script = (
        "import fs from 'node:fs';"
        f"import {{ decodePlaylistExchange, encodeSinglePlaylistExchange, encodeAllPlaylistsExchange }} from {json.dumps(core_entry.as_uri())};"
        f"const raw = fs.readFileSync({json.dumps(str(input_path))}, 'utf-8');"
        "const lists = decodePlaylistExchange(raw, 1735344000000);"
        f"fs.writeFileSync({json.dumps(str(out_single))}, encodeSinglePlaylistExchange(lists[0], 1735344000000), 'utf-8');"
        f"fs.writeFileSync({json.dumps(str(out_all))}, encodeAllPlaylistsExchange(lists, 1735344000000), 'utf-8');"
    )
    proc = subprocess.run(['node', '--input-type=module', '-e', script], capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(f'Node Core 往返失败:\n{proc.stderr or proc.stdout}')


def extract_signature(raw: str) -> list[tuple[str, str, str | None, list[tuple[str, str, str]]]]:
    lists = decode_playlist_exchange(raw, 1735344000000)
    return [
        (
            pl.id,
            pl.title,
            (
                f'{pl.cover_image.mime_type}:{pl.cover_image.width}x{pl.cover_image.height}:{pl.cover_image.data_base64}'
                if pl.cover_image is not None
                else None
            ),
            [(s.normalized_kind, s.source_id, s.id) for s in pl.songs],
        )
        for pl in lists
    ]


def verify_external_payload(
    path: Path,
    label: str,
    expected_sig: list[tuple[str, str, str | None, list[tuple[str, str, str]]]],
    expected_kind: str,
) -> None:
    raw = path.read_text(encoding='utf-8')
    validate_v1_envelope(raw, label, expected_kind=expected_kind)
    sig = extract_signature(raw)
    if sig != expected_sig:
        raise AssertionError(f'[{label}] 跨端往返签名不一致:\n  期望: {expected_sig}\n  实际: {sig}')


def main() -> int:
    parser = argparse.ArgumentParser(description='跨端统一歌单 JSON 双向往返校验')
    parser.add_argument('--check-file', action='append', default=[], help='额外校验指定端导出的 JSON 文件，格式 label:kind:path')
    parser.add_argument('--seed-out', default='', help='将合并后的全链路基准（含 cloud+大整数与清洗后旧样例）输出到此路径供原生端消费')
    args = parser.parse_args()

    # 1. 校验 Schema 文件与全部共用正向样例合法性
    schema = json.loads(SCHEMA_PATH.read_text(encoding='utf-8'))
    assert schema['properties']['schema']['const'] == PLAYLIST_EXCHANGE_SCHEMA
    assert schema['properties']['schemaVersion']['const'] == PLAYLIST_EXCHANGE_VERSION
    validate_v1_envelope((FIXTURES_DIR / 'v1-single-mixed.json').read_text(encoding='utf-8'), 'fixture-single', 'playlist')
    validate_v1_envelope((FIXTURES_DIR / 'v1-all-playlists.json').read_text(encoding='utf-8'), 'fixture-all', 'playlists')
    validate_v1_envelope((FIXTURES_DIR / 'v1-cloud-bigint-edge.json').read_text(encoding='utf-8'), 'fixture-cloud-bigint', 'playlist')
    validate_v1_envelope((FIXTURES_DIR / 'v1-custom-cover.json').read_text(encoding='utf-8'), 'fixture-custom-cover', 'playlist')

    # 2. 构造混合旧格式 + cloud/大整数 + 泄漏清洗 + 自选封面合并基线
    base = decode_playlist_exchange((FIXTURES_DIR / 'v1-single-mixed.json').read_text(encoding='utf-8'), 1735344000000)
    wpf = decode_playlist_exchange((FIXTURES_DIR / 'legacy-wpf-playlists.json').read_text(encoding='utf-8'), 1735344000000)
    web = decode_playlist_exchange((FIXTURES_DIR / 'legacy-web-local-playlists.json').read_text(encoding='utf-8'), 1735344000000)
    android = decode_playlist_exchange((FIXTURES_DIR / 'legacy-android-array.json').read_text(encoding='utf-8'), 1735344000000)
    cloud_edge = decode_playlist_exchange((FIXTURES_DIR / 'v1-cloud-bigint-edge.json').read_text(encoding='utf-8'), 1735344000000)
    leak_edge = decode_playlist_exchange((FIXTURES_DIR / 'legacy-bigint-and-leaks.json').read_text(encoding='utf-8'), 1735344000000)
    cover_edge = decode_playlist_exchange((FIXTURES_DIR / 'v1-custom-cover.json').read_text(encoding='utf-8'), 1735344000000)
    merged = merge_playlists(base, wpf + web + android + cloud_edge + leak_edge + cover_edge, 1735346000000).playlists

    py_single = encode_single_playlist(merged[0], 1735346000000)
    py_all = encode_all_playlists(merged, 1735346000000)
    validate_v1_envelope(py_single, 'linux-py-single', 'playlist')
    validate_v1_envelope(py_all, 'linux-py-all', 'playlists')
    if args.seed_out:
        Path(args.seed_out).write_text(py_all, encoding='utf-8')
    expected_all_sig = extract_signature(py_all)
    expected_single_sig = extract_signature(py_single)

    # 3. 双向往返：Python -> Node Core/Web -> Python
    with tempfile.TemporaryDirectory(prefix='coda-playlist-rt-') as td:
        td_path = Path(td)
        py_all_file = td_path / 'py-all.json'
        node_single_file = td_path / 'node-single.json'
        node_all_file = td_path / 'node-all.json'
        py_all_file.write_text(py_all, encoding='utf-8')
        run_node_core_roundtrip(py_all_file, node_single_file, node_all_file)

        verify_external_payload(node_single_file, 'core-ts-single', expected_single_sig, 'playlist')
        verify_external_payload(node_all_file, 'core-ts-all', expected_all_sig, 'playlists')

        back_py_all = encode_all_playlists(decode_playlist_exchange(node_all_file.read_text(encoding='utf-8'), 1735346000000), 1735346000000)
        assert extract_signature(back_py_all) == expected_all_sig

    # 4. 校验额外传入的原生端导出产物（Rust NativeLab / C# WPF / Kotlin Android）
    for spec in args.check_file:
        label, kind, raw_path = spec.split(':', 2)
        expected = expected_single_sig if kind == 'playlist' else expected_all_sig
        verify_external_payload(Path(raw_path), label, expected, kind)

    print(
        f'[OK] 跨端统一歌单 JSON（v1）Schema、cloud+大整数标识与双向往返校验通过'
        f'（核心样例 + TS↔Python 双向 + {len(args.check_file)} 项外部原生端产物）。'
    )
    return 0


if __name__ == '__main__':
    sys.exit(main())
