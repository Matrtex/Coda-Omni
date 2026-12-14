// Windows 原生主窗口 MVVM 视图模型：统筹导航、播放控制、歌词同步、插件管理与听歌报告。

using System.Collections.ObjectModel;
using System.ComponentModel;
using System.IO;
using System.Runtime.CompilerServices;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed class MainViewModel : INotifyPropertyChanged
{
    private readonly BridgeClient _bridge = new();
    private readonly LocalLibraryService _library = new();
    private readonly NativeAudioEngine _audio = new();

    private string _activePage = "home";
    private string _statusMessage = "就绪 · 拖入本地音频或导入 .codaplugin 开始聆听";
    private bool _bridgeOnline;
    private SongItem? _currentSong;
    private bool _isPlaying;
    private long _positionMs;
    private long _durationMs;
    private string _qualityLabel = "标准";
    private string _currentLyricLine = "暂无同步歌词";
    private string _currentLyricTranslation = string.Empty;
    private double _volume = 0.85;
    private string _searchKeyword = string.Empty;
    private long _sessionStartedAt;
    private List<LyricLineItem> _lyrics = new();

    public event PropertyChangedEventHandler? PropertyChanged;

    public ObservableCollection<SongItem> LocalTracks { get; } = new();
    public ObservableCollection<SongItem> LikedSongs { get; } = new();
    public ObservableCollection<SongItem> SearchResults { get; } = new();
    public ObservableCollection<PluginSummary> Plugins { get; } = new();
    public ObservableCollection<LyricLineItem> LyricLines { get; } = new();

    public List<ListeningRecordItem> History { get; private set; } = new();

    public string ActivePage
    {
        get => _activePage;
        set => SetField(ref _activePage, value);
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
        private set => SetField(ref _isPlaying, value);
    }

    public long PositionMs
    {
        get => _positionMs;
        private set
        {
            if (SetField(ref _positionMs, value)) OnPropertyChanged(nameof(PositionLabel));
        }
    }

    public long DurationMs
    {
        get => _durationMs;
        private set
        {
            if (SetField(ref _durationMs, value)) OnPropertyChanged(nameof(DurationLabel));
        }
    }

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

    public double Volume
    {
        get => _volume;
        set
        {
            if (SetField(ref _volume, Math.Clamp(value, 0, 1)))
            {
                _audio.Volume = _volume;
            }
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

        _audio.PlayStateChanged += playing => IsPlaying = playing;
        _audio.ProgressUpdated += (pos, dur) =>
        {
            PositionMs = pos;
            if (dur > 0) DurationMs = dur;
            UpdateActiveLyric(pos);
        };
        _audio.TrackEnded += () => _ = PlayNextAsync(false);
    }

    public async Task InitializeAsync()
    {
        BridgeOnline = await _bridge.CheckHealthAsync();
        if (BridgeOnline)
        {
            await RefreshPluginsAsync();
            StatusMessage = $"已连接本地插件桥接服务 · 已安装 {Plugins.Count} 个插件";
        }
        else
        {
            StatusMessage = "离线本地模式（支持直接拖入本地音频播放，启动 Bridge 后可使用插件）";
        }
    }

    public async Task RefreshPluginsAsync()
    {
        Plugins.Clear();
        var list = await _bridge.ListPluginsAsync();
        foreach (var p in list) Plugins.Add(p);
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
            var remote = await _bridge.AggregateSearchSongsAsync(kw);
            foreach (var r in remote) SearchResults.Add(r);
        }
        StatusMessage = $"搜索“{kw}”找到 {SearchResults.Count} 首结果";
    }

    public async Task PlaySongsAsync(IList<SongItem> songs, int startIndex)
    {
        if (songs.Count == 0) return;
        _audio.SetQueue(songs, startIndex);
        if (_audio.CurrentSong is not null)
        {
            await LoadAndPlayAsync(_audio.CurrentSong);
        }
    }

    public void TogglePlayPause() => _audio.TogglePlayPause();

    public void SeekToMs(long ms) => _audio.SeekToMs(ms);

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
            var (lrc, trans) = await _bridge.ResolveLyricsAsync(song);
            if (!string.IsNullOrWhiteSpace(lrc))
            {
                ApplyParsedLyrics(LyricParser.ParseLrc(lrc, trans));
                return;
            }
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
        var idx = LyricParser.FindActiveLineIndex(_lyrics, posMs);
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
        OnPropertyChanged(nameof(Report));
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
