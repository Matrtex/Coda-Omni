// Windows 原生本地音频导入、JSON 资料持久化与多周期听歌报告聚合服务。

using System.IO;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class WindowsAppSettings
{
    /// 浅色/深色外观持久化（true 为浅色，false 为深色）。
    public bool IsLightTheme { get; set; }

    /// 点击右上角关闭按钮时的行为：ask（首次询问）/ minimize（最小化到托盘）/ exit（直接退出）。
    public string CloseBehavior { get; set; } = "ask";

    /// 保存插件声明的音质标识，重启后仍可匹配自定义档位。
    public string PreferredQuality { get; set; } = "lossless";

    /// 播放音量（0.0 ~ 1.0）。
    public double Volume { get; set; } = 0.85;

    /// 循环模式：all / one / shuffle / none。
    public string LoopMode { get; set; } = "all";

    /// 侧栏选中的音乐声源（aggregate 或具体平台 ID）。
    public string SelectedPlatformId { get; set; } = "aggregate";

    /// 全局网络代理模式：system（跟随系统）/ custom（自定义）/ direct（直连）。
    public string ProxyMode { get; set; } = "system";

    /// 自定义代理协议：http / https / socks5。
    public string ProxyProtocol { get; set; } = "http";

    /// 自定义代理主机地址。
    public string ProxyHost { get; set; } = "127.0.0.1";

    /// 自定义代理端口。
    public int ProxyPort { get; set; } = 7890;

    /// 自定义代理认证用户名（可选）。
    public string ProxyUsername { get; set; } = string.Empty;

    /// 自定义代理认证密码（可选）。
    public string ProxyPassword { get; set; } = string.Empty;

    /// 代理分流范围：overseas（智能分流：仅 GitHub 更新与 Apple Music 走代理）/ global（全局代理）。
    public string ProxyScope { get; set; } = "overseas";

    /// 桌面歌词用户上次拖动保存的水平中心坐标（DIP，空表示尚未拖动过、默认水平居中）。
    public double? DesktopLyricsCenterX { get; set; }

    /// 桌面歌词用户上次拖动保存的顶部坐标（DIP，空表示默认贴近屏幕底部）。
    public double? DesktopLyricsTop { get; set; }
}

public sealed class LocalLibraryService
{
    private readonly string _dataRoot;
    private readonly string _likedPath;
    private readonly string _legacyLikedPath;
    private readonly string _historyPath;
    private readonly string _playlistsPath;
    private readonly string _settingsPath;
    public LocalTrackIndex Tracks { get; }

