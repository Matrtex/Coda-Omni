// 全局应用上下文与双轨交叉淡化（Crossfade / AutoMix）音频播放引擎。

import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import {
  advanceQueue,
  createEmptyQueue,
  DEFAULT_PALETTE,
  enqueueNext,
  formatArtists,
  getCurrentTrack,
  getSongKey,
  parseLyricsPayload,
  removeAtOrderIndex,
  retreatQueue,
  setQueueMode,
  setQueueTracks,
} from '@coda-omni/core';
import type {
  Album,
  Artist,
  ArtworkPalette,
  AudioSource,
  CustomLxSourceRecord,
  InstalledPluginRecord,
  ListeningRecord,
  LocalPlaylist,
  ParsedLyrics,
  PlayMode,
  Playlist,
  PlaybackQueueState,
  Song,
  UserPreferences,
} from '@coda-omni/core';
import {
  bridgeApi,
  buildProxiedAudioUrl,
  buildProxiedImageUrl,
  type ActiveSourceSummary,
  type BridgeHealth,
} from '../services/bridgeApi';
import { extractArtworkPalette } from '../services/artworkColor';
import { useLibraryStore } from './useLibraryStore';
import { useBridgeState } from './useBridgeState';

export type NavTab =
  | 'home'
  | 'explore'
  | 'search'
  | 'coverflow'
  | 'library'
  | 'report'
  | 'plugins'
  | 'settings';

export type DetailRoute =
  | { kind: 'playlist'; playlist: Playlist; localPlaylistId?: string }
  | { kind: 'album'; album: Album }
  | { kind: 'artist'; artist: Artist };

export interface ToastItem {
  id: string;
  message: string;
}

interface AppContextValue {
  activeTab: NavTab;
  setActiveTab: (tab: NavTab) => void;
  detailRoute: DetailRoute | null;
  openDetail: (route: DetailRoute) => void;
  closeDetail: () => void;
  nowPlayingOpen: boolean;
  setNowPlayingOpen: (open: boolean) => void;
  selectedSourceId: string;
  setSelectedSourceId: (id: string) => void;

  bridgeOnline: boolean;
  bridgeHealth: BridgeHealth | null;
  plugins: InstalledPluginRecord[];
  activeSources: ActiveSourceSummary[];
  lxSources: CustomLxSourceRecord[];
  pluginRepos: string[];
  refreshBridgeState: () => Promise<void>;

  queue: PlaybackQueueState;
  currentSong: Song | null;
  currentAudio: AudioSource | null;
  isPlaying: boolean;
  isBuffering: boolean;
  positionMs: number;
  durationMs: number;
  palette: ArtworkPalette;
  lyrics: ParsedLyrics;
  lyricsOffsetMs: number;
  setLyricsOffsetMs: React.Dispatch<React.SetStateAction<number>>;
  sleepTimerEndsAt: number | null;
  setSleepTimerMinutes: (minutes: number | null) => void;

  playTracks: (songs: Song[], startIndex?: number) => Promise<void>;
  togglePlayPause: () => void;
  playNext: (manual?: boolean) => Promise<void>;
  playPrevious: () => Promise<void>;
  seekToMs: (ms: number) => void;
  cyclePlayMode: () => void;
  addToNext: (song: Song) => void;
  removeQueueItem: (orderIndex: number) => void;
  playAtQueueIndex: (orderIndex: number) => Promise<void>;

  likedSongs: Song[];
  isSongLiked: (song: Song) => boolean;
  toggleLikeSong: (song: Song) => void;
  localPlaylists: LocalPlaylist[];
  createLocalPlaylist: (title: string, description?: string) => LocalPlaylist;
  deleteLocalPlaylist: (id: string) => void;
  addSongToLocalPlaylist: (playlistId: string, song: Song) => void;
  removeSongFromLocalPlaylist: (playlistId: string, songKey: string) => void;
  localTracks: Song[];
  importLocalAudioFiles: (files: FileList | File[]) => Promise<number>;
  history: ListeningRecord[];

