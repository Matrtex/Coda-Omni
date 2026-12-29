// 播放队列、音源解析、歌词同步、睡眠定时与系统 MediaSession 控制上下文。

import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import {
  advanceQueue,
  createEmptyQueue,
  DEFAULT_PALETTE,
  enqueueNext,
  getCurrentTrack,
  getSongKey,
  parseLyricsPayload,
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
  TrackQualityOption,
  UserPreferences,
} from '@coda-omni/core';
import { extractArtworkPalette } from '../services/artworkColor';
import { DualDeckAudioEngine } from '../services/audioEngine';
import { bridgeApi, buildProxiedAudioUrl, buildProxiedImageUrl } from '../services/bridge';
import { useNavigation } from './NavigationContext';
import { PlaybackProgressContext } from './PlaybackProgressContext';
import {
  buildLocalTrackQualities,
  findQualityOption,
  formatResolvedAudioQualityLabel,
  qualityOptionsForTrack,
  resolveQualityDisplayLabel,
  STANDARD_QUALITY_KEYS,
  updateMediaSessionMetadata,
} from './playbackQuality';
import { usePlaybackSideEffects } from './usePlaybackSideEffects';

export interface PlaybackContextValue {
  queue: PlaybackQueueState;
  currentSong: Song | null;
  currentAudio: AudioSource | null;
  trackQualities: TrackQualityOption[];
  qualitySourceName: string;
  currentQualityId: string;
  unavailableMessage: string | null;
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
  switchQuality: (quality: Quality | string) => Promise<void>;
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
  const [trackQualities, setTrackQualities] = useState<TrackQualityOption[]>([]);
  const [qualitySourceName, setQualitySourceName] = useState('');
  const [currentQualityId, setCurrentQualityId] = useState<string>(preferences.preferredQuality);
  const [unavailableMessage, setUnavailableMessage] = useState<string | null>(null);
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
  const currentAudioUrlRef = useRef<string | null>(null);
  const trackQualitiesRef = useRef<TrackQualityOption[]>([]);
  trackQualitiesRef.current = trackQualities;
  const qualitySwitchTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const qualitySwitchAbortRef = useRef<AbortController | null>(null);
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

  const cancelPendingQualitySwitch = useCallback(() => {
    if (qualitySwitchTimerRef.current) {
      clearTimeout(qualitySwitchTimerRef.current);
      qualitySwitchTimerRef.current = null;
    }
    if (qualitySwitchAbortRef.current) {
      qualitySwitchAbortRef.current.abort();
      qualitySwitchAbortRef.current = null;
    }
  }, []);

