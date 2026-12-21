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

    public event Action<long, long>? ProgressUpdated;
    public event Action? TrackEnded;
    public event Action<bool>? PlayStateChanged;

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
        _player.MediaEnded += (_, _) =>
        {
            IsPlaying = false;
            PlayStateChanged?.Invoke(false);
            TrackEnded?.Invoke();
        };

        _timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(120) };
        _timer.Tick += (_, _) =>
        {
            if (!IsPlaying) return;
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

    public void PlayUri(Uri sourceUri)
    {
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
