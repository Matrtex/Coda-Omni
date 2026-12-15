// Windows 原生主窗口 MVVM 视图模型：统筹六大页面导航、队列/评论、跨端同步、歌词偏移、睡眠定时、插件管理与听歌报告。

using System.Collections.ObjectModel;
using System.ComponentModel;
using System.IO;
using System.Runtime.CompilerServices;
using System.Windows;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed class MainViewModel : INotifyPropertyChanged
{
    private readonly BridgeClient _bridge = new();
    private readonly LocalLibraryService _library = new();
    private readonly NativeAudioEngine _audio = new();
    private readonly DispatcherTimer _sleepTimer = new();

    private string _activePage = "home";
    private string _statusMessage = "就绪 · 拖入本地音频或连接自托管 Bridge 开始聆听";
    private string _bridgeUrl = "http://127.0.0.1:4318";
    private string _lxScriptInput = string.Empty;
    private bool _bridgeOnline;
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
    private string _searchKeyword = string.Empty;
    private long _sessionStartedAt;
    private List<LyricLineItem> _lyrics = new();

    public event PropertyChangedEventHandler? PropertyChanged;

    public ObservableCollection<SongItem> LocalTracks { get; } = new();
    public ObservableCollection<SongItem> RecommendTracks { get; } = new();
    public ObservableCollection<SongItem> LikedSongs { get; } = new();
    public ObservableCollection<SongItem> SearchResults { get; } = new();
    public ObservableCollection<PluginSummary> Plugins { get; } = new();
    public ObservableCollection<LyricLineItem> LyricLines { get; } = new();
    public ObservableCollection<CommentItem> Comments { get; } = new();
    public ObservableCollection<ListeningRecordItem> RecentRecords { get; } = new();

    public List<ListeningRecordItem> History { get; private set; } = new();

    public string ActivePage
    {
        get => _activePage;
        set
        {
            if (SetField(ref _activePage, value))
            {
                OnPropertyChanged(nameof(HomeVisibility));
                OnPropertyChanged(nameof(SearchVisibility));
                OnPropertyChanged(nameof(LikedVisibility));
                OnPropertyChanged(nameof(LyricsVisibility));
                OnPropertyChanged(nameof(ReportVisibility));
                OnPropertyChanged(nameof(PluginsVisibility));
            }
        }
    }

    public Visibility HomeVisibility => ActivePage == "home" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SearchVisibility => ActivePage == "search" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LikedVisibility => ActivePage == "liked" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LyricsVisibility => ActivePage == "lyrics" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ReportVisibility => ActivePage == "report" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility PluginsVisibility => ActivePage == "plugins" ? Visibility.Visible : Visibility.Collapsed;

    public string BridgeUrl
    {
        get => _bridgeUrl;
        set
        {
            if (SetField(ref _bridgeUrl, value)) _bridge.BaseUrl = value;
        }
    }

    public string LxScriptInput
    {
        get => _lxScriptInput;
        set => SetField(ref _lxScriptInput, value);
    }

    public string StatusMessage
    {
        get => _statusMessage;
        set => SetField(ref _statusMessage, value);
    }

    public bool BridgeOnline
    {
        get => _bridgeOnline;
        set => SetField(ref _bridgeOnline, value);
    }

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

    public string SearchKeyword
    {
        get => _searchKeyword;
        set => SetField(ref _searchKeyword, value);
    }

    public ReportSummary Report => LocalLibraryService.BuildReport(History, 30);

    public MainViewModel()
    {
        foreach (var s in _library.LoadLikedSongs()) LikedSongs.Add(s);
        History = _library.LoadHistory();
        RefreshRecentRecords();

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

    public void ApplyDemoShowcase(
        IList<SongItem> tracks,
        List<LyricLineItem> lyrics,
        IList<CommentItem> comments,
        IList<PluginSummary> plugins)
    {
        LocalTracks.Clear();
        RecommendTracks.Clear();
        LikedSongs.Clear();
        Comments.Clear();
        Plugins.Clear();
        foreach (var song in tracks)
        {
            LocalTracks.Add(song);
            RecommendTracks.Add(song);
        }
        foreach (var fav in tracks.Take(3)) LikedSongs.Add(fav);
        foreach (var c in comments) Comments.Add(c);
        foreach (var p in plugins) Plugins.Add(p);

        BridgeOnline = true;
        CurrentSong = tracks.FirstOrDefault();
        DurationMs = CurrentSong?.DurationMs ?? 224_000;
        PositionMs = 22_500;
        IsPlaying = true;
        QualityLabel = "母带 · 24bit";
        History = tracks.Select((song, idx) => new ListeningRecordItem
        {
            SongKey = song.SongKey,
            Song = song,
            PlayedAt = DateTimeOffset.UtcNow.AddMinutes(-idx * 25).ToUnixTimeMilliseconds(),
            ListenedMs = 185_000 + idx * 14_000,
            Completed = true
        }).ToList();
        RefreshRecentRecords();
        OnPropertyChanged(nameof(Report));
        ApplyParsedLyrics(lyrics);
        UpdateActiveLyric(PositionMs);
        StatusMessage = "演示模式 · Windows 原生 WPF + DWM Mica";
    }

    public async Task InitializeAsync()
    {
        _bridge.BaseUrl = BridgeUrl;
        BridgeOnline = await _bridge.CheckHealthAsync();
        if (BridgeOnline)
        {
            await RefreshPluginsAsync();
            await RefreshRecommendAsync();
            StatusMessage = $"已连接插件桥接服务 ({BridgeUrl}) · 已安装 {Plugins.Count} 个插件";
        }
        else
        {
            StatusMessage = "离线本地模式（可直接拖入本地音频播放，启动 Bridge 后自动启用插件）";
        }
    }

    public async Task RefreshPluginsAsync()
    {
        Plugins.Clear();
        foreach (var p in await _bridge.ListPluginsAsync()) Plugins.Add(p);
    }

    public async Task RefreshRecommendAsync()
    {
        RecommendTracks.Clear();
        foreach (var t in await _bridge.FetchRecommendAsync()) RecommendTracks.Add(t);
    }

    public async Task InstallPluginZipAsync(string zipPath)
    {
        var ok = await _bridge.InstallPluginZipAsync(zipPath);
        if (ok)
        {
            await RefreshPluginsAsync();
            StatusMessage = $"插件安装成功：{Path.GetFileName(zipPath)}";
        }
        else
        {
            StatusMessage = "插件安装失败，请检查 .codaplugin 文件与 Bridge 服务状态";
        }
    }

    public async Task InstallLxScriptAsync()
    {
        var code = LxScriptInput.Trim();
        if (string.IsNullOrEmpty(code)) return;
        var ok = await _bridge.InstallLxScriptAsync(code);
        if (ok)
        {
            LxScriptInput = string.Empty;
            StatusMessage = "已成功导入洛雪自定义音源脚本";
        }
        else
        {
            StatusMessage = "导入洛雪音源脚本失败，请检查 Bridge 连接状态";
        }
    }

    public async Task PushSyncAsync()
    {
        var ok = await _bridge.PushSyncSnapshotAsync(LikedSongs);
        StatusMessage = ok ? $"已推送 {LikedSongs.Count} 首喜欢曲目到跨端快照" : "跨端同步推送失败";
    }

    public async Task PullSyncAsync()
    {
        var pulled = await _bridge.PullSyncLikedSongsAsync();
        var keys = LikedSongs.Select(s => s.SongKey).ToHashSet();
        var added = 0;
        foreach (var s in pulled.Where(s => keys.Add(s.SongKey)))
        {
            LikedSongs.Insert(0, s);
            added++;
        }
        if (added > 0) _library.SaveLikedSongs(LikedSongs);
        StatusMessage = $"已从跨端快照合并 {added} 首我喜欢的曲目";
    }

    public void ImportFiles(IEnumerable<string> paths)
    {
        var imported = LocalLibraryService.ImportAudioFiles(paths);
        foreach (var item in imported) LocalTracks.Insert(0, item);
        StatusMessage = imported.Count > 0 ? $"已导入 {imported.Count} 首本地音频" : "未识别到支持的音频文件";
    }

    public async Task SearchAsync()
    {
        var kw = SearchKeyword.Trim();
        if (string.IsNullOrEmpty(kw)) return;
        SearchResults.Clear();

        foreach (var local in LocalTracks.Where(s =>
                     s.Title.Contains(kw, StringComparison.OrdinalIgnoreCase) ||
                     s.ArtistText.Contains(kw, StringComparison.OrdinalIgnoreCase)))
        {
            SearchResults.Add(local);
        }

        if (BridgeOnline)
        {
            foreach (var r in await _bridge.AggregateSearchSongsAsync(kw)) SearchResults.Add(r);
        }
        StatusMessage = $"搜索“{kw}”找到 {SearchResults.Count} 首结果";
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

    public void ToggleLikeCurrent()
    {
        if (CurrentSong is null) return;
        var existing = LikedSongs.FirstOrDefault(s => s.SongKey == CurrentSong.SongKey);
        if (existing is not null)
        {
            LikedSongs.Remove(existing);
            StatusMessage = $"已取消喜欢：{CurrentSong.Title}";
        }
        else
        {
            LikedSongs.Insert(0, CurrentSong);
            StatusMessage = $"已添加到我喜欢：{CurrentSong.Title}";
        }
        _library.SaveLikedSongs(LikedSongs);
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
        OnPropertyChanged(nameof(Report));
    }

    private void RefreshRecentRecords()
    {
        RecentRecords.Clear();
        foreach (var item in History.Take(30)) RecentRecords.Add(item);
    }

    private bool SetField<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return false;
        field = value;
        OnPropertyChanged(name);
        return true;
    }

    private void OnPropertyChanged([CallerMemberName] string? name = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
}
