// 正在播放页动态音质下拉选择器：按当前曲目所属平台能力与单曲档位渲染，支持不可用态提示。

import React, { useEffect, useRef, useState } from 'react';
import { ChevronDown } from 'lucide-react';
import { getQualityDisplayName, type TrackQualityOption } from '@coda-omni/core';

interface QualityPickerPopoverProps {
  badgeText: string;
  activeQualityId: string;
  qualities: TrackQualityOption[];
  sourceName?: string;
  unavailable?: boolean;
  onSelect: (qualityId: string) => void;
  onUnavailableSelect?: (option: TrackQualityOption) => void;
}

export const QualityPickerPopover: React.FC<QualityPickerPopoverProps> = ({
  badgeText,
  activeQualityId,
  qualities,
  sourceName,
  unavailable = false,
  onSelect,
  onUnavailableSelect,
}) => {
  const [open, setOpen] = useState(false);
  const wrapRef = useRef<HTMLDivElement>(null);

  const expandable = qualities.length > 0;
  useEffect(() => {
    if (!expandable) {
      setOpen(false);
      return;
    }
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
  }, [open, expandable]);

  const headerTitle = sourceName ? `${sourceName} · 播放音质` : '切换音质';
  const normalizedActive = activeQualityId.trim();

  return (
    <div ref={wrapRef} className="np-quality-wrap">
      <button
        type="button"
        className={`np-quality-badge ${open ? 'open' : ''}`}
        disabled={!expandable}
        aria-expanded={expandable ? open : undefined}
        title={unavailable ? '当前曲目暂不可播' : expandable ? '播放音质' : badgeText}
        onClick={() => setOpen((v) => !v)}
      >
        <span>{unavailable ? '暂不可播' : badgeText}</span>
        {expandable && <ChevronDown size={12} className="np-quality-chevron" aria-hidden="true" />}
      </button>

      {open && expandable && (
        <div className="np-quality-popover" role="group" aria-label={headerTitle}>
          <div className="np-quality-header">{headerTitle}</div>
          {qualities.map((opt) => {
            const canSelect = opt.available && opt.selectable !== false;
            const isSelected = normalizedActive === opt.id.trim();
            const isAlac = opt.id.trim().toLowerCase() === 'alac';
            const disabledTip = isAlac ? '暂不可用' : opt.reason?.trim() || '暂不可用';
            const labelText =
              opt.label && opt.label.trim().toLowerCase() !== opt.id.trim().toLowerCase()
                ? opt.label
                : getQualityDisplayName(opt.id);
            const tag = opt.badge || opt.detail || (opt.bitrateKbps ? `${opt.bitrateKbps}k` : '');
            return (
              <button
                key={opt.id}
                type="button"
                aria-disabled={!canSelect}
                className={`np-quality-option ${isSelected ? 'active' : ''} ${!canSelect ? 'disabled' : ''}`}
                aria-pressed={isSelected}
                title={canSelect ? opt.detail || labelText : disabledTip}
                data-tooltip={!canSelect ? disabledTip : undefined}
                onClick={(e) => {
                  if (!canSelect) {
                    e.preventDefault();
                    onUnavailableSelect?.(opt);
                    return;
                  }
                  setOpen(false);
                  onSelect(opt.id);
                }}
              >
                <span className="np-quality-option-left">
                  <span className="np-quality-dot" style={{ opacity: isSelected ? 1 : 0 }} aria-hidden="true" />
                  <span>{labelText}</span>
                </span>
                <span className="np-quality-tag">{canSelect ? tag : disabledTip}</span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
};
