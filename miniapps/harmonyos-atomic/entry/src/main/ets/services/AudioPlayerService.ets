// 鸿蒙元服务原生音频引擎：封装 AVPlayer、队列状态机、实时歌词、评论、睡眠定时、跨端同步与桌面卡片回刷。

import { media } from '@kit.MediaKit';
import {
  CommentBrief,
  LyricLine,
  PlayMode,
  PlayStats,
  TrackItem,
  locateLyricIndex,
  parseLrcText
} from '../models/MusicModels';
import { bridgeService } from './BridgeService';

export interface PlayerSnapshot {
  queue: TrackItem[];
  currentIndex: number;
  currentTrack: TrackItem | null;
  isPlaying: boolean;
  currentTimeSec: number;
  durationSec: number;
  playMode: PlayMode;
  lyricOffsetSec: number;
  sleepMinutesLeft: number;
  lyrics: LyricLine[];
  comments: CommentBrief[];
  activeLyricIndex: number;
  favorites: TrackItem[];
  history: TrackItem[];
  stats: PlayStats;
}

type StateListener = (snap: PlayerSnapshot) => void;
type CardSyncHook = (title: string, artist: string, isPlaying: boolean) => void;

export class AudioPlayerService {
  private avPlayer: media.AVPlayer | null = null;
  private listeners: StateListener[] = [];
  private cardHooks: CardSyncHook[] = [];
  private artistCounter: Map<string, number> = new Map();
  private sleepTimerId: number = -1;

  private queue: TrackItem[] = [];
  private currentIndex: number = -1;
  private currentTrack: TrackItem | null = null;
  private isPlaying: boolean = false;
  private currentTimeSec: number = 0;
  private durationSec: number = 0;
  private playMode: PlayMode = 'sequence';
  private lyricOffsetSec: number = 0;
  private sleepMinutesLeft: number = 0;
  private lyrics: LyricLine[] = [];
  private comments: CommentBrief[] = [];
  private activeLyricIndex: number = -1;
  private favorites: TrackItem[] = [];
  private history: TrackItem[] = [];
  private totalPlays: number = 0;
  private totalSeconds: number = 0;

  public registerCardHook(hook: CardSyncHook): void {
    this.cardHooks.push(hook);
  }

  public subscribe(fn: StateListener): () => void {
    this.listeners.push(fn);
    fn(this.getSnapshot());
    return () => {
      const idx = this.listeners.indexOf(fn);
      if (idx >= 0) this.listeners.splice(idx, 1);
    };
  }

  public getSnapshot(): PlayerSnapshot {
    return {
      queue: [...this.queue],
      currentIndex: this.currentIndex,
      currentTrack: this.currentTrack,
      isPlaying: this.isPlaying,
      currentTimeSec: this.currentTimeSec,
      durationSec: this.durationSec,
      playMode: this.playMode,
      lyricOffsetSec: this.lyricOffsetSec,
      sleepMinutesLeft: this.sleepMinutesLeft,
      lyrics: this.lyrics,
      comments: this.comments,
      activeLyricIndex: this.activeLyricIndex,
      favorites: [...this.favorites],
      history: [...this.history],
      stats: {
        totalPlays: this.totalPlays,
        totalSeconds: Math.round(this.totalSeconds),
        topArtist: this.computeTopArtist()
      }
    };
  }

  private emit(): void {
    const snap = this.getSnapshot();
    for (let i = 0; i < this.listeners.length; i++) {
      this.listeners[i](snap);
    }
    const title = snap.currentTrack ? snap.currentTrack.title : 'Coda-Omni';
    const artist = snap.currentTrack ? snap.currentTrack.artist : '免安装原生音乐宿主';
    for (let i = 0; i < this.cardHooks.length; i++) {
      this.cardHooks[i](title, artist, snap.isPlaying);
    }
  }

  private computeTopArtist(): string {
    let best = '暂无';
    let bestCount = 0;
    this.artistCounter.forEach((count: number, artist: string) => {
      if (count > bestCount) {
        bestCount = count;
        best = artist;
      }
    });
    return best;
  }

  private async ensurePlayer(): Promise<media.AVPlayer> {
    if (this.avPlayer !== null) return this.avPlayer;
    const player = await media.createAVPlayer();
    player.on('stateChange', (state: string) => {
      if (state === 'initialized') {
        player.prepare();
      } else if (state === 'prepared') {
        this.durationSec = Math.max(0, player.duration / 1000);
        player.play();
      } else if (state === 'playing') {
        this.isPlaying = true;
        this.emit();
      } else if (state === 'paused' || state === 'stopped') {
        this.isPlaying = false;
        this.emit();
      } else if (state === 'completed') {
        this.isPlaying = false;
        this.playNext(true);
      }
    });
    player.on('timeUpdate', (timeMs: number) => {
      const nextSec = timeMs / 1000;
      const delta = nextSec - this.currentTimeSec;
      if (delta > 0 && delta < 5) {
        this.totalSeconds += delta;
      }
      this.currentTimeSec = nextSec;
      this.activeLyricIndex = locateLyricIndex(this.lyrics, this.currentTimeSec, this.lyricOffsetSec);
      this.emit();
    });
    this.avPlayer = player;
    return player;
  }

