// 3D 带倒影 Cover Flow 封面流：液态玻璃舞台与控制按钮，支持滚轮、方向键及点击翻转。

import React, { useEffect, useMemo, useState } from 'react';
import { ChevronLeft, ChevronRight, Disc3, Play, RotateCw } from 'lucide-react';
import { formatArtists } from '@coda-omni/core';
import type { Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { buildProxiedImageUrl } from '../services/bridgeApi';
import { generateCoverDataUri } from '../services/localAudio';
import { resolveLocalPlaylistCover } from '../services/playlistCover';
import { GlassButton, GlassCard } from '../components/common/LiquidGlassUI';

interface CoverFlowDeck {
  id: string;
  title: string;
  subtitle: string;
  coverUrl: string;
  songs: Song[];
}

export const CoverFlowPage: React.FC = () => {
  const { likedSongs, localTracks, localPlaylists, history, playTracks, setActiveTab } = useApp();
  const [activeIndex, setActiveIndex] = useState(0);
  const [flippedId, setFlippedId] = useState<string | null>(null);

  const decks = useMemo<CoverFlowDeck[]>(() => {
    const list: CoverFlowDeck[] = [];

    if (likedSongs.length > 0) {
      list.push({
        id: 'deck-liked',
        title: '我喜欢的音乐',
        subtitle: `${likedSongs.length} 首收藏`,
        coverUrl: buildProxiedImageUrl(likedSongs[0]?.coverUrl) || generateCoverDataUri('喜欢', 'Liked Songs'),
        songs: likedSongs,
      });
    }

    if (localTracks.length > 0) {
      list.push({
        id: 'deck-local',
        title: '本地离线曲库',
        subtitle: `${localTracks.length} 首离线音频`,
        coverUrl: buildProxiedImageUrl(localTracks[0]?.coverUrl) || generateCoverDataUri('本地', 'Local Audio'),
        songs: localTracks,
      });
    }

    for (const pl of localPlaylists) {
      list.push({
        id: `deck-pl-${pl.id}`,
        title: pl.title,
        subtitle: `${pl.songs.length} 首歌曲`,
        coverUrl:
          buildProxiedImageUrl(resolveLocalPlaylistCover(pl)) || generateCoverDataUri(pl.title, 'Playlist'),
        songs: pl.songs,
      });
    }

    const albumGroups = new Map<string, Song[]>();
    for (const rec of history) {
      const albumName =
        typeof rec.song.album === 'string' ? rec.song.album : rec.song.album?.name || rec.song.title;
      const arr = albumGroups.get(albumName) ?? [];
      if (!arr.some((s) => s.id === rec.song.id && s.sourceId === rec.song.sourceId)) arr.push(rec.song);
      albumGroups.set(albumName, arr);
    }
    for (const [albumName, songs] of Array.from(albumGroups.entries()).slice(0, 12)) {
      list.push({
        id: `deck-alb-${albumName}`,
        title: albumName,
        subtitle: `${formatArtists(songs[0]?.artists)} · ${songs.length} 首`,
        coverUrl:
          buildProxiedImageUrl(songs[0]?.coverUrl) ||
          generateCoverDataUri(albumName, formatArtists(songs[0]?.artists)),
        songs,
      });
    }

    return list;
  }, [likedSongs, localTracks, localPlaylists, history]);

  const safeIndex = decks.length > 0 ? Math.min(activeIndex, decks.length - 1) : 0;
  const activeDeck = decks[safeIndex];

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (decks.length === 0) return;
      if (e.key === 'ArrowLeft') {
        setFlippedId(null);
        setActiveIndex((i) => Math.max(0, i - 1));
      } else if (e.key === 'ArrowRight') {
        setFlippedId(null);
        setActiveIndex((i) => Math.min(decks.length - 1, i + 1));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [decks.length]);

  return (
    <div style={{ width: '100%', minHeight: 'calc(100vh - 110px)', display: 'flex', flexDirection: 'column', justifyContent: 'center' }}>
      {decks.length === 0 ? (
        <div className="page-container">
          <GlassCard className="p-12 text-center rounded-[26px]">
            <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
              <Disc3 size={42} style={{ opacity: 0.45, marginBottom: 14 }} />
              <h3 style={{ margin: '0 0 8px', fontSize: 18, fontWeight: 700 }}>封面流还没有唱片</h3>
              <p style={{ margin: '0 0 20px', color: 'var(--text-secondary)', fontSize: 13.5, maxWidth: 420 }}>
                收藏喜欢的歌曲、创建歌单或导入本地离线音频后，你的音乐库会自动汇聚成带倒影的 3D 封面流。
              </p>
              <GlassButton material="tinted" className="bg-[#3f82f8] text-white" onClick={() => setActiveTab('library')}>
                前往音乐库
              </GlassButton>
            </div>
          </GlassCard>
        </div>
      ) : (
        <div style={{ width: '100%', padding: '12px 0 36px' }}>
          <div
            className="coverflow-stage"
            style={{
              WebkitMaskImage: 'linear-gradient(90deg, transparent 0%, #000 8%, #000 92%, transparent 100%)',
              maskImage: 'linear-gradient(90deg, transparent 0%, #000 8%, #000 92%, transparent 100%)',
            }}
            onWheel={(e) => {
              if (Math.abs(e.deltaY) + Math.abs(e.deltaX) < 18) return;
              const dir = e.deltaY + e.deltaX > 0 ? 1 : -1;
              setFlippedId(null);
              setActiveIndex((i) => Math.max(0, Math.min(decks.length - 1, i + dir)));
            }}
          >
            {decks.map((deck, i) => {
              const offset = i - safeIndex;
              const abs = Math.abs(offset);
              if (abs > 4) return null;

              const translateX = offset * 170;
              const translateZ = offset === 0 ? 90 : -110 - abs * 36;
              const rotateY = offset === 0 ? 0 : offset < 0 ? 52 : -52;
              const opacity = offset === 0 ? 1 : Math.max(0.25, 1 - abs * 0.22);
              const isFlipped = flippedId === deck.id && offset === 0;

              return (
                <div
                  key={deck.id}
                  className="coverflow-item"
                  style={{
                    transform: `translateX(${translateX}px) translateZ(${translateZ}px) rotateY(${rotateY}deg)`,
                    zIndex: 20 - abs,
                    opacity,
                  }}
                  onClick={() => {
                    if (offset !== 0) {
                      setFlippedId(null);
                      setActiveIndex(i);
                    } else {
                      setFlippedId((prev) => (prev === deck.id ? null : deck.id));
                    }
                  }}
                >
                  <div className={`coverflow-card-inner ${isFlipped ? 'flipped' : ''}`}>
                    <div className="coverflow-face coverflow-face-front">
                      <img
                        src={deck.coverUrl}
                        alt={deck.title}
                        style={{ width: '100%', height: '100%', objectFit: 'cover', display: 'block' }}
                      />
                    </div>
                    <div className="coverflow-face coverflow-face-back" onClick={(e) => e.stopPropagation()}>
                      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                        <strong style={{ fontSize: 13.5, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {deck.title}
                        </strong>
                        <button
                          className="btn-icon"
                          style={{ width: 26, height: 26, color: '#fff' }}
                          onClick={() => setFlippedId(null)}
                        >
                          <RotateCw size={13} />
                        </button>
                      </div>
                      <div style={{ flex: 1, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 4 }}>
                        {deck.songs.length === 0 ? (
                          <div style={{ fontSize: 12, opacity: 0.6, padding: 16, textAlign: 'center' }}>歌单为空</div>
                        ) : (
                          deck.songs.slice(0, 15).map((song, idx) => (
                            <button
                              key={`${song.sourceId}-${song.id}-${idx}`}
                              style={{
                                textAlign: 'left',
                                padding: '6px 8px',
                                borderRadius: 8,
                                background: 'rgba(255,255,255,0.07)',
                                fontSize: 12,
                                color: '#fff',
                                whiteSpace: 'nowrap',
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                              }}
                              onClick={() => void playTracks(deck.songs, idx)}
                            >
                              {idx + 1}. {song.title}
                            </button>
                          ))
                        )}
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>

          {activeDeck && (
            <div style={{ textAlign: 'center', marginTop: 8 }}>
              <h2 style={{ margin: '0 0 4px', fontSize: 20, fontWeight: 700 }}>{activeDeck.title}</h2>
              <div style={{ fontSize: 13, color: 'var(--text-secondary)', marginBottom: 16 }}>
                {activeDeck.subtitle} · {safeIndex + 1} / {decks.length}
              </div>

              <div style={{ display: 'inline-flex', alignItems: 'center', gap: 10 }}>
                <GlassButton
                  size="sm"
                  className="!w-9 !px-0"
                  disabled={safeIndex === 0}
                  onClick={() => {
                    setFlippedId(null);
                    setActiveIndex((i) => Math.max(0, i - 1));
                  }}
                >
                  <ChevronLeft size={16} />
                </GlassButton>
                <GlassButton
                  material="tinted"
                  className="bg-[#3f82f8] text-white"
                  icon={<Play size={15} fill="currentColor" />}
                  iconPosition="start"
                  disabled={activeDeck.songs.length === 0}
                  onClick={() => void playTracks(activeDeck.songs, 0)}
                >
                  播放全部
                </GlassButton>
                <GlassButton
                  icon={<RotateCw size={14} />}
                  iconPosition="start"
                  onClick={() => setFlippedId((prev) => (prev === activeDeck.id ? null : activeDeck.id))}
                >
                  翻转曲目
                </GlassButton>
                <GlassButton
                  size="sm"
                  className="!w-9 !px-0"
                  disabled={safeIndex >= decks.length - 1}
                  onClick={() => {
                    setFlippedId(null);
                    setActiveIndex((i) => Math.min(decks.length - 1, i + 1));
                  }}
                >
                  <ChevronRight size={16} />
                </GlassButton>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  );
};
