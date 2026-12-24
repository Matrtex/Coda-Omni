// 正在播放页动态音质下拉选择器：按当前曲目所属平台能力与单曲档位渲染，支持不可用态提示。

import React, { useEffect, useRef, useState } from 'react';
import { ChevronDown } from 'lucide-react';
import type { TrackQualityOption } from '@coda-omni/core';
import { QUALITY_PICKER_OPTIONS } from '../../utils/formatters';

interface QualityPickerPopoverProps {
  badgeText: string;
  activeQualityId: string;
  qualities: TrackQualityOption[];
  sourceName?: string;
  unavailable?: boolean;
  onSelect: (qualityId: string) => void;
}

export const QualityPickerPopover: React.FC<QualityPickerPopoverProps> = ({
  badgeText,
  activeQualityId,
  qualities,
  sourceName,
  unavailable = false,
  onSelect,
}) => {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        setOpen(false);
      }
    };
    window.addEventListener('pointerdown', onPointerDown);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  }, [open]);

  const items: TrackQualityOption[] =
    qualities.length > 0
      ? qualities
      : QUALITY_PICKER_OPTIONS.map((opt) => ({
          id: opt.quality,
          label: opt.title,
          badge: opt.tag,
          available: true,
          selectable: true,
        }));

  const headerTitle = sourceName ? `${sourceName} · 播放音质` : '切换音质';
  const normalizedActive = activeQualityId.trim().toLowerCase();

  return (
    <div ref={wrapRef} className="np-quality-wrap">
      <button
        type="button"
        className={`np-quality-badge ${open ? 'open' : ''}`}
        aria-expanded={open}
        title={unavailable ? '当前曲目暂不可播' : '切换播放音质'}
        onClick={() => setOpen((v) => !v)}
      >
        <span>{unavailable ? '暂不可播' : badgeText}</span>
        <ChevronDown size={12} className="np-quality-chevron" aria-hidden="true" />
      </button>

      {open && (
        <div className="np-quality-popover" role="group" aria-label={headerTitle}>
          <div className="np-quality-header">{headerTitle}</div>
          {items.map((opt) => {
            const canSelect = opt.available && opt.selectable !== false;
            const isSelected = normalizedActive === opt.id.trim().toLowerCase();
            const tag = opt.badge || opt.detail || (opt.bitrateKbps ? `${opt.bitrateKbps}k` : '');
            return (
              <button
                key={opt.id}
                type="button"
                disabled={!canSelect}
                className={`np-quality-option ${isSelected ? 'active' : ''} ${!canSelect ? 'disabled' : ''}`}
                aria-pressed={isSelected}
                title={canSelect ? opt.detail || opt.label : opt.reason || '当前曲目暂不支持此档位'}
                onClick={() => {
                  if (!canSelect) return;
                  setOpen(false);
                  onSelect(opt.id);
                }}
              >
                <span className="np-quality-option-left">
                  <span className="np-quality-dot" style={{ opacity: isSelected ? 1 : 0 }} aria-hidden="true" />
                  <span>{opt.label}</span>
                </span>
                <span className="np-quality-tag">{canSelect ? tag : opt.reason || '不可用'}</span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
};