  public async playTrack(track: TrackItem, list?: TrackItem[]): Promise<void> {
    if (list && list.length > 0) {
      this.queue = [...list];
    } else if (!this.queue.some((item: TrackItem) => item.id === track.id)) {
      this.queue.push(track);
    }
    this.currentIndex = this.queue.findIndex((item: TrackItem) => item.id === track.id);
    this.currentTrack = track;
    this.currentTimeSec = 0;
    this.durationSec = track.duration || 0;
    this.lyrics = [];
    this.comments = [];
    this.activeLyricIndex = -1;

    this.totalPlays += 1;
    const artistKey = track.artist || '未知歌手';
    this.artistCounter.set(artistKey, (this.artistCounter.get(artistKey) ?? 0) + 1);
    this.history = [track, ...this.history.filter((t: TrackItem) => t.id !== track.id)].slice(0, 50);
    this.emit();

    bridgeService.fetchLyrics(track).then((pair: string[]) => {
      this.lyrics = parseLrcText(pair[0] ?? '', pair[1] ?? '');
      this.activeLyricIndex = locateLyricIndex(this.lyrics, this.currentTimeSec, this.lyricOffsetSec);
      this.emit();
    }).catch(() => {});

    bridgeService.fetchComments(track).then((cmts: CommentBrief[]) => {
      this.comments = cmts;
      this.emit();
    }).catch(() => {});

    const playableUrl = await bridgeService.resolveTrackUrl(track);
    if (!playableUrl) return;

    const player = await this.ensurePlayer();
    await player.reset();
    player.url = playableUrl;
  }

  public async togglePlay(): Promise<void> {
    if (!this.avPlayer || !this.currentTrack) return;
    if (this.isPlaying) {
      await this.avPlayer.pause();
    } else {
      await this.avPlayer.play();
    }
  }

  public seekTo(seconds: number): void {
    if (!this.avPlayer || !this.currentTrack) return;
    const clamped = Math.max(0, Math.min(seconds, this.durationSec || seconds));
    this.avPlayer.seek(Math.floor(clamped * 1000));
    this.currentTimeSec = clamped;
    this.emit();
  }

  public playNext(autoEnd: boolean = false): void {
    if (this.queue.length === 0) return;
    if (autoEnd && this.playMode === 'single' && this.currentTrack) {
      this.playTrack(this.currentTrack);
      return;
    }
    let nextIdx = this.currentIndex + 1;
    if (this.playMode === 'shuffle' && this.queue.length > 1) {
      nextIdx = Math.floor(Math.random() * this.queue.length);
    } else if (nextIdx >= this.queue.length) {
      nextIdx = 0;
    }
    this.playTrack(this.queue[nextIdx]);
  }

  public playPrev(): void {
    if (this.queue.length === 0) return;
    let prevIdx = this.currentIndex - 1;
    if (prevIdx < 0) prevIdx = this.queue.length - 1;
    this.playTrack(this.queue[prevIdx]);
  }

  public cyclePlayMode(): void {
    const order: PlayMode[] = ['sequence', 'single', 'shuffle'];
    const idx = order.indexOf(this.playMode);
    this.playMode = order[(idx + 1) % order.length];
    this.emit();
  }

  public adjustLyricOffset(deltaSec: number): void {
    this.lyricOffsetSec = Math.round((this.lyricOffsetSec + deltaSec) * 10) / 10;
    this.activeLyricIndex = locateLyricIndex(this.lyrics, this.currentTimeSec, this.lyricOffsetSec);
    this.emit();
  }

  public setSleepTimer(minutes: number): void {
    if (this.sleepTimerId >= 0) {
      clearTimeout(this.sleepTimerId);
      this.sleepTimerId = -1;
    }
    this.sleepMinutesLeft = Math.max(0, minutes);
    if (this.sleepMinutesLeft > 0) {
      this.sleepTimerId = setTimeout(() => {
        if (this.isPlaying && this.avPlayer !== null) {
          this.avPlayer.pause();
        }
        this.sleepMinutesLeft = 0;
        this.sleepTimerId = -1;
        this.emit();
      }, this.sleepMinutesLeft * 60 * 1000);
    }
    this.emit();
  }

  public async pushSync(): Promise<boolean> {
    return bridgeService.pushSyncSnapshot(this.favorites);
  }

  public async pullSync(): Promise<number> {
    const pulled = await bridgeService.pullSyncLikedSongs();
    const keys = new Set<string>(this.favorites.map((f: TrackItem) => f.id));
    const added = pulled.filter((t: TrackItem) => !keys.has(t.id));
    if (added.length > 0) {
      this.favorites = [...added, ...this.favorites];
      this.emit();
    }
    return added.length;
  }

  public isFavorite(trackId: string): boolean {
    return this.favorites.some((t: TrackItem) => t.id === trackId);
  }

  public toggleFavorite(track?: TrackItem): void {
    const target = track ?? this.currentTrack;
    if (!target) return;
    if (this.isFavorite(target.id)) {
      this.favorites = this.favorites.filter((t: TrackItem) => t.id !== target.id);
    } else {
      this.favorites = [target, ...this.favorites];
    }
    this.emit();
  }
}

export const audioPlayerService = new AudioPlayerService();
