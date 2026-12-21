// Windows 主视图模型播放域：队列播控、音源与逐字歌词加载、音量/循环/睡眠定时及听歌历史落盘。

using System.IO;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private SongItem? _currentSong;
    private bool _isPlaying;
    private long _positionMs;
    private long _durationMs;
    private string _qualityLabel = "标准";
    private string _currentLyricLine = "暂无同步歌词";
    private string _currentLyricTranslation = string.Empty;
    private long _lyricOffsetMs;
    private int _sleepMinutesLeft;
    private double _volume = 0.85;
    private long _sessionStartedAt;
    private List<LyricLineItem> _lyrics = new();

    public SongItem? CurrentSong
    {
        get => _currentSong;
        private set => SetField(ref _currentSong, value);
    }

    public bool IsPlaying
    {
        get => _isPlaying;
        private set
        {
            if (SetField(ref _isPlaying, value)) OnPropertyChanged(nameof(PlayButtonText));
        }
    }

    public string PlayButtonText => IsPlaying ? "暂停" : "播放";

    public long PositionMs
    {
        get => _positionMs;
        private set
        {
            if (SetField(ref _positionMs, value))
            {
                OnPropertyChanged(nameof(PositionLabel));
                OnPropertyChanged(nameof(ProgressSeconds));
            }
        }
    }

    public long DurationMs
    {
        get => _durationMs;
        private set
        {
            if (SetField(ref _durationMs, value))
            {
                OnPropertyChanged(nameof(DurationLabel));
                OnPropertyChanged(nameof(DurationSeconds));
            }
        }
    }

    public double ProgressSeconds => PositionMs / 1000.0;
    public double DurationSeconds => Math.Max(1.0, DurationMs / 1000.0);
    public string PositionLabel => FormatHelpers.FormatDuration(PositionMs);
    public string DurationLabel => FormatHelpers.FormatDuration(DurationMs);

    public string QualityLabel
    {
        get => _qualityLabel;
        private set => SetField(ref _qualityLabel, value);
    }

    public string CurrentLyricLine
    {
        get => _currentLyricLine;
        private set => SetField(ref _currentLyricLine, value);
    }

    public string CurrentLyricTranslation
    {
        get => _currentLyricTranslation;
        private set => SetField(ref _currentLyricTranslation, value);
    }

    public long LyricOffsetMs
    {
        get => _lyricOffsetMs;
        private set
        {
            if (SetField(ref _lyricOffsetMs, value))
            {
                OnPropertyChanged(nameof(LyricOffsetLabel));
                UpdateActiveLyric(PositionMs);
            }
        }
    }

    public string LyricOffsetLabel => $"歌词偏移：{LyricOffsetMs / 1000.0:+0.0;-0.0;0.0}s";

    public string LoopModeLabel => _audio.LoopMode switch
    {
        PlaybackLoopMode.RepeatAll => "列表循环",
        PlaybackLoopMode.Shuffle => "随机播放",
        PlaybackLoopMode.RepeatOne => "单曲循环",
        _ => "顺序播放"
    };

    public int SleepMinutesLeft
    {
        get => _sleepMinutesLeft;
        private set
        {
            if (SetField(ref _sleepMinutesLeft, value)) OnPropertyChanged(nameof(SleepButtonLabel));
        }
    }

    public string SleepButtonLabel => SleepMinutesLeft > 0 ? $"定时 {SleepMinutesLeft}m" : "睡眠定时";

    public double Volume
    {
        get => _volume;
        set
        {
            if (SetField(ref _volume, Math.Clamp(value, 0, 1))) _audio.Volume = _volume;
        }
    }

    private void InitializePlaybackBindings()
    {
        _audio.PlayStateChanged += playing => IsPlaying = playing;
        _audio.ProgressUpdated += (pos, dur) =>
        {
            PositionMs = pos;
            if (dur > 0) DurationMs = dur;
            UpdateActiveLyric(pos);
        };
        _audio.TrackEnded += () => _ = PlayNextAsync(false);

        _sleepTimer.Interval = TimeSpan.FromMinutes(1);
        _sleepTimer.Tick += (_, _) =>
        {
            if (SleepMinutesLeft <= 1)
            {
                _sleepTimer.Stop();
                SleepMinutesLeft = 0;
                if (IsPlaying) _audio.TogglePlayPause();
                StatusMessage = "睡眠定时结束，已自动暂停播放";
            }
            else
            {
                SleepMinutesLeft -= 1;
            }
        };
    }

    public async Task PlaySongsAsync(IList<SongItem> songs, int startIndex)
    {
        if (songs.Count == 0) return;
        _audio.SetQueue(songs, startIndex);
        if (_audio.CurrentSong is not null) await LoadAndPlayAsync(_audio.CurrentSong);
    }

    public void TogglePlayPause() => _audio.TogglePlayPause();

    public void SeekToMs(long ms)
    {
        _audio.SeekToMs(ms);
        PositionMs = Math.Max(0, ms);
        UpdateActiveLyric(PositionMs);
    }

    public void AdjustLyricOffset(long deltaMs) => LyricOffsetMs += deltaMs;

    public void CycleLoopMode()
    {
        _audio.LoopMode = _audio.LoopMode switch
        {
            PlaybackLoopMode.RepeatAll => PlaybackLoopMode.Shuffle,
            PlaybackLoopMode.Shuffle => PlaybackLoopMode.RepeatOne,
            PlaybackLoopMode.RepeatOne => PlaybackLoopMode.Sequence,
            _ => PlaybackLoopMode.RepeatAll
        };
        OnPropertyChanged(nameof(LoopModeLabel));
        StatusMessage = $"播放模式：{LoopModeLabel}";
    }

    public void CycleSleepTimer()
    {
        var presets = new[] { 0, 15, 30, 60 };
        var idx = Array.IndexOf(presets, SleepMinutesLeft);
        var next = presets[(idx + 1) % presets.Length];
        SleepMinutesLeft = next;
        _sleepTimer.Stop();
        if (next > 0)
        {
            _sleepTimer.Start();
            StatusMessage = $"已开启睡眠定时：{next} 分钟后暂停";
        }
        else
        {
            StatusMessage = "已关闭睡眠定时";
        }
    }

    public async Task PlayNextAsync(bool manual = true)
    {
        FlushListeningRecord(true);
        var next = _audio.MoveNext(manual);
        if (next is not null) await LoadAndPlayAsync(next);
    }

    public async Task PlayPreviousAsync()
    {
        FlushListeningRecord(false);
        var prev = _audio.MovePrevious();
        if (prev is not null) await LoadAndPlayAsync(prev);
    }

    private async Task LoadAndPlayAsync(SongItem song)
    {
        FlushListeningRecord(false);
        CurrentSong = song;
        PositionMs = 0;
        DurationMs = song.DurationMs;
        _lyrics.Clear();
        LyricLines.Clear();
        Comments.Clear();
        CurrentLyricLine = "正在加载歌词...";
        CurrentLyricTranslation = string.Empty;

        if (!string.IsNullOrWhiteSpace(song.LocalPath) && File.Exists(song.LocalPath))
        {
            QualityLabel = "无损 · 本地文件";
            _audio.PlayUri(new Uri(song.LocalPath));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = $"正在播放：{song.Title} - {song.ArtistText}";

            if (!string.IsNullOrWhiteSpace(song.LocalLrcPath) && File.Exists(song.LocalLrcPath))
            {
                ApplyParsedLyrics(LyricParser.ParseLrc(await File.ReadAllTextAsync(song.LocalLrcPath)));
                return;
            }
        }
        else if (BridgeOnline)
        {
            var resolved = await _bridge.ResolveAudioAsync(song, "lossless");
            if (resolved is null)
            {
                StatusMessage = $"未能解析音频流：{song.Title}";
                return;
            }
            QualityLabel = resolved.Value.QualityLabel;
            _audio.PlayUri(new Uri(resolved.Value.Url));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = $"正在播放：{song.Title} · {QualityLabel}";
        }

        if (BridgeOnline)
        {
            var (lrc, trans, roman) = await _bridge.ResolveLyricsAsync(song);
            if (!string.IsNullOrWhiteSpace(lrc))
            {
                ApplyParsedLyrics(LyricParser.ParseLrc(lrc, trans, filterMetadata: true, roman));
            }
            else
            {
                CurrentLyricLine = "暂无同步歌词";
            }
            foreach (var c in await _bridge.FetchCommentsAsync(song)) Comments.Add(c);
            return;
        }
        CurrentLyricLine = "暂无同步歌词";
    }

    private void ApplyParsedLyrics(List<LyricLineItem> parsed)
    {
        _lyrics = parsed;
        LyricLines.Clear();
        foreach (var line in parsed) LyricLines.Add(line);
        CurrentLyricLine = parsed.Count > 0 ? parsed[0].Text : "暂无同步歌词";
        CurrentLyricTranslation = parsed.Count > 0 ? parsed[0].Translation ?? string.Empty : string.Empty;
    }

    private void UpdateActiveLyric(long posMs)
    {
        var idx = LyricParser.FindActiveLineIndex(_lyrics, posMs, LyricOffsetMs);
        if (idx >= 0 && idx < _lyrics.Count)
        {
            CurrentLyricLine = _lyrics[idx].Text;
            CurrentLyricTranslation = _lyrics[idx].Translation ?? string.Empty;
        }
    }

    private void FlushListeningRecord(bool completed)
    {
        if (CurrentSong is null || _sessionStartedAt <= 0) return;
        var elapsed = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds() - _sessionStartedAt;
        _sessionStartedAt = 0;
        if (elapsed < 4000) return;

        History.Insert(0, new ListeningRecordItem
        {
            SongKey = CurrentSong.SongKey,
            Song = CurrentSong,
            PlayedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
            ListenedMs = elapsed,
            Completed = completed
        });
        _library.SaveHistory(History);
        RefreshRecentRecords();
        OnPropertyChanged(nameof(FeaturedTracks));
        OnPropertyChanged(nameof(RecentAlbumTracks));
        OnPropertyChanged(nameof(Report));
        NotifyHomeContentChanged();
    }
}
