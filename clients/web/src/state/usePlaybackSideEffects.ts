// 播放上下文全局副作用 Hook：系统 MediaSession 绑定、全局播控快捷键与睡眠定时器倒计时。

import { useEffect } from 'react';
import type { DualDeckAudioEngine } from '../services/audioEngine';

interface PlaybackSideEffectsOptions {
  engineRef: React.MutableRefObject<DualDeckAudioEngine | null>;
  nowPlayingOpen: boolean;
  setNowPlayingOpen: (open: boolean) => void;
  sleepTimerEndsAt: number | null;
  setSleepTimerEndsAt: React.Dispatch<React.SetStateAction<number | null>>;
  setIsPlaying: React.Dispatch<React.SetStateAction<boolean>>;
  togglePlayPause: () => void;
  playNext: (manual?: boolean) => Promise<void>;
  playPrevious: () => Promise<void>;
  notify: (msg: string) => void;
}

export function usePlaybackSideEffects({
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
}: PlaybackSideEffectsOptions): void {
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
  }, [engineRef, notify, setIsPlaying, setSleepTimerEndsAt, sleepTimerEndsAt]);
}
