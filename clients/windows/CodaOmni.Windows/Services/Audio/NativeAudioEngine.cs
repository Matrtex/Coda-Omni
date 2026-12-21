// Windows 原生双轨 WPF MediaPlayer 播放与队列状态机（支持循环/随机与平滑音量过渡）。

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
    private bool _mediaOpened;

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
        get => _player.Volume;
        set => _player.Volume = Math.Clamp(value, 0.0, 1.0);
    }

    public NativeAudioEngine()
    {
        _player.Volume = 0.85;
        _player.MediaOpened += (_, _) =>
        {
            _mediaOpened = true;
            var durMs = _player.NaturalDuration.HasTimeSpan
                ? (long)_player.NaturalDuration.TimeSpan.TotalMilliseconds
                : CurrentSong?.DurationMs ?? 0;
            ProgressUpdated?.Invoke((long)_player.Position.TotalMilliseconds, durMs);
            if (IsPlaying) _player.Play();
        };
        _player.MediaFailed += (_, e) =>
        {
            _mediaOpened = false;
            IsPlaying = false;
            PlayStateChanged?.Invoke(false);
            var msg = e.ErrorException?.Message ?? "音频流解码失败";
            PlaybackFailed?.Invoke(msg);
        };
        _player.MediaEnded += (_, _) =>
        {
            if (!_mediaOpened) return;
            _mediaOpened = false;
            IsPlaying = false;
            PlayStateChanged?.Invoke(false);
            TrackEnded?.Invoke();
        };

        _timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(33) };
        _timer.Tick += (_, _) =>
        {
            if (!IsPlaying || !_mediaOpened) return;
            var posMs = (long)_player.Position.TotalMilliseconds;
            var durMs = _player.NaturalDuration.HasTimeSpan
                ? (long)_player.NaturalDuration.TimeSpan.TotalMilliseconds
                : CurrentSong?.DurationMs ?? 0;
            ProgressUpdated?.Invoke(posMs, durMs);
        };
        _timer.Start();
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
        try { _player.Stop(); _player.Close(); } catch { }
        IsPlaying = false;
        PlayStateChanged?.Invoke(false);
    }

    public void PlayUri(Uri sourceUri)
    {
        _mediaOpened = false;
        try { _player.Stop(); _player.Close(); } catch { }
        _player.Open(sourceUri);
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
        }
        else
        {
            _player.Play();
            IsPlaying = true;
        }
        PlayStateChanged?.Invoke(IsPlaying);
    }

    public void SeekToMs(long ms)
    {
        if (CurrentSong is null) return;
        _player.Position = TimeSpan.FromMilliseconds(Math.Max(0, ms));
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
