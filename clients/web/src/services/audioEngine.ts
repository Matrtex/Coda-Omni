// 双轨 HTMLAudioElement 播放引擎：支持无间隙/交叉淡化（Crossfade）与 60fps 进度采样。

export interface AudioEngineCallbacks {
  onProgress: (positionMs: number, durationMs?: number) => void;
  onAutoCrossfadeTrigger: () => void;
  onTrackEnded: () => void;
}

export interface CrossfadeOptions {
  enabled: boolean;
  seconds: number;
  targetVolume: number;
}

export class DualDeckAudioEngine {
  private readonly decks: [HTMLAudioElement, HTMLAudioElement];
  private activeIdx: 0 | 1 = 0;
  private crossfadeActive = false;
  private crossfadePending = false;
  private rafId = 0;
  private fadeRafId = 0;
  private getAutoMixConfig: () => { enabled: boolean; seconds: number } = () => ({ enabled: false, seconds: 0 });
  private readonly onEndedHandlers: [() => void, () => void];

  constructor(private readonly callbacks: AudioEngineCallbacks) {
    const a0 = new Audio();
    const a1 = new Audio();
    a0.crossOrigin = 'anonymous';
    a1.crossOrigin = 'anonymous';
    a0.preload = 'auto';
    a1.preload = 'auto';
    this.decks = [a0, a1];

    const makeEnded = (idx: 0 | 1) => () => {
      if (this.activeIdx !== idx) return;
      this.crossfadePending = false;
      this.callbacks.onTrackEnded();
    };
    this.onEndedHandlers = [makeEnded(0), makeEnded(1)];
    a0.addEventListener('ended', this.onEndedHandlers[0]);
    a1.addEventListener('ended', this.onEndedHandlers[1]);
    this.startTicker();
  }

  setAutoMixProvider(provider: () => { enabled: boolean; seconds: number }): void {
    this.getAutoMixConfig = provider;
  }

  resetAutoCrossfadeLatch(): void {
    this.crossfadePending = false;
  }

  private get activeDeck(): HTMLAudioElement {
    return this.decks[this.activeIdx];
  }

  get currentTimeSec(): number {
    return this.activeDeck.currentTime;
  }

  get hasSource(): boolean {
    return Boolean(this.activeDeck.src);
  }

  get isPaused(): boolean {
    return this.activeDeck.paused;
  }

  setVolume(volume: number): void {
    if (this.crossfadeActive) return;
    this.activeDeck.volume = volume;
  }

  private cancelActiveFade(): void {
    if (this.fadeRafId) {
      cancelAnimationFrame(this.fadeRafId);
      this.fadeRafId = 0;
    }
    this.crossfadeActive = false;
  }

  async playSource(src: string, crossfade: CrossfadeOptions): Promise<void> {
    this.cancelActiveFade();
    this.crossfadePending = false;

    const prevIdx = this.activeIdx;
    const prevDeck = this.decks[prevIdx];
    const shouldFade = crossfade.enabled && crossfade.seconds > 0 && !prevDeck.paused;
    const nextIdx: 0 | 1 = shouldFade ? (prevIdx === 0 ? 1 : 0) : prevIdx;
    const nextDeck = this.decks[nextIdx];
    this.activeIdx = nextIdx;
    nextDeck.src = src;
    nextDeck.currentTime = 0;

    if (shouldFade) {
      this.crossfadeActive = true;
      nextDeck.volume = 0;
      try {
        await nextDeck.play();
      } catch (err) {
        this.crossfadeActive = false;
        throw err;
      }
      const fadeMs = crossfade.seconds * 1000;
      const start = performance.now();
      const targetVol = crossfade.targetVolume;
      const prevStartVol = prevDeck.volume;
      const stepFade = (now: number) => {
        if (!this.crossfadeActive) return;
        const p = Math.min(1, (now - start) / fadeMs);
        nextDeck.volume = targetVol * p;
        prevDeck.volume = prevStartVol * (1 - p);
        if (p < 1) {
          this.fadeRafId = requestAnimationFrame(stepFade);
        } else {
          prevDeck.pause();
          prevDeck.currentTime = 0;
          this.fadeRafId = 0;
          this.crossfadeActive = false;
        }
      };
      this.fadeRafId = requestAnimationFrame(stepFade);
    } else {
      this.decks[nextIdx === 0 ? 1 : 0].pause();
      nextDeck.volume = crossfade.targetVolume;
      await nextDeck.play();
    }
  }

  async switchSourceSeamless(src: string, resumeMs: number, shouldPlay: boolean, targetVolume: number): Promise<void> {
    this.cancelActiveFade();
    this.crossfadePending = false;
    const deck = this.activeDeck;
    const other = this.decks[this.activeIdx === 0 ? 1 : 0];
    other.pause();
    deck.src = src;
    deck.volume = targetVolume;

    await new Promise<void>((resolve) => {
      if (deck.readyState >= 1) {
        resolve();
        return;
      }
      const onDone = () => {
        deck.removeEventListener('loadedmetadata', onDone);
        deck.removeEventListener('error', onDone);
        resolve();
      };
      deck.addEventListener('loadedmetadata', onDone, { once: true });
      deck.addEventListener('error', onDone, { once: true });
    });

    if (resumeMs > 500) {
      try {
        deck.currentTime = resumeMs / 1000;
      } catch {
        // 忽略尚未就绪时的跳转异常
      }
    }

    if (shouldPlay) {
      await deck.play();
    } else {
      deck.pause();
    }
  }

  async resume(): Promise<void> {
    if (!this.activeDeck.src) return;
    await this.activeDeck.play();
  }

  pause(): void {
    this.activeDeck.pause();
  }

  seekToMs(ms: number): void {
    if (!this.activeDeck.src) return;
    this.crossfadePending = false;
    this.activeDeck.currentTime = Math.max(0, ms / 1000);
  }

  dispose(): void {
    this.cancelActiveFade();
    cancelAnimationFrame(this.rafId);
    this.decks[0].removeEventListener('ended', this.onEndedHandlers[0]);
    this.decks[1].removeEventListener('ended', this.onEndedHandlers[1]);
    this.decks[0].pause();
    this.decks[1].pause();
  }

  private startTicker(): void {
    const tick = () => {
      const active = this.activeDeck;
      if (!active.paused) {
        const durationMs =
          Number.isFinite(active.duration) && active.duration > 0
            ? Math.round(active.duration * 1000)
            : undefined;
        this.callbacks.onProgress(Math.round(active.currentTime * 1000), durationMs);

        const mix = this.getAutoMixConfig();
        if (
          mix.enabled &&
          mix.seconds > 0 &&
          !this.crossfadeActive &&
          !this.crossfadePending &&
          Number.isFinite(active.duration) &&
          active.duration > mix.seconds + 4 &&
          active.duration - active.currentTime <= mix.seconds
        ) {
          this.crossfadePending = true;
          this.callbacks.onAutoCrossfadeTrigger();
        }
      }
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }
}
