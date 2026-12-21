// 逐字与逐行同步歌词面板：递进景深模糊、手动滚轮阅读聚焦（约 38% 视口位，3.2 秒自动回弹）、卡拉 OK 扫字与双语偏移微调。

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Languages, RotateCcw, Type } from 'lucide-react';
import { findLyricCursor } from '@coda-omni/core';
import { useApp, usePlaybackProgress } from '../../state/AppContext';
import { GlassButtonGroup, GlassButtonGroupItem } from '../common/LiquidGlassUI';

export const LyricsPanel: React.FC<{ visible: boolean }> = ({ visible }) => {
  const {
    lyrics,
    lyricsOffsetMs,
    setLyricsOffsetMs,
    isPlaying,
    seekToMs,
    preferences,
    updatePreferences,
  } = useApp();
  const { positionMs } = usePlaybackProgress();

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const lineRefs = useRef<Array<HTMLDivElement | null>>([]);
  const programmaticUntilRef = useRef(0);
  const snapBackTimerRef = useRef<number | null>(null);
  const [manualFocusIndex, setManualFocusIndex] = useState<number | null>(null);

  const cursor = useMemo(
    () => findLyricCursor(lyrics.lines, positionMs, lyricsOffsetMs),
    [lyrics.lines, positionMs, lyricsOffsetMs]
  );

  const scrollToLine = useCallback((index: number, behavior: ScrollBehavior = 'smooth') => {
    const container = scrollContainerRef.current;
    const el = lineRefs.current[index];
    if (!container || !el) return;
    programmaticUntilRef.current = Date.now() + 650;
    const targetTop = el.offsetTop - container.clientHeight * 0.38 + el.clientHeight / 2;
    container.scrollTo({ top: Math.max(0, targetTop), behavior });
  }, []);

  // 切歌或关闭面板时清空手动浏览焦点与回弹计时器
  useEffect(() => {
    setManualFocusIndex(null);
    if (snapBackTimerRef.current !== null) {
      window.clearTimeout(snapBackTimerRef.current);
      snapBackTimerRef.current = null;
    }
  }, [lyrics, visible]);

  useEffect(() => {
    return () => {
      if (snapBackTimerRef.current !== null) {
        window.clearTimeout(snapBackTimerRef.current);
      }
    };
  }, []);

  // 自动跟随当前演唱行（仅在非手动浏览状态下生效）
  useEffect(() => {
    if (!visible || cursor.lineIndex < 0 || manualFocusIndex !== null) return;
    scrollToLine(cursor.lineIndex, 'smooth');
  }, [cursor.lineIndex, visible, manualFocusIndex, scrollToLine]);

  // 手动滚动时动态计算距离视口 38% 最近的歌词行作为阅读焦点，停止滚动 3.2 秒后回弹至实时演唱行
  const computeNearestLineIndex = useCallback(() => {
    const container = scrollContainerRef.current;
    if (!container || lyrics.lines.length === 0) return -1;
    const anchorY = container.scrollTop + container.clientHeight * 0.38;
    let bestIdx = 0;
    let bestDist = Number.POSITIVE_INFINITY;
    for (let i = 0; i < lyrics.lines.length; i += 1) {
      const el = lineRefs.current[i];
      if (!el) continue;
      const centerY = el.offsetTop + el.clientHeight / 2;
      const dist = Math.abs(centerY - anchorY);
      if (dist < bestDist) {
        bestDist = dist;
        bestIdx = i;
      }
    }
    return bestIdx;
  }, [lyrics.lines.length]);

  const scheduleSnapBack = useCallback(() => {
    if (snapBackTimerRef.current !== null) {
      window.clearTimeout(snapBackTimerRef.current);
    }
    snapBackTimerRef.current = window.setTimeout(() => {
      snapBackTimerRef.current = null;
      setManualFocusIndex(null);
      if (isPlaying && cursor.lineIndex >= 0) {
        scrollToLine(cursor.lineIndex, 'smooth');
      }
    }, 3200);
  }, [cursor.lineIndex, isPlaying, scrollToLine]);

  const handleManualScroll = useCallback(() => {
    if (Date.now() < programmaticUntilRef.current) return;
    const nearest = computeNearestLineIndex();
    if (nearest >= 0) setManualFocusIndex(nearest);
    scheduleSnapBack();
  }, [computeNearestLineIndex, scheduleSnapBack]);

  const effectiveFocusIndex = manualFocusIndex ?? cursor.lineIndex;

  return (
    <>
      {lyrics.instrumental ? (
        <div
          style={{
            flex: 1,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            opacity: 0.72,
            fontSize: 22,
            fontWeight: 600,
          }}
        >
          纯音乐，请静心欣赏
        </div>
      ) : lyrics.lines.length === 0 ? (
        <div
          style={{
            flex: 1,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            opacity: 0.62,
            gap: 8,
          }}
        >
          <div style={{ fontSize: 20, fontWeight: 600 }}>暂无同步歌词</div>
          <div style={{ fontSize: 13 }}>可与音频同时导入同名 .lrc / .ttml 文件，或由插件提供歌词</div>
        </div>
      ) : (
        <div
          ref={scrollContainerRef}
          className="lyrics-scroll"
          onWheel={() => {
            programmaticUntilRef.current = 0;
          }}
          onTouchStart={() => {
            programmaticUntilRef.current = 0;
          }}
          onPointerDown={() => {
            programmaticUntilRef.current = 0;
          }}
          onScroll={handleManualScroll}
        >
          {lyrics.lines.map((line, i) => {
            const isSinging = i === cursor.lineIndex;
            const isFocused = i === effectiveFocusIndex;
            const isPast = i < cursor.lineIndex;
            const distance = effectiveFocusIndex >= 0 ? Math.abs(i - effectiveFocusIndex) : Math.abs(i);
            const blurPx = isFocused ? 0 : Math.min(10.5, distance * 2.15);
            const opacityCurve = [1, 0.46, 0.3, 0.19, 0.11, 0.06];
            const lineOpacity = opacityCurve[Math.min(distance, opacityCurve.length - 1)];
            return (
              <div
                key={line.id}
                ref={(el) => {
                  lineRefs.current[i] = el;
                }}
                className={`lyric-line ${isFocused ? 'active' : ''} ${
                  manualFocusIndex !== null && isFocused && !isSinging ? 'scroll-focused' : ''
                } ${line.agent === 'secondary' ? 'right-agent' : ''}`}
                style={{
                  ['--lyric-blur' as string]: `${blurPx.toFixed(1)}px`,
                  ['--lyric-opacity' as string]: lineOpacity,
                }}
                onClick={() => {
                  if (snapBackTimerRef.current !== null) {
                    window.clearTimeout(snapBackTimerRef.current);
                    snapBackTimerRef.current = null;
                  }
                  setManualFocusIndex(null);
                  seekToMs(Math.max(0, line.startMs - lyricsOffsetMs));
                }}
              >
                <div className="lyric-main-text">
                  {line.words && line.words.length > 0
                    ? line.words.map((w, wi) => {
                        let pct = 0;
                        if (isPast || (manualFocusIndex !== null && isFocused && !isSinging)) {
                          pct = 100;
                        } else if (isSinging) {
                          if (wi < cursor.wordIndex) pct = 100;
                          else if (wi === cursor.wordIndex) pct = Math.round(cursor.wordProgress * 100);
                        }
                        return (
                          <span
                            key={`${line.id}-w-${wi}`}
                            className="lyric-word"
                            style={{ ['--word-progress' as string]: `${pct}%` }}
                          >
                            {w.text}
                          </span>
                        );
                      })
                    : isSinging && manualFocusIndex === null
                      ? (() => {
                          const nextLine = lyrics.lines[i + 1];
                          const endMs =
                            line.endMs && line.endMs > line.startMs
                              ? line.endMs
                              : nextLine
                                ? nextLine.startMs
                                : line.startMs + 4200;
                          const span = Math.max(300, endMs - line.startMs);
                          const ratio = Math.max(0, Math.min(1, (positionMs + lyricsOffsetMs - line.startMs) / span));
                          const tokens = line.text.match(/[A-Za-z0-9'’-]+\s*|\s+|./gu) ?? [line.text];
                          const totalChars = Math.max(1, [...line.text].length);
                          const charPos = ratio * totalChars;
                          let accChars = 0;
                          return tokens.map((tok, ti) => {
                            const tokLen = Math.max(1, [...tok].length);
                            const pct = Math.round(Math.max(0, Math.min(1, (charPos - accChars) / tokLen)) * 100);
                            accChars += tokLen;
                            return (
                              <span
                                key={`${line.id}-t-${ti}`}
                                className="lyric-word"
                                style={{ ['--word-progress' as string]: `${pct}%` }}
                              >
                                {tok}
                              </span>
                            );
                          });
                        })()
                      : line.text}
                </div>

                {preferences.lyricsShowRomanization && line.romanization && (
                  <div className="lyric-roman">{line.romanization}</div>
                )}

                {preferences.lyricsShowTranslation && line.translation && (
                  <div className="lyric-trans">{line.translation}</div>
                )}
              </div>
            );
          })}
        </div>
      )}

      {/* 底部一体化液态玻璃歌词微调浮条 */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', paddingTop: 6 }}>
        <GlassButtonGroup material="clear" size="sm" aria-label="歌词调节">
          <GlassButtonGroupItem
            title="显示/隐藏翻译"
            className={preferences.lyricsShowTranslation ? '!text-white' : '!text-white/60'}
            onClick={() => updatePreferences({ lyricsShowTranslation: !preferences.lyricsShowTranslation })}
          >
            <Languages size={13} />
            <span style={{ fontSize: 11.5 }}>译</span>
          </GlassButtonGroupItem>
          <GlassButtonGroupItem
            title="显示/隐藏罗马音"
            className={preferences.lyricsShowRomanization ? '!text-white' : '!text-white/60'}
            onClick={() => updatePreferences({ lyricsShowRomanization: !preferences.lyricsShowRomanization })}
          >
            <Type size={13} />
            <span style={{ fontSize: 11.5 }}>音</span>
          </GlassButtonGroupItem>
          <GlassButtonGroupItem title="歌词提前 0.5 秒" onClick={() => setLyricsOffsetMs((o) => o - 500)}>
            <span style={{ fontSize: 11.5 }}>-0.5s</span>
          </GlassButtonGroupItem>
          <GlassButtonGroupItem title="歌词延后 0.5 秒" onClick={() => setLyricsOffsetMs((o) => o + 500)}>
            <span style={{ fontSize: 11.5 }}>+0.5s</span>
          </GlassButtonGroupItem>
          {lyricsOffsetMs !== 0 && (
            <GlassButtonGroupItem title="重置歌词偏移" onClick={() => setLyricsOffsetMs(0)}>
              <RotateCcw size={11} />
              <span style={{ fontSize: 11.5 }}>{(lyricsOffsetMs / 1000).toFixed(1)}s</span>
            </GlassButtonGroupItem>
          )}
        </GlassButtonGroup>
      </div>
    </>
  );
};