    public LocalLibraryService(string? customDataRoot = null)
    {
        _dataRoot = string.IsNullOrWhiteSpace(customDataRoot)
            ? Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "CodaOmni"
            )
            : customDataRoot;
        Directory.CreateDirectory(_dataRoot);
        _likedPath = Path.Combine(_dataRoot, "liked-local.json");
        _legacyLikedPath = Path.Combine(_dataRoot, "liked.json");
        _historyPath = Path.Combine(_dataRoot, "history.json");
        _playlistsPath = Path.Combine(_dataRoot, "playlists.json");
        _settingsPath = Path.Combine(_dataRoot, "settings.json");
        Tracks = new LocalTrackIndex(_dataRoot);
    }

    public WindowsAppSettings LoadSettings()
    {
        var loaded = ReadJson<WindowsAppSettings>(_settingsPath) ?? new WindowsAppSettings();
        loaded.CloseBehavior = NormalizeCloseBehavior(loaded.CloseBehavior);
        loaded.PreferredQuality = string.IsNullOrWhiteSpace(loaded.PreferredQuality)
            ? "lossless" : loaded.PreferredQuality.Trim();
        loaded.Volume = double.IsFinite(loaded.Volume) ? Math.Clamp(loaded.Volume, 0.0, 1.0) : 0.85;
        if (loaded.LoopMode is not ("all" or "one" or "shuffle" or "none"))
        {
            loaded.LoopMode = "all";
        }
        if (string.IsNullOrWhiteSpace(loaded.SelectedPlatformId))
        {
            loaded.SelectedPlatformId = "aggregate";
        }
        if (loaded.DesktopLyricsCenterX.HasValue && !double.IsFinite(loaded.DesktopLyricsCenterX.Value))
        {
            loaded.DesktopLyricsCenterX = null;
        }
        if (loaded.DesktopLyricsTop.HasValue && !double.IsFinite(loaded.DesktopLyricsTop.Value))
        {
            loaded.DesktopLyricsTop = null;
        }
        return loaded;
    }

    public void SaveSettings(WindowsAppSettings settings)
    {
        settings.CloseBehavior = NormalizeCloseBehavior(settings.CloseBehavior);
        WriteJson(_settingsPath, settings);
    }

    public static string NormalizeCloseBehavior(string? mode) =>
        mode?.Trim().ToLowerInvariant() switch
        {
            "minimize" => "minimize",
            "exit" => "exit",
            _ => "ask"
        };

    internal sealed record LocalLikes(List<SongItem> Songs, List<string> RestoredSources);

    // 旧文件混存了本机点击的红心与平台同步结果，保留原件，只自动接纳可确认的本地曲目。
    internal (LocalLikes Local, List<SongItem> Legacy) ReadLikes()
    {
        var legacy = (ReadJson<List<SongItem>>(_legacyLikedPath) ?? [])
            .Where(s => s is not null && !string.IsNullOrWhiteSpace(s.Id) && !string.IsNullOrWhiteSpace(s.Title))
            .DistinctBy(s => s.SongKey).ToList();
        static bool LocalFile(SongItem s) => string.Equals(s.SourceId, "local", StringComparison.OrdinalIgnoreCase)
            || !string.IsNullOrWhiteSpace(s.LocalPath);
        var local = ReadJson<LocalLikes>(_likedPath) is { Songs: not null, RestoredSources: not null } saved
            ? saved : new LocalLikes(legacy.Where(LocalFile).ToList(), []);
        var restored = local.RestoredSources.ToHashSet(StringComparer.OrdinalIgnoreCase);
        legacy.RemoveAll(s => LocalFile(s) || string.IsNullOrWhiteSpace(s.SourceId) || restored.Contains(s.SourceId));
        return (local, legacy);
    }

    public List<SongItem> LoadLikedSongs() => ReadLikes().Local.Songs;

    public void SaveLikedSongs(IEnumerable<SongItem> songs) =>
        SaveLocalLikes(new LocalLikes(songs.ToList(), ReadLikes().Local.RestoredSources));

    internal void SaveLocalLikes(LocalLikes local) => WriteJson(_likedPath, local);

    public List<UserPlaylistItem> LoadLocalPlaylists()
    {
        if (!File.Exists(_playlistsPath)) return new();
        string raw;
        try
        {
            raw = PlaylistSanitizeHelper.ReadAllTextStrictUtf8(_playlistsPath, PlaylistExchangeService.MaxBytes);
        }
        catch
        {
            return new();
        }
        try
        {
            var legacy = JsonSerializer.Deserialize<List<UserPlaylistItem>>(raw);
            if (legacy is not null) return legacy;
        }
        catch
        {
            // 兼容统一 v1 信封或其他合法本地歌单格式。
        }
        try
        {
            return PlaylistExchangeService.Decode(raw);
        }
        catch
        {
            return new();
        }
    }

    public void SaveLocalPlaylists(IEnumerable<UserPlaylistItem> playlists) =>
        WriteJson(_playlistsPath, playlists.Where(p => !p.IsCloud).ToList());

    public List<ListeningRecordItem> LoadHistory() => ReadJson<List<ListeningRecordItem>>(_historyPath) ?? new();

    public void SaveHistory(IEnumerable<ListeningRecordItem> records) => WriteJson(_historyPath, records.Take(1000).ToList());

    internal static bool IsAudioPath(string path) =>
        Path.GetExtension(path).ToLowerInvariant() is ".mp3" or ".flac" or ".m4a" or ".wav" or ".aac" or ".ogg" or ".wma";

    public static List<SongItem> ImportAudioFiles(IEnumerable<string> filePaths) =>
        filePaths.Select(path => ImportAudioFile(path)).OfType<SongItem>().ToList();

    internal static SongItem? ImportAudioFile(string fullPath, string? id = null)
    {
        if (!IsAudioPath(fullPath) || !File.Exists(fullPath)) return null;

        var stem = Path.GetFileNameWithoutExtension(fullPath);
        var parts = stem.Split(" - ", 2, StringSplitOptions.TrimEntries);
        var lrcCandidate = Path.ChangeExtension(fullPath, ".lrc");
        return new SongItem
        {
            Id = string.IsNullOrEmpty(id) ? $"win-{Guid.NewGuid():N}" : id,
            SourceId = "local",
            Title = parts.Length == 2 ? parts[1] : stem,
            ArtistText = parts.Length == 2 ? parts[0] : "本地音乐",
            AlbumName = "本地离线曲库",
            LocalPath = fullPath,
            LocalLrcPath = File.Exists(lrcCandidate) ? lrcCandidate : null
        };
    }

    public static ReportSummary BuildReport(IEnumerable<ListeningRecordItem> records, int? windowDays = null)
    {
        var nowMs = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var cutoff = windowDays.HasValue ? nowMs - windowDays.Value * 86_400_000L : 0L;
        var filtered = records.Where(r => r.PlayedAt >= cutoff && r.ListenedMs > 0).ToList();

        var hourCounts = new int[24];
        var bySong = new Dictionary<string, (SongItem Song, int Count)>();
        long totalMs = 0;

        foreach (var rec in filtered)
        {
            totalMs += rec.ListenedMs;
            var hour = DateTimeOffset.FromUnixTimeMilliseconds(rec.PlayedAt).ToLocalTime().Hour;
            hourCounts[hour]++;
            if (bySong.TryGetValue(rec.SongKey, out var entry))
            {
                bySong[rec.SongKey] = (entry.Song, entry.Count + 1);
            }
            else
            {
                bySong[rec.SongKey] = (rec.Song, 1);
            }
        }

        var peakHour = 21;
        var peakVal = -1;
        for (var h = 0; h < 24; h++)
        {
            if (hourCounts[h] > peakVal)
            {
                peakVal = hourCounts[h];
                peakHour = h;
            }
        }

        return new ReportSummary
        {
            TotalPlays = filtered.Count,
            TotalMinutes = (int)Math.Round(totalMs / 60_000.0),
            UniqueSongs = bySong.Count,
            PeakHour = peakHour,
            TopSongs = bySong.Values.OrderByDescending(v => v.Count).Take(10).ToList()
        };
    }

    private static T? ReadJson<T>(string path)
    {
        if (!File.Exists(path)) return default;
        try
        {
            return JsonSerializer.Deserialize<T>(File.ReadAllText(path));
        }
        catch
        {
            return default;
        }
    }

    private static void WriteJson<T>(string path, T data)
    {
        var json = JsonSerializer.Serialize(data, new JsonSerializerOptions { WriteIndented = true });
        PlaylistSanitizeHelper.WriteAllTextAtomic(path, json);
    }
}