  const loadAndPlaySong = useCallback(
    async (song: Song, useCrossfade = false) => {
      cancelPendingQualitySwitch();
      const seq = ++loadSeqRef.current;
      flushListeningRecord(false);
      setIsBuffering(true);
      setUnavailableMessage(null);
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
        let trialNotice: string | undefined;
        const localUrl = localAudioUrlsRef.current.get(key);
        if (localUrl) {
          setTrackQualities(buildLocalTrackQualities(song));
          setQualitySourceName('本地离线');
          setCurrentQualityId('lossless');
          resolved = {
            url: localUrl,
            quality: 'lossless',
            format: String(song.data?.format || 'local'),
            size: typeof song.data?.size === 'number' ? song.data.size : undefined,
            durationMs: song.durationMs,
            resolvedBy: '本地离线文件',
          };
        } else {
          setTrackQualities([]);
          setQualitySourceName('');
          setCurrentQualityId('');
          setCurrentAudio(null);
          const catalog = bridgeApi
            .getTrackQualities(song)
            .then((qRes) => {
              if (loadSeqRef.current !== seq) return;
              setTrackQualities(qualityOptionsForTrack(qRes));
              if (qRes.sourceName) setQualitySourceName(qRes.sourceName);
              return true;
            })
            .catch(() => false);

          const desired = prefsRef.current.alwaysHighestQuality ? 'jymaster' : prefsRef.current.preferredQuality;
          const res = await bridgeApi.resolvePlayback(song, desired, { allowCrossSourceFallback: false });
          if (loadSeqRef.current !== seq) return;
          if (res.sourceName) setQualitySourceName(res.sourceName);
          // 播放响应仅含静态声明，不能覆盖先返回的单曲档位或短暂开放受限选项。
          void catalog.then((loaded) => {
            if (loadSeqRef.current === seq && !loaded) {
              setTrackQualities(qualityOptionsForTrack(undefined, res.availableQualities));
            }
          });
          if (res.status === 'unavailable' || !res.audio) {
            const msg = res.message || '当前原平台暂不可播放该曲目';
            currentAudioUrlRef.current = null;
            setCurrentAudio(null);
            setUnavailableMessage(msg);
            engineRef.current?.pause();
            engineRef.current?.resetAutoCrossfadeLatch();
            setIsBuffering(false);
            setIsPlaying(false);
            notify(msg);
            return;
          }
          const isTrial = Boolean(
            res.status === 'trial_only' || res.audio.isTrial || res.audio.trial || res.audio.isPreview
          );
          resolved = isTrial ? { ...res.audio, isTrial: true } : res.audio;
          setCurrentQualityId(resolved.quality || desired);
          if (isTrial) {
            trialNotice = res.message || '当前曲目仅支持原平台试听片段';
          }
        }

        if (loadSeqRef.current !== seq) return;
        const playUrl = resolved.proxiedUrl || buildProxiedAudioUrl(resolved.url);
        currentAudioUrlRef.current = playUrl;
        setCurrentAudio(resolved);
        const engine = engineRef.current;
        if (engine) {
          await engine.playSource(playUrl, {
            enabled: useCrossfade && prefsRef.current.autoMixEnabled,
            seconds: prefsRef.current.crossfadeSeconds,
            targetVolume: prefsRef.current.volume,
          });
        }
        if (loadSeqRef.current !== seq) return;

        sessionStartRef.current = { song, startedAt: Date.now() };
        setIsPlaying(true);
        setIsBuffering(false);
        if (trialNotice) notify(trialNotice);
        updateMediaSessionMetadata(song, buildProxiedImageUrl(song.coverUrl));
      } catch (err) {
        if (loadSeqRef.current !== seq) return;
        engineRef.current?.resetAutoCrossfadeLatch();
        setIsBuffering(false);
        setIsPlaying(false);
        notify(`播放失败：${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [cancelPendingQualitySwitch, flushListeningRecord, localAudioUrlsRef, localLrcMapRef, notify]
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
      cancelPendingQualitySwitch();
      engine.dispose();
      engineRef.current = null;
    };
  }, [cancelPendingQualitySwitch]);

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
    async (qualityId: Quality | string) => {
      const targetId = String(qualityId || '').trim();
      if (!targetId) return;
      const option = findQualityOption(trackQualitiesRef.current, targetId);
      if (!option?.available || option.selectable === false) {
        notify(option?.reason?.trim() || '暂不可用');
        return;
      }
      const active = getCurrentTrack(queueRef.current);
      const label = resolveQualityDisplayLabel(targetId, trackQualitiesRef.current);
      if (!active) return;
      if (localAudioUrlsRef.current.has(getSongKey(active))) {
        notify('本地离线曲目默认以原始无损品质播放');
        return;
      }

      cancelPendingQualitySwitch();
      const seq = ++loadSeqRef.current;
      const controller = new AbortController();
      qualitySwitchAbortRef.current = controller;

      await new Promise<void>((resolve) => {
        qualitySwitchTimerRef.current = setTimeout(() => {
          qualitySwitchTimerRef.current = null;
          resolve();
        }, 160);
      });
      if (controller.signal.aborted || loadSeqRef.current !== seq) return;

      const resumeMs = positionRef.current;
      const engine = engineRef.current;
      const wasPlaying = Boolean(engine && !engine.isPaused);
      setIsBuffering(true);
      try {
        const res = await bridgeApi.resolvePlayback(active, targetId, {
          allowQualityDowngrade: false,
          allowCrossSourceFallback: false,
          signal: controller.signal,
        });
        if (controller.signal.aborted || loadSeqRef.current !== seq) return;
        if (res.status === 'unavailable' || !res.audio) {
          setIsBuffering(false);
          notify(res.message || `当前曲目暂不支持「${label}」档位`);
          return;
        }
        const resolved = res.audio;
        const isTrial = Boolean(
          res.status === 'trial_only' || resolved.isTrial || resolved.trial || resolved.isPreview
        );
        if (isTrial || (resolved.quality && resolved.quality !== targetId)) {
          setIsBuffering(false);
          notify(res.message || `当前曲目暂不支持「${label}」档位`);
          return;
        }
        if (STANDARD_QUALITY_KEYS.has(targetId)) {
          updatePreferences({ preferredQuality: targetId as Quality, alwaysHighestQuality: false });
        }
        const nextUrl = resolved.proxiedUrl || buildProxiedAudioUrl(resolved.url);
        const resolvedLabel = formatResolvedAudioQualityLabel(
          resolved,
          trackQualitiesRef.current,
          resolved.quality || targetId
        );
        setUnavailableMessage(null);
        setCurrentAudio(resolved);
        setCurrentQualityId(resolved.quality || targetId);

        if (currentAudioUrlRef.current && nextUrl === currentAudioUrlRef.current) {
          setIsBuffering(false);
          notify(`当前已是「${resolvedLabel}」流`);
          return;
        }

        currentAudioUrlRef.current = nextUrl;
        if (engine) {
          await engine.switchSourceSeamless(nextUrl, resumeMs, wasPlaying, prefsRef.current.volume);
        }
        if (controller.signal.aborted || loadSeqRef.current !== seq) return;
        setIsPlaying(wasPlaying);
        setIsBuffering(false);
        notify(`已切换音质：${resolvedLabel}`);
      } catch (err) {
        if (controller.signal.aborted || loadSeqRef.current !== seq) return;
        setIsBuffering(false);
        notify(`切换音质失败：${err instanceof Error ? err.message : String(err)}`);
      }
    },
    [cancelPendingQualitySwitch, localAudioUrlsRef, notify, updatePreferences]
  );

  usePlaybackSideEffects({
    engineRef,
    nowPlayingOpen,
    setNowPlayingOpen,
    sleepTimerEndsAt,
    setSleepTimerEndsAt,
    setIsPlaying,
    togglePlayPause,
    playNext,
    playPrevious,
    notify,
  });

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
      queue, currentSong, currentAudio, trackQualities, qualitySourceName, currentQualityId,
      unavailableMessage, isPlaying, isBuffering, palette, lyrics, lyricsOffsetMs,
      setLyricsOffsetMs, sleepTimerEndsAt, setSleepTimerMinutes, getCurrentPositionMs,
      playTracks, togglePlayPause, playNext, playPrevious, seekToMs, cyclePlayMode,
      addToNext, removeQueueItem, playAtQueueIndex, switchQuality,
    }),
    [
      queue, currentSong, currentAudio, trackQualities, qualitySourceName, currentQualityId,
      unavailableMessage, isPlaying, isBuffering, palette, lyrics, lyricsOffsetMs,
      sleepTimerEndsAt, setSleepTimerMinutes, getCurrentPositionMs, playTracks,
      togglePlayPause, playNext, playPrevious, seekToMs, cyclePlayMode, addToNext,
      removeQueueItem, playAtQueueIndex, switchQuality,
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
