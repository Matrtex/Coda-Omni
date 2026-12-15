// 逐字与逐行同步歌词面板：支持卡拉 OK 扫字高亮、双语翻译、罗马音与偏移微调。

import React, { useEffect, useMemo, useRef } from 'react';
import { Languages, RotateCcw, Type } from 'lucide-react';
import { findLyricCursor } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';

export const LyricsPanel: React.FC<{ visible: boolean }> = ({ visible }) => {
  const {
    lyrics,
    positionMs,
    lyricsOffsetMs,
    setLyricsOffsetMs,
    seekToMs,
    preferences,
    updatePreferences,
  } = useApp();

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
      const targetTop = el.offsetTop - container.clientHeight / 2 + el.clientHeight / 2;
      container.scrollTo({ top: Math.max(0, targetTop), behavior: 'smooth' });
    }
  }, [cursor.lineIndex, visible]);

  return (
    <>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 8,
          marginBottom: 8,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ fontSize: 12, color: 'rgba(255,255,255,0.65)' }}>
          {lyrics.provider ? `歌词来源：${lyrics.provider}` : '同步歌词'}
          {lyrics.isWordTimed ? ' · 逐字模式' : ''}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <button
            className="btn"
            style={{
              height: 30,
              padding: '0 10px',
              fontSize: 12,
              background: preferences.lyricsShowTranslation ? 'rgba(255,255,255,0.24)' : 'rgba(255,255,255,0.1)',
              color: '#fff',
            }}
            title="显示/隐藏翻译"
            onClick={() => updatePreferences({ lyricsShowTranslation: !preferences.lyricsShowTranslation })}
          >
            <Languages size={13} /> 译
          </button>
          <button
            className="btn"
            style={{
              height: 30,
              padding: '0 10px',
              fontSize: 12,
              background: preferences.lyricsShowRomanization ? 'rgba(255,255,255,0.24)' : 'rgba(255,255,255,0.1)',
              color: '#fff',
            }}
            title="显示/隐藏罗马音"
            onClick={() => updatePreferences({ lyricsShowRomanization: !preferences.lyricsShowRomanization })}
          >
            <Type size={13} /> 音
          </button>
          <button
            className="btn"
            style={{ height: 30, padding: '0 9px', fontSize: 12, background: 'rgba(255,255,255,0.1)', color: '#fff' }}
            title="歌词提前 0.5 秒"
            onClick={() => setLyricsOffsetMs((o) => o - 500)}
          >
            -0.5s
          </button>
          <button
            className="btn"
            style={{ height: 30, padding: '0 9px', fontSize: 12, background: 'rgba(255,255,255,0.1)', color: '#fff' }}
            title="歌词延后 0.5 秒"
            onClick={() => setLyricsOffsetMs((o) => o + 500)}
          >
            +0.5s
          </button>
          {lyricsOffsetMs !== 0 && (
            <button
              className="btn"
              style={{ height: 30, padding: '0 9px', fontSize: 12, background: 'rgba(255,255,255,0.18)', color: '#fff' }}
              title="重置歌词偏移"
              onClick={() => setLyricsOffsetMs(0)}
            >
              <RotateCcw size={12} /> {(lyricsOffsetMs / 1000).toFixed(1)}s
            </button>
          )}
        </div>
      </div>

      {lyrics.instrumental ? (
        <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', opacity: 0.72, fontSize: 20 }}>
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
            opacity: 0.65,
            gap: 8,
          }}
        >
          <div style={{ fontSize: 18, fontWeight: 600 }}>暂无同步歌词</div>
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
            return (
              <div
                key={line.id}
                ref={(el) => {
                  lineRefs.current[i] = el;
                }}
                className={`lyric-line ${isActive ? 'active' : ''} ${line.agent === 'secondary' ? 'right-agent' : ''}`}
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
    </>
  );
};
