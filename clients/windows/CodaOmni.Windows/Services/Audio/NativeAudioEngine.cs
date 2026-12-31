// Windows 播放队列与设备控制，优先使用 Rust 解码及 WASAPI 输出，兼容回退到系统播放器。

using System.Diagnostics;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class NativeAudioEngine
{
    private MediaPlayer? _player;
    private EventHandler? _mediaOpenedHandler;
    private EventHandler<ExceptionEventArgs>? _mediaFailedHandler;
    private EventHandler? _mediaEndedHandler;
    private RustAudioSession? _native;
    private Uri? _source;
    private long _pendingPosition;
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
            if (!double.IsFinite(value)) return;
            _targetVolume = Math.Clamp(value, 0.0, 1.0);
            _native?.ChangeVolume(_targetVolume);
            ApplyVolumeToPlayer(forceResync: false);
        }
    }

    public NativeAudioEngine()
    {
        _timer = new DispatcherTimer(DispatcherPriority.Render) { Interval = TimeSpan.FromMilliseconds(16) };
        _timer.Tick += (_, _) => UpdateProgress();
    }

    private void OpenSystemPlayer(Uri source, long positionMs)
    {
        var player = new MediaPlayer();
        _player = player;
        _pendingPosition = positionMs;
        _mediaOpenedHandler = (_, _) =>
        {
            if (_player != player) return;
            _mediaOpened = true;
            ApplyVolumeToPlayer(forceResync: true);
            if (_pendingPosition > 0) player.Position = TimeSpan.FromMilliseconds(_pendingPosition);
            var posMs = (long)player.Position.TotalMilliseconds;
            var durMs = player.NaturalDuration.HasTimeSpan
                ? (long)player.NaturalDuration.TimeSpan.TotalMilliseconds
                : CurrentSong?.DurationMs ?? 0;
            ResetClockAnchor(posMs);
            ProgressUpdated?.Invoke(posMs, durMs);
            if (IsPlaying && _player == player) player.Play();
        };
        _mediaFailedHandler = (_, e) =>
        {
            if (_player != player) return;
            CompletePlayback(e.ErrorException?.Message ?? "音频流解码失败");
        };
        _mediaEndedHandler = (_, _) =>
        {
            if (_player == player && _mediaOpened) CompletePlayback();
        };
        player.MediaOpened += _mediaOpenedHandler;
        player.MediaFailed += _mediaFailedHandler;
        player.MediaEnded += _mediaEndedHandler;
        try
        {
            player.Open(source);
            ApplyVolumeToPlayer(forceResync: true);
        }
        catch (Exception ex)
        {
            CompletePlayback(ex.Message);
        }
    }

    private void UpdateProgress()
    {
        if (!IsPlaying) return;
        if (_native is not null)
        {
            var status = _native.Status;
            switch (status.State)
            {
                case RustAudioSession.PlaybackState.Opening:
                    return;
                case RustAudioSession.PlaybackState.Ready:
                    var duration = status.DurationMs > 0 ? status.DurationMs : CurrentSong?.DurationMs ?? 0;
                    ProgressUpdated?.Invoke(status.PositionMs, duration);
                    return;
                case RustAudioSession.PlaybackState.Ended:
                    CompletePlayback();
                    return;
                default:
                    var failure = _native.TryGetFailure();
                    var source = _source;
                    _native.Dispose();
                    _native = null;
                    HandleNativeTerminalFailure(source, failure, status.PositionMs);
                    return;
            }
        }
        if (!_mediaOpened || _player is null) return;
        var position = (long)_player.Position.TotalMilliseconds;
        var total = _player.NaturalDuration.HasTimeSpan
            ? (long)_player.NaturalDuration.TimeSpan.TotalMilliseconds
            : CurrentSong?.DurationMs ?? 0;
        ProgressUpdated?.Invoke(SampleInterpolatedPositionMs(position, total), total);
    }

    internal bool HasSystemPlayerForTest => _player is not null;
    internal Uri? CurrentSourceForTest => _source;

    internal void HandleNativeTerminalFailure(Uri? source, RustAudioSession.FailureSnapshot? failure, long positionMs)
    {
        if (RustAudioSession.IsSegmentedStreamUri(source))
        {
            // 原生句柄释放已撤销分段票据，严禁把已失效或撤销的分段票据回退给 WPF MediaPlayer。
            _source = null;
            CompletePlayback(RustAudioSession.FormatSegmentedFailure(failure, openRejected: false));
            return;
        }
        if (source is not null) OpenSystemPlayer(source, positionMs);
        else CompletePlayback("无效的音频源");
    }

    private void CompletePlayback(string? error = null)
    {
        ReleaseSource();
        IsPlaying = false;
        PlayStateChanged?.Invoke(false);
        if (error is null) TrackEnded?.Invoke();
        else PlaybackFailed?.Invoke(error);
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

    internal int IndexOf(SongItem song) => _queue.FindIndex(s => s.Id == song.Id && s.SourceId == song.SourceId);

    internal SongItem? MoveTo(SongItem song)
    {
        var index = IndexOf(song);
        if (index < 0) return null;
        _cursor = index;
        return CurrentSong;
    }

    public int Enqueue(SongItem song)
    {
        var existing = IndexOf(song);
        if (existing >= 0) return -1;
        _queue.Add(song);
        return _queue.Count - 1;
    }

    public int InsertNext(SongItem song)
    {
        var existing = IndexOf(song);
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
        ReleaseSource();
        _source = null;
        IsPlaying = false;
        PlayStateChanged?.Invoke(false);
    }

    private void ReleaseSource()
    {
        _timer.Stop();
        _mediaOpened = false;
        _pendingPosition = 0;
        ResetClockAnchor(0);
        _native?.Dispose();
        _native = null;
        var player = _player;
        _player = null;
        if (player is not null)
        {
            if (_mediaOpenedHandler is not null) player.MediaOpened -= _mediaOpenedHandler;
            if (_mediaFailedHandler is not null) player.MediaFailed -= _mediaFailedHandler;
            if (_mediaEndedHandler is not null) player.MediaEnded -= _mediaEndedHandler;
            _mediaOpenedHandler = null;
            _mediaFailedHandler = null;
            _mediaEndedHandler = null;
            player.Stop();
            player.Close();
        }
    }

    private void ApplyVolumeToPlayer(bool forceResync)
    {
        if (_player is null) return;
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
        ReleaseSource();
        _source = sourceUri;
        var isSegmented = RustAudioSession.IsSegmentedStreamUri(sourceUri);
        _native = RustAudioSession.TryOpen(sourceUri, _targetVolume);
        if (_native is null)
        {
            if (isSegmented)
            {
                // 分段票据只能由原生分段解码器消费，打开失败或票据不可用时严禁悄悄回退 WPF MediaPlayer。
                _source = null;
                CompletePlayback(RustAudioSession.FormatSegmentedFailure(null, openRejected: true));
                return;
            }
            IsPlaying = true;
            _timer.Start();
            PlayStateChanged?.Invoke(true);
            OpenSystemPlayer(sourceUri, 0);
            return;
        }
        IsPlaying = true;
        _timer.Start();
        PlayStateChanged?.Invoke(true);
    }

    public void TogglePlayPause()
    {
        if (CurrentSong is null || _source is null) return;
        if (_native is null && _player is null)
        {
            PlayUri(_source);
            return;
        }
        IsPlaying = !IsPlaying;
        _native?.Pause(!IsPlaying);
        if (_player is not null && _mediaOpened)
        {
            ApplyVolumeToPlayer(forceResync: false);
            ResetClockAnchor((long)_player.Position.TotalMilliseconds);
            if (IsPlaying) _player.Play();
            else _player.Pause();
        }
        if (IsPlaying) _timer.Start();
        else _timer.Stop();
        PlayStateChanged?.Invoke(IsPlaying);
    }

    public void SeekToMs(long ms)
    {
        if (CurrentSong is null) return;
        var clamped = Math.Max(0, ms);
        _native?.Seek(clamped);
        _pendingPosition = clamped;
        if (_player is not null && _mediaOpened) _player.Position = TimeSpan.FromMilliseconds(clamped);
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
