// Windows 原生双轨 WPF MediaPlayer 播放与队列状态机（支持高精亚帧时钟插值、循环/随机与平滑音量过渡）。

using System.Diagnostics;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class NativeAudioEngine
{
    private readonly MediaPlayer _player = new();
    private readonly DispatcherTimer _timer;
    private List<SongItem> _queue = new();
    private int _cursor = -1;
    private double _targetVolume = 0.85;
    private bool _mediaOpened;
    private long _lastRawPosMs = -1;
    private long _clockAnchorPosMs;
    private long _clockAnchorTicks;
    private long _lastRawAdvanceTicks;

    public event Action<long, long>? ProgressUpdated;
    public event Action? TrackEnded;
    public event Action<bool>? PlayStateChanged;
    public event Action<string>? PlaybackFailed;

    public bool IsPlaying { get; private set; }
    public PlaybackLoopMode LoopMode { get; set; } = PlaybackLoopMode.RepeatAll;
    public SongItem? CurrentSong => _cursor >= 0 && _cursor < _queue.Count ? _queue[_cursor] : null;
    public IReadOnlyList<SongItem> Queue => _queue;

    public double Volume
    {
        get => _targetVolume;
        set
        {
            _targetVolume = Math.Clamp(value, 0.0, 1.0);
            ApplyVolumeToPlayer(forceResync: false);
        }
    }

    public NativeAudioEngine()
    {
        ApplyVolumeToPlayer(forceResync: false);
        _player.MediaOpened += (_, _) =>
        {
            _mediaOpened = true;
            // WPF MediaPlayer 在 Close/Open 新流后底层会话会重置为默认音量，必须在 MediaOpened 强制重同步目标音量
            ApplyVolumeToPlayer(forceResync: true);
            var posMs = (long)_player.Position.TotalMilliseconds;
            var durMs = _player.NaturalDuration.HasTimeSpan
                ? (long)_player.NaturalDuration.TimeSpan.TotalMilliseconds
                : CurrentSong?.DurationMs ?? 0;
            ResetClockAnchor(posMs);
            ProgressUpdated?.Invoke(posMs, durMs);
            if (IsPlaying) _player.Play();
        };
        _player.MediaFailed += (_, e) =>
        {
            _mediaOpened = false;
            IsPlaying = false;
            ResetClockAnchor(0);
            PlayStateChanged?.Invoke(false);
            var msg = e.ErrorException?.Message ?? "音频流解码失败";
            PlaybackFailed?.Invoke(msg);
        };
        _player.MediaEnded += (_, _) =>
        {
            if (!_mediaOpened) return;
            _mediaOpened = false;
            IsPlaying = false;
            ResetClockAnchor(0);
            PlayStateChanged?.Invoke(false);
            TrackEnded?.Invoke();
        };

        _timer = new DispatcherTimer(DispatcherPriority.Render) { Interval = TimeSpan.FromMilliseconds(16) };
        _timer.Tick += (_, _) =>
        {
            if (!IsPlaying || !_mediaOpened) return;
            var rawPosMs = (long)_player.Position.TotalMilliseconds;
            var durMs = _player.NaturalDuration.HasTimeSpan
                ? (long)_player.NaturalDuration.TimeSpan.TotalMilliseconds
                : CurrentSong?.DurationMs ?? 0;
            var smoothPosMs = SampleInterpolatedPositionMs(rawPosMs, durMs);
            ProgressUpdated?.Invoke(smoothPosMs, durMs);
        };
        _timer.Start();
    }

    private void ResetClockAnchor(long posMs)
    {
        var now = Stopwatch.GetTimestamp();
        _lastRawPosMs = posMs;
        _clockAnchorPosMs = Math.Max(0, posMs);
        _clockAnchorTicks = now;
        _lastRawAdvanceTicks = now;
    }

    /// 补偿 WPF MediaPlayer.Position 在网络流下 100~250ms 才跳变一次的粗糙粒度，提供 60fps 亚帧级平滑播放时钟。
    private long SampleInterpolatedPositionMs(long rawPosMs, long durMs)
    {
        var now = Stopwatch.GetTimestamp();
        if (_lastRawPosMs < 0 || rawPosMs != _lastRawPosMs)
        {
            _lastRawPosMs = rawPosMs;
            _clockAnchorPosMs = Math.Max(0, rawPosMs);
            _clockAnchorTicks = now;
            _lastRawAdvanceTicks = now;
            return _clockAnchorPosMs;
        }

        // 若底层解码器停滞超 320ms（如网络缓冲），立即停止前向插值防止歌词抢跑
        var sinceRawMoveMs = (now - _lastRawAdvanceTicks) * 1000.0 / Stopwatch.Frequency;
        if (sinceRawMoveMs > 320.0)
        {
            return _clockAnchorPosMs;
        }
        var elapsedMs = (now - _clockAnchorTicks) * 1000.0 / Stopwatch.Frequency;
        var estimated = _clockAnchorPosMs + (long)Math.Round(Math.Clamp(elapsedMs, 0.0, 320.0));
        return durMs > 0 ? Math.Min(estimated, durMs) : estimated;
    }

    public void SetQueue(IEnumerable<SongItem> songs, int startIndex)
    {
        _queue = songs.ToList();
        _cursor = _queue.Count == 0 ? -1 : Math.Clamp(startIndex, 0, _queue.Count - 1);
    }

    public int Enqueue(SongItem song)
    {
        var existing = _queue.FindIndex(s => s.SongKey == song.SongKey);
        if (existing >= 0) return -1;
        _queue.Add(song);
        return _queue.Count - 1;
    }

    public int InsertNext(SongItem song)
    {
        var existing = _queue.FindIndex(s => s.SongKey == song.SongKey);
        if (existing >= 0 && existing != _cursor)
        {
            _queue.RemoveAt(existing);
            if (existing < _cursor) _cursor--;
        }
        else if (existing == _cursor)
        {
            return _cursor;
        }
        var insertAt = _cursor >= 0 ? Math.Min(_cursor + 1, _queue.Count) : 0;
        _queue.Insert(insertAt, song);
        return insertAt;
    }

    public bool RemoveAt(int index, out bool removedCurrent)
    {
        removedCurrent = false;
        if (index < 0 || index >= _queue.Count) return false;
        removedCurrent = index == _cursor;
        _queue.RemoveAt(index);
        if (_queue.Count == 0)
        {
            _cursor = -1;
            StopAndReset();
            return true;
        }
        if (index < _cursor)
        {
            _cursor--;
        }
        else if (removedCurrent)
        {
            _cursor = Math.Min(_cursor, _queue.Count - 1);
        }
        return true;
    }

    public void ClearQueue()
    {
        _queue.Clear();
        _cursor = -1;
        StopAndReset();
    }

    /// 切歌过渡前立即停止并释放旧流，防止上一首音频与进度事件在异步解析期间串扰新曲目。
    public void StopForTrackSwitch() => StopAndReset();

    private void StopAndReset()
    {
        _mediaOpened = false;
        _lastRawPosMs = -1;
        ResetClockAnchor(0);
        try { _player.Stop(); _player.Close(); } catch { }
        IsPlaying = false;
        PlayStateChanged?.Invoke(false);
    }

    private void ApplyVolumeToPlayer(bool forceResync)
    {
        var vol = Math.Clamp(_targetVolume, 0.0, 1.0);
        if (forceResync)
        {
            // 绕过 WPF MediaPlayer 托管层相同值短路，强制将目标音量下发至新打开的原生音频会话
            var nudge = vol >= 0.02 ? vol - 0.005 : vol + 0.005;
            _player.Volume = nudge;
        }
        _player.IsMuted = vol <= 0.0005;
        _player.Volume = vol;
    }

    public void PlayUri(Uri sourceUri)
    {
        _mediaOpened = false;
        _lastRawPosMs = -1;
        ResetClockAnchor(0);
        try { _player.Stop(); _player.Close(); } catch { }
        _player.Open(sourceUri);
        ApplyVolumeToPlayer(forceResync: true);
        _player.Play();
        IsPlaying = true;
        PlayStateChanged?.Invoke(true);
    }

    public void TogglePlayPause()
    {
        if (CurrentSong is null) return;
        if (IsPlaying)
        {
            _player.Pause();
            IsPlaying = false;
            ResetClockAnchor((long)_player.Position.TotalMilliseconds);
        }
        else
        {
            ApplyVolumeToPlayer(forceResync: false);
            ResetClockAnchor((long)_player.Position.TotalMilliseconds);
            _player.Play();
            IsPlaying = true;
        }
        PlayStateChanged?.Invoke(IsPlaying);
    }

    public void SeekToMs(long ms)
    {
        if (CurrentSong is null) return;
        var clamped = Math.Max(0, ms);
        _player.Position = TimeSpan.FromMilliseconds(clamped);
        ResetClockAnchor(clamped);
    }

    public SongItem? MoveNext(bool manual = true)
    {
        if (_queue.Count == 0) return null;
        if (LoopMode == PlaybackLoopMode.RepeatOne && !manual) return CurrentSong;
        if (LoopMode == PlaybackLoopMode.Shuffle && _queue.Count > 1)
        {
            var next = Random.Shared.Next(_queue.Count);
            if (next == _cursor) next = (_cursor + 1) % _queue.Count;
            _cursor = next;
            return CurrentSong;
        }
        if (_cursor + 1 < _queue.Count)
        {
            _cursor++;
            return CurrentSong;
        }
        if (LoopMode is PlaybackLoopMode.RepeatAll or PlaybackLoopMode.RepeatOne)
        {
            _cursor = 0;
            return CurrentSong;
        }
        return null;
    }

    public SongItem? MovePrevious()
    {
        if (_queue.Count == 0) return null;
        _cursor = _cursor > 0 ? _cursor - 1 : _queue.Count - 1;
        return CurrentSong;
    }
}
