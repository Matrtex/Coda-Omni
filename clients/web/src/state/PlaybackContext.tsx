// 播放队列、音源解析、歌词同步、睡眠定时与系统 MediaSession 控制上下文。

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
  QUALITY_DISPLAY_NAME,
  removeAtOrderIndex,
  retreatQueue,
  setQueueMode,
  setQueueTracks,
} from '@coda-omni/core';
import type {
  ArtworkPalette,
  AudioSource,
  ListeningRecord,
  ParsedLyrics,
  PlayMode,
  PlaybackQueueState,
  Quality,
  Song,
  UserPreferences,
} from '@coda-omni/core';
import { extractArtworkPalette } from '../services/artworkColor';
import { DualDeckAudioEngine } from '../services/audioEngine';
import { bridgeApi, buildProxiedAudioUrl, buildProxiedImageUrl } from '../services/bridge';
import { useNavigation } from './NavigationContext';
import { PlaybackProgressContext } from './PlaybackProgressContext';

export interface PlaybackContextValue {
  queue: PlaybackQueueState;
  currentSong: Song | null;
  currentAudio: AudioSource | null;
  isPlaying: boolean;
  isBuffering: boolean;
  palette: ArtworkPalette;
  lyrics: ParsedLyrics;
  lyricsOffsetMs: number;
  setLyricsOffsetMs: React.Dispatch<React.SetStateAction<number>>;
  sleepTimerEndsAt: number | null;
  setSleepTimerMinutes: (minutes: number | null) => void;
  getCurrentPositionMs: () => number;
  playTracks: (songs: Song[], startIndex?: number) => Promise<void>;
  togglePlayPause: () => void;
  playNext: (manual?: boolean) => Promise<void>;
  playPrevious: () => Promise<void>;
  seekToMs: (ms: number) => void;
  cyclePlayMode: () => void;
  addToNext: (song: Song) => void;
  removeQueueItem: (orderIndex: number) => void;
  playAtQueueIndex: (orderIndex: number) => Promise<void>;
  switchQuality: (quality: Quality) => Promise<void>;
}

interface PlaybackProviderProps {
  preferences: UserPreferences;
  updatePreferences: (patch: Partial<UserPreferences>) => void;
  localAudioUrlsRef: React.MutableRefObject<Map<string, string>>;
  localLrcMapRef: React.MutableRefObject<Map<string, string>>;
  appendListeningRecord: (record: ListeningRecord) => void;
  children: React.ReactNode;
}

const PlaybackContext = createContext<PlaybackContextValue | null>(null);

