"""Linux 共享歌单 JSON 安全清洗辅助：拦截 URL userinfo、敏感查询参数与递归路径/签名/JWT 泄漏。"""

from __future__ import annotations

import math
import re
from typing import Any
from urllib.parse import unquote, urlsplit

PLAYLIST_EXCHANGE_MAX_BYTES = 16 * 1024 * 1024
PLAYLIST_EXCHANGE_MAX_DEPTH = 64

_SENSITIVE_KEYS = {
    'cookie', 'cookies', 'setcookie', 'authorization', 'auth', 'authkey', 'bearer', 'credential',
    'credentials', 'password', 'passwd', 'secret', 'session', 'sessionid', 'sid', 'headers',
    'ticket', 'token', 'accesstoken', 'refreshtoken', 'idtoken', 'authtoken', 'csrf', 'csrftoken',
    'apikey', 'privatekey', 'proxypassword', 'proxyusername', 'proxy', 'proxyhost', 'proxyport',
    'proxyurl', 'url', 'audiourl', 'streamurl', 'playurl', 'downloadurl', 'previewurl', 'proxiedurl',
    'mediaurl', 'signedurl', 'src', 'uri', 'audio', 'audiodata', 'audiobase64', 'blob', 'bytes',
    'encryption', 'localpath', 'localuri', 'locallrcpath', 'filepath', 'fullpath', 'abspath',
    'realpath', 'fspath', 'temppath', 'cachepath', 'lrcpath', 'lyricpath', 'path', 'dir', 'folder',
    'directory', 'filename', 'file', 'sig', 'sign', 'signature', 'vkey', 'hmac', 'mac', 'digest',
    'jwt', 'policy', 'expires', 'expire', 'wssecret', 'wstime', 'hdnts', 'hdnea', 'uin', 'guid',
    'referer', 'referrer', 'coverreferer', 'origin', 'useragent', 'oauth', 'nonce', 'key',
    'ossaccesskeyid', 'qsignature', 'qkeytime', 'qak', 'xamzsignature', 'xamzcredential',
    'xamzsecuritytoken', 'xamzdate', 'xamzexpires', 'xgoogsignature', 'xgoogcredential',
}

_SENSITIVE_QUERY_KEYS = {
    'sig', 'sign', 'signature', 'vkey', 'ticket', 'token', 'accesstoken', 'refreshtoken',
    'idtoken', 'authtoken', 'auth', 'authkey', 'key', 'apikey', 'secret', 'cookie', 'cookies',
    'setcookie', 'session', 'sessionid', 'sid', 'password', 'passwd', 'credential', 'credentials',
    'policy', 'expires', 'expire', 'hmac', 'mac', 'digest', 'jwt', 'bearer', 'csrf', 'csrftoken',
    'ossaccesskeyid', 'xamzsignature', 'xamzcredential', 'xamzsecuritytoken', 'xamzdate',
    'xamzexpires', 'xgoogsignature', 'xgoogcredential', 'qsignature', 'qkeytime', 'qak',
    'wssecret', 'wstime', 'hdnts', 'hdnea', 'uin', 'guid', 'authorization', 'proxy', 'oauth', 'nonce',
}

_JWT_RE = re.compile(r'\beyJ[A-Za-z0-9_-]{4,}\.eyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\b')
_WIN_DRIVE_RE = re.compile(r'^[a-zA-Z]:[\\/]')
_UNIX_ABS_RE = re.compile(
    r'^/(?:Users|home|storage|data|sdcard|var|tmp|etc|mnt|opt|private|Volumes|proc|sys|root|Library|System|Applications)/',
    re.I,
)
_AUDIO_EXT_RE = re.compile(r'\.(?:mp3|flac|m4a|wav|ogg|aac|wma|m3u8|mpd)(?:$|[?#])', re.I)


def _norm_token(key: str) -> str:
    return ''.join(ch.lower() for ch in key if ch.isalnum())


def is_sensitive_key(key: str) -> bool:
    norm = _norm_token(key)
    return (
        norm in _SENSITIVE_KEYS
        or norm.startswith(('xamz', 'xgoog', 'qsign'))
        or norm.endswith((
            'cookie', 'cookies', 'password', 'secret', 'token', 'signature', 'authkey', 'path', 'uri',
        ))
    )


def _is_sensitive_query_key(key: str) -> bool:
    norm = _norm_token(key)
    return (
        norm in _SENSITIVE_QUERY_KEYS
        or norm.startswith(('xamz', 'xgoog', 'qsign', 'oss'))
        or norm.endswith(('cookie', 'cookies', 'token', 'secret', 'password', 'signature', 'authkey'))
    )


def _has_sensitive_text_marker(value: str) -> bool:
    lower = value.lower()
    if any(
        token in lower
        for token in (
            'bearer ', 'basic ', 'ticket=', 'cookie=', 'access_token=', 'refresh_token=',
            'authorization=', 'x-amz-signature=', 'x-goog-signature=', 'ossaccesskeyid=',
            'wssecret=', 'hdnts=', 'hdnea=', 'vkey=', 'auth_key=', '/api/proxy/',
        )
    ):
        return True
    return bool(_JWT_RE.search(value))


