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
    private double _volumeBeforeMute = 0.85;
    private long _sessionStartedAt;
    private bool _isScrubbing;
    private bool _isStageBrightBackdrop;
    private double _stageBackdropLuminance = 0.16;
    private int _activeLyricIndex = -1;
    private int? _manualLyricFocusIndex;
    private List<LyricLineItem> _lyrics = new();
    private string _commentSort = "hot";
    private bool _isLoadingComments;

    public event Action<int>? ActiveLyricIndexChanged;

    public SongItem? CurrentSong
    {
        get => _currentSong;
        private set
        {
            if (SetField(ref _currentSong, value))
            {
                OnPropertyChanged(nameof(IsCurrentSongLiked));
                RefreshCardPlayingStates();
            }
        }
    }

    public bool IsPlaying
    {
        get => _isPlaying;
        private set
        {
            if (SetField(ref _isPlaying, value))
            {
                OnPropertyChanged(nameof(PlayButtonText));
                RefreshCardPlayingStates();
            }
        }
    }

    public string PlayButtonText => IsPlaying ? "暂停" : "播放";

    public long PositionMs
    {
        get => _positionMs;
        private set
        {
            var prevSec = _positionMs / 1000;
            if (SetField(ref _positionMs, value))
            {
                if (value / 1000 != prevSec) OnPropertyChanged(nameof(PositionLabel));
                OnPropertyChanged(nameof(ProgressSeconds));
            }
        }
    }

    public long DurationMs
    {
        get => _durationMs;
        private set
        {
            var prevSec = _durationMs / 1000;
            if (SetField(ref _durationMs, value))
            {
                if (value / 1000 != prevSec) OnPropertyChanged(nameof(DurationLabel));
                OnPropertyChanged(nameof(DurationSeconds));
            }
        }
    }

    public double ProgressSeconds => PositionMs / 1000.0;
    public double DurationSeconds => DurationMs > 0 ? DurationMs / 1000.0 : 0.0;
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

    public int ActiveLyricIndex
    {
        get => _activeLyricIndex;
        private set
        {
            if (SetField(ref _activeLyricIndex, value))
            {
                ActiveLyricIndexChanged?.Invoke(value);
            }
        }
    }

    public bool IsStageBrightBackdrop
    {
        get => _isStageBrightBackdrop;
        private set
        {
            if (SetField(ref _isStageBrightBackdrop, value))
            {
                RefreshLyricDepthFocus();
            }
        }
    }

    public double StageBackdropLuminance
    {
        get => _stageBackdropLuminance;
        private set => SetField(ref _stageBackdropLuminance, Math.Clamp(value, 0.0, 1.0));
    }

    public System.Windows.Visibility HasSyncedLyricsVisibility =>
        LyricLines.Count > 0 ? System.Windows.Visibility.Visible : System.Windows.Visibility.Collapsed;

    public System.Windows.Visibility EmptyLyricsVisibility =>
        LyricLines.Count == 0 ? System.Windows.Visibility.Visible : System.Windows.Visibility.Collapsed;

    public string CommentSort
    {
        get => _commentSort;
        private set => SetField(ref _commentSort, value);
    }

    public bool IsLoadingComments
    {
        get => _isLoadingComments;
        private set
        {
            if (SetField(ref _isLoadingComments, value))
            {
                OnPropertyChanged(nameof(CommentsLoadingVisibility));
                OnPropertyChanged(nameof(CommentsEmptyVisibility));
            }
        }
    }

    public System.Windows.Visibility CommentsLoadingVisibility =>
        IsLoadingComments ? System.Windows.Visibility.Visible : System.Windows.Visibility.Collapsed;

    public System.Windows.Visibility CommentsEmptyVisibility =>
        (!IsLoadingComments && Comments.Count == 0) ? System.Windows.Visibility.Visible : System.Windows.Visibility.Collapsed;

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

    public string LoopModeKey => _audio.LoopMode switch
    {
        PlaybackLoopMode.RepeatAll => "repeat-all",
        PlaybackLoopMode.Shuffle => "shuffle",
        PlaybackLoopMode.RepeatOne => "repeat-one",
        _ => "sequence"
    };

    public bool IsShuffleActive => _audio.LoopMode == PlaybackLoopMode.Shuffle;
    public bool IsRepeatActive => _audio.LoopMode is PlaybackLoopMode.RepeatAll or PlaybackLoopMode.RepeatOne;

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
            var clamped = Math.Clamp(value, 0, 1);
            if (SetField(ref _volume, clamped))
            {
                if (clamped > 0.01) _volumeBeforeMute = clamped;
                _audio.Volume = _volume;
                NotifyVolumeVisualsChanged();
                SavePersistedSettings();
            }
        }
    }

    private void InitializePlaybackBindings()
    {
        _audio.PlayStateChanged += playing => IsPlaying = playing;
        _audio.PlaybackFailed += msg =>
        {
            IsPlaying = false;
            StatusMessage = $"播放失败：{msg}";
        };
        _audio.ProgressUpdated += (pos, dur) =>
        {
            if (dur > 0) DurationMs = dur;
            if (_isScrubbing) return;
            PositionMs = pos;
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
        if (songs.Count == 0)
        {
            NotifyEmptyTrackInteraction();
            return;
        }
        PlayQueue.Clear();
        foreach (var item in songs) PlayQueue.Add(item);
        _audio.SetQueue(songs, startIndex);
        NotifyQueueStateChanged();
        if (_audio.CurrentSong is not null) await LoadAndPlayAsync(_audio.CurrentSong);
    }

    public void TogglePlayPause()
    {
        if (CurrentSong is null)
        {
            if (PlayQueue.Count > 0)
            {
                _ = PlaySongsAsync(PlayQueue.ToList(), 0);
                return;
            }
            NotifyEmptyTrackInteraction();
            return;
        }
        _audio.TogglePlayPause();
    }

    public void BeginScrub() => _isScrubbing = true;

    public void PreviewScrubMs(long ms)
    {
        _isScrubbing = true;
        PositionMs = Math.Clamp(ms, 0, Math.Max(0, DurationMs));
        UpdateActiveLyric(PositionMs);
    }

    public void EndScrubMs(long ms)
    {
        _isScrubbing = false;
        SeekToMs(ms);
    }

    public void SeekToMs(long ms)
    {
        var clamped = Math.Clamp(ms, 0, Math.Max(0, DurationMs));
        _audio.SeekToMs(clamped);
        PositionMs = clamped;
        UpdateActiveLyric(PositionMs);
    }

    public void AdjustLyricOffset(long deltaMs) => LyricOffsetMs += deltaMs;

    public void CycleLoopMode()
    {
        SetLoopMode(_audio.LoopMode switch
        {
            PlaybackLoopMode.RepeatAll => PlaybackLoopMode.Shuffle,
            PlaybackLoopMode.Shuffle => PlaybackLoopMode.RepeatOne,
            PlaybackLoopMode.RepeatOne => PlaybackLoopMode.Sequence,
            _ => PlaybackLoopMode.RepeatAll
        });
    }

    public void ToggleShuffleMode()
    {
        SetLoopMode(_audio.LoopMode == PlaybackLoopMode.Shuffle
            ? PlaybackLoopMode.RepeatAll
            : PlaybackLoopMode.Shuffle);
    }

    public void CycleRepeatMode()
    {
        SetLoopMode(_audio.LoopMode switch
        {
            PlaybackLoopMode.RepeatAll => PlaybackLoopMode.RepeatOne,
            PlaybackLoopMode.RepeatOne => PlaybackLoopMode.Sequence,
            _ => PlaybackLoopMode.RepeatAll
        });
    }

    private void SetLoopMode(PlaybackLoopMode mode)
    {
        _audio.LoopMode = mode;
        OnPropertyChanged(nameof(LoopModeKey));
        OnPropertyChanged(nameof(LoopModeLabel));
        OnPropertyChanged(nameof(IsShuffleActive));
        OnPropertyChanged(nameof(IsRepeatActive));
        SavePersistedSettings();
        ShowToast(CurrentSong is null ? $"已切换为{LoopModeLabel}，请先选择音乐播放" : $"播放模式：{LoopModeLabel}");
    }

    public async Task PlayNextAsync(bool manual = true)
    {
        if (PlayQueue.Count == 0 && CurrentSong is null)
        {
            if (manual) NotifyEmptyTrackInteraction();
            return;
        }
        FlushListeningRecord(true);
        var next = _audio.MoveNext(manual);
        if (next is not null)
        {
            await LoadAndPlayAsync(next);
        }
        else if (manual)
        {
            ShowToast("已经是播放列表最后一首歌曲");
        }
    }

    public async Task PlayPreviousAsync()
    {
        if (PlayQueue.Count == 0 && CurrentSong is null)
        {
            NotifyEmptyTrackInteraction();
            return;
        }
        FlushListeningRecord(false);
        var prev = _audio.MovePrevious();
        if (prev is not null) await LoadAndPlayAsync(prev);
    }

    private async Task LoadAndPlayAsync(SongItem song)
    {
        var gen = ++_loadGeneration;
        FlushListeningRecord(false);
        _audio.StopForTrackSwitch();
        CurrentSong = song;
        PositionMs = 0;
        DurationMs = song.DurationMs;
        _lyrics.Clear();
        LyricLines.Clear();
        ActiveLyricIndex = -1;
        OnPropertyChanged(nameof(HasSyncedLyricsVisibility));
        OnPropertyChanged(nameof(EmptyLyricsVisibility));
        Comments.Clear();
        CommentTotalCount = 0;
        CurrentLyricLineProgress = 0;
        CurrentLyricLine = "正在加载歌词...";
        CurrentLyricTranslation = string.Empty;
        _ = UpdateStageLuminanceAsync(song.CoverUrl, gen);

        if (!string.IsNullOrWhiteSpace(song.LocalPath) && File.Exists(song.LocalPath))
        {
            QualityLabel = "无损 · 本地文件";
            _audio.PlayUri(new Uri(song.LocalPath));
            _sessionStartedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
            StatusMessage = $"正在播放：{song.Title} - {song.ArtistText}";

            if (!string.IsNullOrWhiteSpace(song.LocalLrcPath) && File.Exists(song.LocalLrcPath))
            {
                var lrcText = await File.ReadAllTextAsync(song.LocalLrcPath);
                if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
                ApplyParsedLyrics(LyricParser.ParseLrc(lrcText));
                return;
            }
        }
        else if (BridgeOnline)
        {
            var resolved = await _bridge.ResolveAudioAsync(song, PreferredQuality);
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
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
            if (gen != _loadGeneration || !ReferenceEquals(CurrentSong, song)) return;
            if (!string.IsNullOrWhiteSpace(lrc))
            {
                ApplyParsedLyrics(LyricParser.ParseLrc(lrc, trans, filterMetadata: true, roman));
            }
            else
            {
                CurrentLyricLine = "暂无同步歌词";
            }
            await LoadCommentsForCurrentSongAsync(CommentSort);
            return;
        }
        CurrentLyricLine = "暂无同步歌词";
    }

    public async Task SwitchCommentSortAsync(string sort)
    {
        var normalized = string.Equals(sort, "latest", StringComparison.OrdinalIgnoreCase) ? "latest" : "hot";
        if (CommentSort == normalized && Comments.Count > 0) return;
        CommentSort = normalized;
        await LoadCommentsForCurrentSongAsync(normalized);
    }

    public async Task LoadCommentsForCurrentSongAsync(string? sort = null)
    {
        var song = CurrentSong;
        if (song is null || !BridgeOnline)
        {
            Comments.Clear();
            OnPropertyChanged(nameof(CommentsEmptyVisibility));
            return;
        }
        var targetSort = string.IsNullOrWhiteSpace(sort) ? CommentSort : sort;
        IsLoadingComments = true;
        try
        {
            var (fetched, total) = await _bridge.FetchCommentsWithTotalAsync(song, targetSort);
            if (!ReferenceEquals(CurrentSong, song)) return;
            Comments.Clear();
            foreach (var c in fetched) Comments.Add(c);
            CommentTotalCount = total;
        }
        finally
        {
            IsLoadingComments = false;
            OnPropertyChanged(nameof(CommentsEmptyVisibility));
        }
    }

    private async Task UpdateStageLuminanceAsync(string? coverUrl, long gen)
    {
        var lum = await ArtworkImageHelper.EstimateStageLuminanceAsync(coverUrl);
        if (gen != _loadGeneration) return;
        StageBackdropLuminance = lum;
        IsStageBrightBackdrop = AdaptiveContrast.IsBright(lum);
    }

    private void ApplyParsedLyrics(List<LyricLineItem> parsed)
    {
        _lyrics = parsed;
        _manualLyricFocusIndex = null;
        OnPropertyChanged(nameof(IsManualLyricBrowsing));
        LyricLines.Clear();
        foreach (var line in parsed) LyricLines.Add(line);
        OnPropertyChanged(nameof(HasSyncedLyricsVisibility));
        OnPropertyChanged(nameof(EmptyLyricsVisibility));
        ActiveLyricIndex = parsed.Count > 0 ? 0 : -1;
        RefreshLyricDepthFocus();
        CurrentLyricLine = parsed.Count > 0 ? parsed[0].Text : "暂无同步歌词";
        CurrentLyricTranslation = parsed.Count > 0 ? parsed[0].Translation ?? string.Empty : string.Empty;
        if (parsed.Count > 0)
        {
            UpdateActiveLyric(PositionMs);
        }
    }

    private void UpdateActiveLyric(long posMs)
    {
        if (_lyrics.Count == 0) return;
        var idx = LyricParser.FindActiveLineIndex(_lyrics, posMs, LyricOffsetMs);
        var focusIdx = idx >= 0 ? idx : 0;
        if (focusIdx != _activeLyricIndex)
        {
            ActiveLyricIndex = focusIdx;
            RefreshLyricDepthFocus();
        }
        if (focusIdx >= 0 && focusIdx < _lyrics.Count)
        {
            var line = _lyrics[focusIdx];
            CurrentLyricLine = line.Text;
            CurrentLyricTranslation = line.Translation ?? string.Empty;
            long? nextStart = focusIdx + 1 < _lyrics.Count ? _lyrics[focusIdx + 1].StartMs : null;
            CurrentLyricLineProgress = KaraokeLyricHelper.ComputeEffectiveLineProgress(
                line, posMs, LyricOffsetMs, nextStart, DurationMs);
        }
    }

    /// 用户手动滚动歌词时实时切换视野焦点的景深聚焦行，传 null 恢复跟随当前播放行。
    public void SetManualLyricFocusIndex(int? index)
    {
        if (index.HasValue && (index.Value < 0 || index.Value >= _lyrics.Count)) return;
        if (_manualLyricFocusIndex == index) return;
        _manualLyricFocusIndex = index;
        OnPropertyChanged(nameof(IsManualLyricBrowsing));
        RefreshLyricDepthFocus();
    }

    private void RefreshLyricDepthFocus()
    {
        var active = _activeLyricIndex >= 0 ? _activeLyricIndex : 0;
        var focus = _manualLyricFocusIndex ?? active;
        var browseClear = _manualLyricFocusIndex.HasValue ? 1.0 : 0.0;
        for (var i = 0; i < _lyrics.Count; i++)
        {
            _lyrics[i].ApplyContinuousFocus(
                i - focus,
                _isStageBrightBackdrop,
                browseClear,
                isPlaybackActiveLine: i == _activeLyricIndex);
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