export const PlaybackProvider: React.FC<PlaybackProviderProps> = ({
  preferences,
  updatePreferences,
  localAudioUrlsRef,
  localLrcMapRef,
  appendListeningRecord,
  children,
}) => {
  const { nowPlayingOpen, setNowPlayingOpen, notify } = useNavigation();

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

  const engineRef = useRef<DualDeckAudioEngine | null>(null);
  const loadSeqRef = useRef(0);
  const sessionStartRef = useRef<{ song: Song; startedAt: number } | null>(null);
  const queueRef = useRef(queue);
  queueRef.current = queue;
  const prefsRef = useRef(preferences);
  prefsRef.current = preferences;
  const positionRef = useRef(0);
  positionRef.current = positionMs;

  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty('--blob-0', palette.blobs[0]);
    root.style.setProperty('--blob-1', palette.blobs[1]);
    root.style.setProperty('--blob-2', palette.blobs[2]);
    root.style.setProperty('--blob-3', palette.blobs[3]);
    root.style.setProperty('--lyrics-scale', String(preferences.lyricsFontScale));
  }, [palette, preferences.lyricsFontScale]);

  const currentSong = useMemo(() => getCurrentTrack(queue), [queue]);

  const flushListeningRecord = useCallback(
    (completed: boolean) => {
      const sess = sessionStartRef.current;
      if (!sess) return;
      const elapsed = Date.now() - sess.startedAt;
      sessionStartRef.current = null;
      if (elapsed < 4000) return;

      appendListeningRecord({
        id: `rec-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        songKey: getSongKey(sess.song),
        song: sess.song,
        playedAt: sess.startedAt,
        listenedMs: Math.min(elapsed, sess.song.durationMs || elapsed),
        completed,
      });
    },
    [appendListeningRecord]
  );

  const loadAndPlaySong = useCallback(
    async (song: Song, useCrossfade = false) => {
      const seq = ++loadSeqRef.current;
      flushListeningRecord(false);
      setIsBuffering(true);
      setLyricsOffsetMs(0);
      setPositionMs(0);
      setDurationMs(song.durationMs ?? 0);

      void extractArtworkPalette(song.coverUrl).then((nextPalette) => {
        if (loadSeqRef.current === seq) setPalette(nextPalette);
      });

      const key = getSongKey(song);
      const localLrc = localLrcMapRef.current.get(key);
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
            if (loadSeqRef.current === seq) {
              setLyrics(parseLyricsPayload(payload, { filterMetadata: prefsRef.current.lyricsFilterMetadata }));
            }
          })
          .catch(() => {});
      }

      try {
        let resolved: AudioSource;
        const localUrl = localAudioUrlsRef.current.get(key);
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

        if (loadSeqRef.current !== seq) return;
        setCurrentAudio(resolved);
        const engine = engineRef.current;
        if (engine) {
          await engine.playSource(resolved.proxiedUrl || buildProxiedAudioUrl(resolved.url), {
            enabled: useCrossfade && prefsRef.current.autoMixEnabled,
            seconds: prefsRef.current.crossfadeSeconds,
            targetVolume: prefsRef.current.volume,
          });
        }
        if (loadSeqRef.current !== seq) return;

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
        if (loadSeqRef.current !== seq) return;
        engineRef.current?.resetAutoCrossfadeLatch();
        setIsBuffering(false);
        setIsPlaying(false);
        notify(`播放失败：${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [flushListeningRecord, localAudioUrlsRef, localLrcMapRef, notify]
  );

  const playNext = useCallback(
    async (manual = true) => {
      const { state: nextQueue, track } = advanceQueue(queueRef.current, { manual });
      setQueue(nextQueue);
      if (track) {
        await loadAndPlaySong(track, !manual);
      } else {
        engineRef.current?.resetAutoCrossfadeLatch();
        setIsPlaying(false);
      }
    },
    [loadAndPlaySong]
  );

  const playNextRef = useRef(playNext);
  playNextRef.current = playNext;
  const flushRef = useRef(flushListeningRecord);
  flushRef.current = flushListeningRecord;

  useEffect(() => {
    const engine = new DualDeckAudioEngine({
      onProgress: (pos, dur) => {
        setPositionMs(pos);
        if (dur !== undefined) setDurationMs(dur);
      },
      onAutoCrossfadeTrigger: () => {
        flushRef.current(true);
        void playNextRef.current(false);
      },
      onTrackEnded: () => {
        flushRef.current(true);
        void playNextRef.current(false);
      },
    });
    engine.setAutoMixProvider(() => ({
      enabled: prefsRef.current.autoMixEnabled,
      seconds: prefsRef.current.crossfadeSeconds,
    }));
    engineRef.current = engine;
    return () => {
      engine.dispose();
      engineRef.current = null;
    };
  }, []);

  useEffect(() => {
    engineRef.current?.setVolume(preferences.volume);
  }, [preferences.volume]);

  const playPrevious = useCallback(async () => {
    const engine = engineRef.current;
    if (engine && engine.currentTimeSec > 4) {
      engine.seekToMs(0);
      setPositionMs(0);
      return;
    }
    const { state: prevQueue, track } = retreatQueue(queueRef.current);
    setQueue(prevQueue);
    if (track) await loadAndPlaySong(track, false);
  }, [loadAndPlaySong]);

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
    const engine = engineRef.current;
    if (!engine || !engine.hasSource) return;
    if (engine.isPaused) {
      void engine.resume().then(() => setIsPlaying(true));
    } else {
      engine.pause();
      setIsPlaying(false);
    }
  }, []);

  const seekToMs = useCallback((ms: number) => {
    const engine = engineRef.current;
    if (!engine || !engine.hasSource) return;
    engine.seekToMs(ms);
    setPositionMs(ms);
  }, []);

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

  const switchQuality = useCallback(
    async (quality: Quality) => {
      updatePreferences({ preferredQuality: quality, alwaysHighestQuality: false });
      const active = getCurrentTrack(queueRef.current);
      const label = QUALITY_DISPLAY_NAME[quality] ?? quality;
      if (!active) {
        notify(`已切换偏好音质：${label}`);
        return;
      }
      if (localAudioUrlsRef.current.has(getSongKey(active))) {
        notify('本地离线曲目默认以原始无损品质播放');
        return;
      }

      const seq = ++loadSeqRef.current;
      const resumeMs = positionRef.current;
      const engine = engineRef.current;
      const wasPlaying = Boolean(engine && !engine.isPaused);
      setIsBuffering(true);
      try {
        const res = await bridgeApi.resolvePlayback(active, quality);
        if (loadSeqRef.current !== seq) return;
        const resolved = res.audio;
        setCurrentAudio(resolved);
        if (engine) {
          await engine.switchSourceSeamless(
            resolved.proxiedUrl || buildProxiedAudioUrl(resolved.url),
            resumeMs,
            wasPlaying,
            prefsRef.current.volume
          );
        }
        if (loadSeqRef.current !== seq) return;
        setIsPlaying(wasPlaying);
        setIsBuffering(false);
        const resolvedLabel = resolved.quality ? QUALITY_DISPLAY_NAME[resolved.quality] : undefined;
        notify(`已切换音质：${resolvedLabel ?? label}`);
      } catch (err) {
        if (loadSeqRef.current !== seq) return;
        setIsBuffering(false);
        notify(`切换音质失败：${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [localAudioUrlsRef, notify, updatePreferences]
  );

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
  }, [nowPlayingOpen, playNext, playPrevious, setNowPlayingOpen, togglePlayPause]);

  useEffect(() => {
    if (!sleepTimerEndsAt) return;
    const timer = setInterval(() => {
      if (Date.now() >= sleepTimerEndsAt) {
        engineRef.current?.pause();
        setIsPlaying(false);
        setSleepTimerEndsAt(null);
        notify('睡眠定时已到，已暂停播放');
      }
    }, 1000);
    return () => clearInterval(timer);
  }, [notify, sleepTimerEndsAt]);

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

  const getCurrentPositionMs = useCallback(() => positionRef.current, []);

  const playbackValue = useMemo<PlaybackContextValue>(
    () => ({
      queue,
      currentSong,
      currentAudio,
      isPlaying,
      isBuffering,
      palette,
      lyrics,
      lyricsOffsetMs,
      setLyricsOffsetMs,
      sleepTimerEndsAt,
      setSleepTimerMinutes,
      getCurrentPositionMs,
      playTracks,
      togglePlayPause,
      playNext,
      playPrevious,
      seekToMs,
      cyclePlayMode,
      addToNext,
      removeQueueItem,
      playAtQueueIndex,
      switchQuality,
    }),
    [
      queue,
      currentSong,
      currentAudio,
      isPlaying,
      isBuffering,
      palette,
      lyrics,
      lyricsOffsetMs,
      sleepTimerEndsAt,
      setSleepTimerMinutes,
      getCurrentPositionMs,
      playTracks,
      togglePlayPause,
      playNext,
      playPrevious,
      seekToMs,
      cyclePlayMode,
      addToNext,
      removeQueueItem,
      playAtQueueIndex,
      switchQuality,
    ]
  );

  const progressValue = useMemo(() => ({ positionMs, durationMs }), [positionMs, durationMs]);

  return (
    <PlaybackContext.Provider value={playbackValue}>
      <PlaybackProgressContext.Provider value={progressValue}>{children}</PlaybackProgressContext.Provider>
    </PlaybackContext.Provider>
  );
};

export function usePlayback(): PlaybackContextValue {
  const ctx = useContext(PlaybackContext);
  if (!ctx) throw new Error('usePlayback 必须在 PlaybackProvider 内部调用');
  return ctx;
}
