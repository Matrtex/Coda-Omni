// 逐字与逐行同步歌词面板：递进景深模糊、卡拉 OK 扫字高亮、双语翻译、罗马音与偏移微调。

import React, { useEffect, useMemo, useRef } from 'react';
import { Languages, RotateCcw, Type } from 'lucide-react';
import { findLyricCursor } from '@coda-omni/core';
import { useApp, usePlaybackProgress } from '../../state/AppContext';
import { GlassButtonGroup, GlassButtonGroupItem } from '../common/LiquidGlassUI';

export const LyricsPanel: React.FC<{ visible: boolean }> = ({ visible }) => {
  const {
    lyrics,
    lyricsOffsetMs,
    setLyricsOffsetMs,
    seekToMs,
    preferences,
    updatePreferences,
  } = useApp();
  const { positionMs } = usePlaybackProgress();

  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const lineRefs = useRef<Array<HTMLDivElement | null>>([]);
  const userScrollingUntilRef = useRef(0);

  const cursor = useMemo(
    () => findLyricCursor(lyrics.lines, positionMs, lyricsOffsetMs),
    [lyrics.lines, positionMs, lyricsOffsetMs]
  );

  useEffect(() => {
    if (!visible || cursor.lineIndex < 0) return;
    if (Date.now() < userScrollingUntilRef.current) return;
    const container = scrollContainerRef.current;
    const el = lineRefs.current[cursor.lineIndex];
    if (container && el) {
      const targetTop = el.offsetTop - container.clientHeight * 0.42 + el.clientHeight / 2;
      container.scrollTo({ top: Math.max(0, targetTop), behavior: 'smooth' });
    }
  }, [cursor.lineIndex, visible]);

  return (
    <>
      {lyrics.instrumental ? (
        <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', opacity: 0.72, fontSize: 22, fontWeight: 600 }}>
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
            userScrollingUntilRef.current = Date.now() + 3000;
          }}
          onTouchStart={() => {
            userScrollingUntilRef.current = Date.now() + 3000;
          }}
        >
          {lyrics.lines.map((line, i) => {
            const isActive = i === cursor.lineIndex;
            const isPast = i < cursor.lineIndex;
            const distance = cursor.lineIndex >= 0 ? Math.abs(i - cursor.lineIndex) : 0;
            const blurPx = isActive ? 0 : Math.min(3.4, distance * 0.95);
            return (
              <div
                key={line.id}
                ref={(el) => {
                  lineRefs.current[i] = el;
                }}
                className={`lyric-line ${isActive ? 'active' : ''} ${line.agent === 'secondary' ? 'right-agent' : ''}`}
                style={{ ['--lyric-blur' as string]: `${blurPx.toFixed(1)}px` }}
                onClick={() => seekToMs(Math.max(0, line.startMs - lyricsOffsetMs))}
              >
                <div className="lyric-main-text">
                  {line.words && line.words.length > 0
                    ? line.words.map((w, wi) => {
                        let pct = 0;
                        if (isPast) pct = 100;
                        else if (isActive) {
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