  preferences: UserPreferences;
  isDarkTheme: boolean;
  updatePreferences: (patch: Partial<UserPreferences>) => void;
  syncToBridge: () => Promise<void>;
  syncFromBridge: () => Promise<void>;
  exportSnapshotJson: () => string;
  importSnapshotJson: (jsonText: string) => void;
  toasts: ToastItem[];
  notify: (message: string) => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ children }: { children: React.ReactNode }) {
  const [activeTab, setActiveTabState] = useState<NavTab>('home');
  const [detailRoute, setDetailRoute] = useState<DetailRoute | null>(null);
  const [nowPlayingOpen, setNowPlayingOpen] = useState(false);
  const [selectedSourceId, setSelectedSourceId] = useState<string>('aggregate');

  const bridge = useBridgeState();

  const [queue, setQueue] = useState<PlaybackQueueState>(() => createEmptyQueue('repeat-all'));
  const [currentAudio, setCurrentAudio] = useState<AudioSource | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [isBuffering, setIsBuffering] = useState(false);
  const [positionMs, setPositionMs] = useState(0);
  const [durationMs, setDurationMs] = useState(0);
  const [palette, setPalette] = useState<ArtworkPalette>(DEFAULT_PALETTE);
  const [lyrics, setLyrics] = useState<ParsedLyrics>({ instrumental: false, isWordTimed: false, lines: [] });
  const [lyricsOffsetMs, setLyricsOffsetMs] = useState(0);
  const [sleepTimerEndsAt, setSleepTimerEndsAt] = useState<number | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const notify = useCallback((message: string) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    setToasts((prev) => [...prev.slice(-3), { id, message }]);
    setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3200);
  }, []);

  const lib = useLibraryStore(notify);
  const decksRef = useRef<[HTMLAudioElement, HTMLAudioElement] | null>(null);
  const activeDeckIdxRef = useRef<0 | 1>(0);
  const crossfadeActiveRef = useRef(false);
  const sessionStartRef = useRef<{ song: Song; startedAt: number } | null>(null);
  const queueRef = useRef(queue);
  queueRef.current = queue;
  const prefsRef = useRef(lib.preferences);
  prefsRef.current = lib.preferences;

  const setActiveTab = useCallback((tab: NavTab) => {
    setDetailRoute(null);
    setActiveTabState(tab);
  }, []);

  const openDetail = useCallback((route: DetailRoute) => setDetailRoute(route), []);
  const closeDetail = useCallback(() => setDetailRoute(null), []);

  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty('--blob-0', palette.blobs[0]);
    root.style.setProperty('--blob-1', palette.blobs[1]);
    root.style.setProperty('--blob-2', palette.blobs[2]);
    root.style.setProperty('--blob-3', palette.blobs[3]);
    root.style.setProperty('--lyrics-scale', String(lib.preferences.lyricsFontScale));
  }, [palette, lib.preferences.lyricsFontScale]);

  const currentSong = useMemo(() => getCurrentTrack(queue), [queue]);

  const flushListeningRecord = useCallback(
    (completed: boolean) => {
      const sess = sessionStartRef.current;
      if (!sess) return;
      const elapsed = Date.now() - sess.startedAt;
      sessionStartRef.current = null;
      if (elapsed < 4000) return;

      lib.appendListeningRecord({
        id: `rec-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        songKey: getSongKey(sess.song),
        song: sess.song,
        playedAt: sess.startedAt,
        listenedMs: Math.min(elapsed, sess.song.durationMs || elapsed),
        completed,
      });
    },
    [lib.appendListeningRecord]
  );

  const ensureDecks = useCallback(() => {
    if (!decksRef.current) {
      const a0 = new Audio();
      const a1 = new Audio();
      a0.crossOrigin = 'anonymous';
      a1.crossOrigin = 'anonymous';
      a0.preload = 'auto';
      a1.preload = 'auto';
      decksRef.current = [a0, a1];
    }
    return decksRef.current;
  }, []);

  const getActiveDeck = useCallback(() => ensureDecks()[activeDeckIdxRef.current], [ensureDecks]);

  useEffect(() => {
    if (!decksRef.current || crossfadeActiveRef.current) return;
    decksRef.current[activeDeckIdxRef.current].volume = lib.preferences.volume;
  }, [lib.preferences.volume]);

  const loadAndPlaySong = useCallback(
    async (song: Song, useCrossfade = false) => {
      flushListeningRecord(false);
      setIsBuffering(true);
      setLyricsOffsetMs(0);
      setPositionMs(0);
      setDurationMs(song.durationMs ?? 0);

      void extractArtworkPalette(song.coverUrl).then(setPalette);

      const key = getSongKey(song);
      const localLrc = lib.localLrcMapRef.current.get(key);
      if (localLrc) {
        const isTtml = localLrc.trim().startsWith('<');
        setLyrics(
          parseLyricsPayload(
            isTtml
              ? { main: { format: 'ttml', text: localLrc }, provider: '本地歌词' }
              : { lrc: localLrc, provider: '本地歌词' },
            { filterMetadata: prefsRef.current.lyricsFilterMetadata }
          )
        );
      } else {
        setLyrics({ instrumental: false, isWordTimed: false, lines: [] });
        void bridgeApi
          .resolveLyrics(song, true)
          .then(({ lyrics: payload }) => {
            setLyrics(parseLyricsPayload(payload, { filterMetadata: prefsRef.current.lyricsFilterMetadata }));
          })
          .catch(() => {});
      }

      try {
        let resolved: AudioSource;
        const localUrl = lib.localAudioUrlsRef.current.get(key);
        if (localUrl) {
          resolved = {
            url: localUrl,
            quality: 'lossless',
            format: String(song.data?.format || 'local'),
            size: typeof song.data?.size === 'number' ? song.data.size : undefined,
            durationMs: song.durationMs,
            resolvedBy: '本地离线文件',
          };
        } else {
          const desired = prefsRef.current.alwaysHighestQuality ? 'jymaster' : prefsRef.current.preferredQuality;
          const res = await bridgeApi.resolvePlayback(song, desired);
          resolved = res.audio;
        }

        setCurrentAudio(resolved);
        const decks = ensureDecks();
        const prevIdx = activeDeckIdxRef.current;
        const prevDeck = decks[prevIdx];
        const shouldFade =
          useCrossfade &&
          prefsRef.current.autoMixEnabled &&
          prefsRef.current.crossfadeSeconds > 0 &&
          !prevDeck.paused;

        const nextIdx: 0 | 1 = shouldFade ? (prevIdx === 0 ? 1 : 0) : prevIdx;
        const nextDeck = decks[nextIdx];
        activeDeckIdxRef.current = nextIdx;
        nextDeck.src = buildProxiedAudioUrl(resolved.url);
        nextDeck.currentTime = 0;

        if (shouldFade) {
          crossfadeActiveRef.current = true;
          nextDeck.volume = 0;
          await nextDeck.play();
          const fadeMs = prefsRef.current.crossfadeSeconds * 1000;
          const start = performance.now();
          const targetVol = prefsRef.current.volume;
          const prevStartVol = prevDeck.volume;
          const stepFade = (now: number) => {
            const p = Math.min(1, (now - start) / fadeMs);
            nextDeck.volume = targetVol * p;
            prevDeck.volume = prevStartVol * (1 - p);
            if (p < 1) requestAnimationFrame(stepFade);
            else {
              prevDeck.pause();
              prevDeck.currentTime = 0;
              crossfadeActiveRef.current = false;
            }
          };
          requestAnimationFrame(stepFade);
        } else {
          decks[nextIdx === 0 ? 1 : 0].pause();
          nextDeck.volume = prefsRef.current.volume;
          await nextDeck.play();
        }

        sessionStartRef.current = { song, startedAt: Date.now() };
        setIsPlaying(true);
        setIsBuffering(false);

        if ('mediaSession' in navigator) {
          navigator.mediaSession.metadata = new MediaMetadata({
            title: song.title,
            artist: formatArtists(song.artists),
            album: typeof song.album === 'string' ? song.album : (song.album?.name ?? 'Coda-Omni'),
            artwork: song.coverUrl
              ? [{ src: buildProxiedImageUrl(song.coverUrl) || song.coverUrl, sizes: '512x512' }]
              : [],
          });
        }
      } catch (err) {
        setIsBuffering(false);
        setIsPlaying(false);
        notify(`播放失败：${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [ensureDecks, flushListeningRecord, lib.localAudioUrlsRef, lib.localLrcMapRef, notify]
  );

  const playNext = useCallback(
    async (manual = true) => {
      const { state: nextQueue, track } = advanceQueue(queueRef.current, { manual });
      setQueue(nextQueue);
      if (track) await loadAndPlaySong(track, !manual);
      else setIsPlaying(false);
    },
    [loadAndPlaySong]
  );

  const playPrevious = useCallback(async () => {
    const activeDeck = getActiveDeck();
    if (activeDeck.currentTime > 4) {
      activeDeck.currentTime = 0;
      setPositionMs(0);
      return;
    }
    const { state: prevQueue, track } = retreatQueue(queueRef.current);
    setQueue(prevQueue);
    if (track) await loadAndPlaySong(track, false);
  }, [getActiveDeck, loadAndPlaySong]);

  const playTracks = useCallback(
    async (songs: Song[], startIndex = 0) => {
      if (songs.length === 0) return;
      const nextQueue = setQueueTracks(songs, startIndex, queueRef.current.mode);
      setQueue(nextQueue);
      const target = getCurrentTrack(nextQueue);
      if (target) await loadAndPlaySong(target, false);
    },
    [loadAndPlaySong]
  );

  const togglePlayPause = useCallback(() => {
    const deck = getActiveDeck();
    if (!deck.src) return;
    if (deck.paused) void deck.play().then(() => setIsPlaying(true));
    else {
      deck.pause();
      setIsPlaying(false);
    }
  }, [getActiveDeck]);

  const seekToMs = useCallback(
    (ms: number) => {
      const deck = getActiveDeck();
      if (!deck.src) return;
      deck.currentTime = Math.max(0, ms / 1000);
      setPositionMs(ms);
    },
    [getActiveDeck]
  );

  const cyclePlayMode = useCallback(() => {
    const modes: PlayMode[] = ['repeat-all', 'shuffle', 'repeat-one', 'sequence'];
    const labels: Record<PlayMode, string> = {
      'repeat-all': '列表循环',
      shuffle: '随机播放',
      'repeat-one': '单曲循环',
      sequence: '顺序播放',
    };
    setQueue((prev) => {
      const nextMode = modes[(modes.indexOf(prev.mode) + 1) % modes.length]!;
      notify(`已切换为：${labels[nextMode]}`);
      return setQueueMode(prev, nextMode);
    });
  }, [notify]);

  const addToNext = useCallback(
    (song: Song) => {
      setQueue((prev) => enqueueNext(prev, song));
      notify(`已添加到下一首播放：${song.title}`);
    },
    [notify]
  );

  const removeQueueItem = useCallback((orderIndex: number) => {
    setQueue((prev) => removeAtOrderIndex(prev, orderIndex));
  }, []);

  const playAtQueueIndex = useCallback(
    async (orderIndex: number) => {
      const nextQ = { ...queueRef.current, cursor: orderIndex };
      setQueue(nextQ);
      const target = getCurrentTrack(nextQ);
      if (target) await loadAndPlaySong(target, false);
    },
    [loadAndPlaySong]
  );

  useEffect(() => {
    const decks = ensureDecks();
    let rafId = 0;
    const tick = () => {
      const active = decks[activeDeckIdxRef.current];
      if (!active.paused) {
        setPositionMs(Math.round(active.currentTime * 1000));
        if (Number.isFinite(active.duration) && active.duration > 0) {
          setDurationMs(Math.round(active.duration * 1000));
        }
        if (
          prefsRef.current.autoMixEnabled &&
          prefsRef.current.crossfadeSeconds > 0 &&
          !crossfadeActiveRef.current &&
          Number.isFinite(active.duration) &&
          active.duration > prefsRef.current.crossfadeSeconds + 4 &&
          active.duration - active.currentTime <= prefsRef.current.crossfadeSeconds
        ) {
          flushListeningRecord(true);
          void playNext(false);
        }
      }
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);

    const onEnded = (idx: 0 | 1) => () => {
      if (activeDeckIdxRef.current !== idx) return;
      flushListeningRecord(true);
      void playNext(false);
    };
    const h0 = onEnded(0);
    const h1 = onEnded(1);
    decks[0].addEventListener('ended', h0);
    decks[1].addEventListener('ended', h1);
    return () => {
      cancelAnimationFrame(rafId);
      decks[0].removeEventListener('ended', h0);
      decks[1].removeEventListener('ended', h1);
    };
  }, [ensureDecks, flushListeningRecord, playNext]);

  useEffect(() => {
    if (!('mediaSession' in navigator)) return;
    navigator.mediaSession.setActionHandler('play', togglePlayPause);
    navigator.mediaSession.setActionHandler('pause', togglePlayPause);
    navigator.mediaSession.setActionHandler('previoustrack', () => void playPrevious());
    navigator.mediaSession.setActionHandler('nexttrack', () => void playNext(true));
  }, [playNext, playPrevious, togglePlayPause]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
      if (e.code === 'Space') {
        e.preventDefault();
        togglePlayPause();
      } else if (e.key === 'Escape' && nowPlayingOpen) {
        setNowPlayingOpen(false);
      } else if (e.ctrlKey && e.key === 'ArrowRight') {
        e.preventDefault();
        void playNext(true);
      } else if (e.ctrlKey && e.key === 'ArrowLeft') {
        e.preventDefault();
        void playPrevious();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [nowPlayingOpen, playNext, playPrevious, togglePlayPause]);

  useEffect(() => {
    if (!sleepTimerEndsAt) return;
    const timer = setInterval(() => {
      if (Date.now() >= sleepTimerEndsAt) {
        getActiveDeck().pause();
        setIsPlaying(false);
        setSleepTimerEndsAt(null);
        notify('睡眠定时已到，已暂停播放');
      }
    }, 1000);
    return () => clearInterval(timer);
  }, [getActiveDeck, notify, sleepTimerEndsAt]);

  const setSleepTimerMinutes = useCallback(
    (minutes: number | null) => {
      if (minutes === null) {
        setSleepTimerEndsAt(null);
        notify('已取消睡眠定时');
      } else {
        setSleepTimerEndsAt(Date.now() + minutes * 60_000);
        notify(`已设置睡眠定时：${minutes} 分钟后暂停`);
      }
    },
    [notify]
  );

  const value: AppContextValue = {
    activeTab,
    setActiveTab,
    detailRoute,
    openDetail,
    closeDetail,
    nowPlayingOpen,
    setNowPlayingOpen,
    selectedSourceId,
    setSelectedSourceId,
    ...bridge,
    queue,
    currentSong,
    currentAudio,
    isPlaying,
    isBuffering,
    positionMs,
    durationMs,
    palette,
    lyrics,
    lyricsOffsetMs,
    setLyricsOffsetMs,
    sleepTimerEndsAt,
    setSleepTimerMinutes,
    playTracks,
    togglePlayPause,
    playNext,
    playPrevious,
    seekToMs,
    cyclePlayMode,
    addToNext,
    removeQueueItem,
    playAtQueueIndex,
    likedSongs: lib.likedSongs,
    isSongLiked: lib.isSongLiked,
    toggleLikeSong: lib.toggleLikeSong,
    localPlaylists: lib.localPlaylists,
    createLocalPlaylist: lib.createLocalPlaylist,
    deleteLocalPlaylist: lib.deleteLocalPlaylist,
    addSongToLocalPlaylist: lib.addSongToLocalPlaylist,
    removeSongFromLocalPlaylist: lib.removeSongFromLocalPlaylist,
    localTracks: lib.localTracks,
    importLocalAudioFiles: lib.importLocalAudioFiles,
    history: lib.history,
    preferences: lib.preferences,
    isDarkTheme:
      lib.preferences.themeMode === 'system'
        ? typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches
        : lib.preferences.themeMode === 'dark',
    updatePreferences: lib.updatePreferences,
    syncToBridge: () => lib.syncToBridge(bridge.pluginRepos, currentSong, positionMs),
    syncFromBridge: lib.syncFromBridge,
    exportSnapshotJson: () => JSON.stringify(lib.buildSnapshot(bridge.pluginRepos, currentSong, positionMs), null, 2),
    importSnapshotJson: lib.importSnapshotJson,
    toasts,
    notify,
  };

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error('useApp 必须在 AppProvider 内部调用');
  return ctx;
}