def _has_sensitive_params(raw: str) -> bool:
    stripped = raw.lstrip('?#')
    if not stripped:
        return False
    for part in stripped.split('&'):
        if not part:
            continue
        rk, _, rv = part.partition('=')
        if _is_sensitive_query_key(unquote(rk.replace('+', ' '))) or _has_sensitive_text_marker(
            unquote(rv.replace('+', ' '))
        ):
            return True
    return False


def _looks_like_local_path(value: str) -> bool:
    trimmed = value.strip()
    if not trimmed:
        return False
    lower = trimmed.lower()
    if lower.startswith(('file://', 'content://', 'blob:', 'data:audio/', 'data:application/')):
        return True
    return (
        bool(_WIN_DRIVE_RE.match(trimmed))
        or trimmed.startswith('\\\\')
        or trimmed.startswith('~/')
        or '../' in trimmed
        or '..\\' in trimmed
        or bool(_UNIX_ABS_RE.match(trimmed))
    )


def clean_text(raw: Any, max_len: int) -> str:
    if not isinstance(raw, str):
        return ''
    return ''.join(ch for ch in raw if ord(ch) >= 0x20 and ord(ch) != 0x7F)[:max_len].strip()


def sanitize_portable_cover_url(raw: Any) -> str | None:
    if not isinstance(raw, str):
        return None
    trimmed = raw.strip()
    if (
        not trimmed
        or len(trimmed) > 2048
        or '\\' in trimmed
        or any(ord(ch) < 0x20 or ord(ch) == 0x7F for ch in trimmed)
    ):
        return None
    lower = trimmed.lower()
    if not lower.startswith(('https://', 'http://')):
        return None
    after_scheme = trimmed[trimmed.index('://') + 3 :]
    authority = re.split(r'[/?#]', after_scheme, maxsplit=1)[0]
    if not authority or '@' in authority or '%40' in authority.lower():
        return None
    try:
        parsed = urlsplit(trimmed)
    except ValueError:
        return None
    if parsed.scheme.lower() not in ('http', 'https') or not parsed.hostname or parsed.username or parsed.password:
        return None
    decoded_path = unquote(parsed.path or '')
    path_lower = decoded_path.lower()
    if any(
        marker in path_lower
        for marker in ('/api/proxy/', ';jsessionid=', ';token=', '/sig/', '/signature/', '/token/', '/ticket/')
    ) or _has_sensitive_text_marker(decoded_path):
        return None
    if _has_sensitive_params(parsed.query) or _has_sensitive_params(parsed.fragment) or _has_sensitive_text_marker(trimmed):
        return None
    return trimmed


def _is_sensitive_string_value(value: str) -> bool:
    trimmed = value.strip()
    if not trimmed:
        return False
    if _looks_like_local_path(trimmed) or _has_sensitive_text_marker(trimmed):
        return True
    lower = trimmed.lower()
    if lower.startswith(('http://', 'https://')):
        if _AUDIO_EXT_RE.search(trimmed) or sanitize_portable_cover_url(trimmed) is None:
            return True
    return False


def _sanitize_value(raw: Any, depth: int = 0) -> Any:
    if depth > 12:
        return None
    if raw is None or isinstance(raw, bool):
        return raw
    if isinstance(raw, (int, float)):
        return raw if math.isfinite(raw) else None
    if isinstance(raw, str):
        return raw if len(raw) <= 4096 and not _is_sensitive_string_value(raw) else None
    if isinstance(raw, list):
        out = []
        for item in raw:
            cleaned = _sanitize_value(item, depth + 1)
            if cleaned is not None:
                out.append(cleaned)
        return out if out else None
    if isinstance(raw, dict):
        out_dict: dict[str, Any] = {}
        for k, v in raw.items():
            if not isinstance(k, str) or is_sensitive_key(k):
                continue
            cleaned = _sanitize_value(v, depth + 1)
            if cleaned is not None:
                out_dict[k] = cleaned
        return out_dict if out_dict else None
    return None


def sanitize_portable_data(raw: Any) -> dict[str, Any] | None:
    if not isinstance(raw, dict):
        return None
    cleaned = _sanitize_value(raw, 0)
    return cleaned if isinstance(cleaned, dict) and cleaned else None


def check_raw_limits(raw: str) -> str:
    if len(raw.encode('utf-8')) > PLAYLIST_EXCHANGE_MAX_BYTES:
        raise ValueError('歌单 JSON 文件超过 16 MB 限制')
    stripped = raw[1:] if raw.startswith('\ufeff') else raw
    depth = 0
    quoted = False
    escaped = False
    for ch in stripped:
        if escaped:
            escaped = False
        elif quoted and ch == '\\':
            escaped = True
        elif ch == '"':
            quoted = not quoted
        elif not quoted:
            if ch in '{[':
                depth += 1
                if depth > PLAYLIST_EXCHANGE_MAX_DEPTH:
                    raise ValueError('JSON 嵌套深度超过安全上限')
            elif ch in '}]':
                depth -= 1
                if depth < 0:
                    raise ValueError('JSON 括号不匹配')
    if depth != 0 or quoted:
        raise ValueError('JSON 结构不完整')
    return stripped
