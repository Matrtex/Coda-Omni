"""解析当前音源的单曲音质目录、平台声明及实际播放档位。"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from .models import format_quality_label, known_quality_name


@dataclass(frozen=True)
class ResolvedAudio:
    url: str
    quality: str
    bitrate: float | None = None
    actual_quality: str = ''
    is_trial: bool = False


@dataclass(frozen=True)
class QualityOption:
    key: str
    label: str
    badge: str
    detail: str
    available: bool
    selectable: bool
    reason: str
    actual_quality: str

    @property
    def enabled(self) -> bool:
        return self.available and self.selectable

    @property
    def description(self) -> str:
        reason = self.reason
        if not reason and not self.enabled:
            reason = '仅供查看' if self.available else '当前曲目不可用'
        return ' · '.join(s for s in (self.label, self.badge, self.detail, reason) if s)


@dataclass(frozen=True)
class TrackQualities:
    options: tuple[QualityOption, ...] = ()
    supports_switch: bool = False
    default_key: str = ''

    def find(self, key: str) -> QualityOption | None:
        return next((q for q in self.options if q.key == key), None)

    def current(self, audio: ResolvedAudio | None) -> QualityOption | None:
        if not audio or not audio.quality:
            return None
        return self.find(audio.quality) or next((q for q in self.options if q.actual_quality == audio.quality), None)

    def label(self, audio: ResolvedAudio | None) -> str:
        if audio and audio.is_trial:
            return '试听'
        if audio and audio.actual_quality:
            if known_quality_name(audio.actual_quality) is not None:
                return format_quality_label(audio.actual_quality, audio.bitrate)
            actual_opt = self.find(audio.actual_quality)
            if actual_opt is not None:
                return format_quality_label(audio.actual_quality, audio.bitrate, actual_opt.label)
        option = self.current(audio)
        if audio and audio.quality:
            return format_quality_label(audio.quality, audio.bitrate, option.label if option else '')
        if len(self.options) == 1:
            return self.options[0].label
        return '音质' if self.options else '音质 · 未声明'


def _text(value: object) -> str:
    return value.strip() if isinstance(value, str) else ''


def _options(raw: object) -> tuple[QualityOption, ...]:
    if not isinstance(raw, list):
        return ()
    options: dict[str, QualityOption] = {}
    for item in raw:
        if not isinstance(item, dict):
            continue
        key = _text(item.get('id')) or _text(item.get('quality'))
        if not key or key in options:
            continue
        available = item.get('available') is not False
        selectable = item.get('selectable') is not False
        reason = _text(item.get('reason'))
        if not reason and (not available or not selectable):
            reason = '暂不可用'
        options[key] = QualityOption(
            key=key,
            label=_text(item.get('label')) or _text(item.get('title')) or format_quality_label(key),
            badge=_text(item.get('badge')),
            detail=_text(item.get('detail')),
            available=available,
            selectable=selectable,
            reason=reason,
            actual_quality=_text(item.get('actualQuality')),
        )
    return tuple(options.values())


def parse_track_qualities(
    raw: object, source_id: str, source_profile: dict[str, Any] | None = None
) -> TrackQualities:
    data = raw if isinstance(raw, dict) else {}
    if data.get('sourceId') and data['sourceId'] != source_id:
        return TrackQualities()
    profile = data.get('profile')
    if not isinstance(profile, dict):
        profile = source_profile or {}
    items = data.get('qualities')
    if not isinstance(items, list):
        items = data.get('items')
    # 全部受限的单曲目录仍然有效，不能重新开放平台默认档位；静态 profile 中显式不可用且不可选的档位被省略时置灰保留。
    dynamic = _options(raw if isinstance(raw, list) else items)
    profile_options = _options(profile.get('qualities'))
    if dynamic:
        head: list[QualityOption] = []
        tail: list[QualityOption] = []
        existing = {q.key.lower() for q in dynamic}
        for idx, pq in enumerate(profile_options):
            if pq.available or pq.selectable or pq.key.lower() in existing:
                continue
            disabled = QualityOption(
                key=pq.key,
                label=pq.label,
                badge=pq.badge,
                detail=pq.detail,
                available=False,
                selectable=False,
                reason=pq.reason or '暂不可用',
                actual_quality=pq.actual_quality,
            )
            (head if idx == 0 else tail).append(disabled)
        options = tuple(head) + dynamic + tuple(tail)
    else:
        options = profile_options
    can_switch = data.get('supportsQualitySwitch')
    if not isinstance(can_switch, bool):
        can_switch = profile.get('supportsQualitySwitch')
    if not isinstance(can_switch, bool):
        can_switch = len(options) > 1
    preferred = _text(data.get('defaultQuality')) or _text(profile.get('defaultQuality'))
    default_key = next((q.key for q in options if q.key == preferred), options[0].key if options else '')
    return TrackQualities(options, can_switch and bool(options), default_key)
