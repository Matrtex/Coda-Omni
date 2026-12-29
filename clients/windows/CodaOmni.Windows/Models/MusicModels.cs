// Windows 原生端核心音乐领域模型、平台徽标映射、统一音质格式化与跨端同步快照定义。

using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Models;

public sealed class ArtistCredit
{
    [JsonPropertyName("id")]
    public string? Id { get; set; }

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;
}

public sealed class SongItem : INotifyPropertyChanged
{
    private bool _isNowPlaying;
    private bool _isCurrentTrack;

    public event PropertyChangedEventHandler? PropertyChanged;

    [JsonIgnore]
    public bool IsCurrentTrack
    {
        get => _isCurrentTrack;
        set
        {
            if (_isCurrentTrack == value) return;
            _isCurrentTrack = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsCurrentTrack)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CurrentTrackVisibility)));
        }
    }

    [JsonIgnore]
    public Visibility CurrentTrackVisibility => _isCurrentTrack ? Visibility.Visible : Visibility.Collapsed;

    [JsonIgnore]
    public bool IsNowPlaying
    {
        get => _isNowPlaying;
        set
        {
            if (_isNowPlaying == value) return;
            _isNowPlaying = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsNowPlaying)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(PlayingWaveVisibility)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IdlePlayVisibility)));
        }
    }

    [JsonIgnore]
    public Visibility PlayingWaveVisibility => _isNowPlaying ? Visibility.Visible : Visibility.Collapsed;

    [JsonIgnore]
    public Visibility IdlePlayVisibility => _isNowPlaying ? Visibility.Collapsed : Visibility.Visible;

    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("sourceId")]
    public string SourceId { get; set; } = "local";

    [JsonPropertyName("sourceName")]
    public string SourceName { get; set; } = string.Empty;

    [JsonPropertyName("title")]
    public string Title { get; set; } = string.Empty;

    [JsonPropertyName("artistText")]
    public string ArtistText { get; set; } = "未知歌手";

    [JsonPropertyName("artistId")]
    public string? ArtistId { get; set; }

    [JsonPropertyName("albumName")]
    public string AlbumName { get; set; } = string.Empty;

    [JsonPropertyName("albumId")]
    public string? AlbumId { get; set; }

    [JsonPropertyName("durationMs")]
    public long DurationMs { get; set; }

    [JsonPropertyName("coverUrl")]
    public string? CoverUrl { get; set; }

    [JsonPropertyName("localPath")]
    public string? LocalPath { get; set; }

    [JsonPropertyName("localLrcPath")]
    public string? LocalLrcPath { get; set; }

    [JsonPropertyName("kind")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public string? Kind { get; set; }

    [JsonPropertyName("data")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public JsonElement? ExtraData { get; set; }

    [JsonIgnore]
    public string SongKey => string.Equals(Kind, "cloud", StringComparison.OrdinalIgnoreCase)
        ? $"{SourceId}:cloud:{Id}"
        : $"{SourceId}:{Id}";

    [JsonIgnore]
    public string DurationLabel => FormatHelpers.FormatDuration(DurationMs);

    [JsonIgnore]
    public string PlatformTag => string.Equals(SourceId, "local", StringComparison.OrdinalIgnoreCase)
        ? "本地"
        : (string.IsNullOrWhiteSpace(SourceName) ? SourceId : SourceName);

    [JsonIgnore]
    public string SubtitleLine => string.IsNullOrWhiteSpace(AlbumName)
        ? ArtistText
        : $"{ArtistText} · {AlbumName}";

    [JsonIgnore]
    public string EyebrowLabel { get; set; } = "每日精选";

    [JsonIgnore]
    public string TrackIndexLabel { get; set; } = string.Empty;

    [JsonIgnore]
    public string PrimaryArtistName => ArtistText.Split('/', StringSplitOptions.TrimEntries).FirstOrDefault() ?? ArtistText;

    [JsonIgnore]
    public string? SourceIconUrl { get; set; }

    [JsonIgnore]
    public string SourceShortName { get; set; } = string.Empty;

    [JsonIgnore]
    public string SourceBrandColor { get; set; } = "#8E8E93";

    [JsonIgnore]
    public bool ShowSourceBadge { get; set; }

    [JsonIgnore]
    public Visibility SourceBadgeVisibility =>
        ShowSourceBadge && !string.IsNullOrWhiteSpace(SourceShortName) ? Visibility.Visible : Visibility.Collapsed;

    [JsonIgnore]
    public Visibility SourceBadgeIconVisibility =>
        !string.IsNullOrWhiteSpace(SourceIconUrl) ? Visibility.Visible : Visibility.Collapsed;

    [JsonIgnore]
    public Visibility SourceBadgeDotVisibility =>
        string.IsNullOrWhiteSpace(SourceIconUrl) ? Visibility.Visible : Visibility.Collapsed;

    [JsonIgnore]
    public Brush SourceBadgeBrandBrush => PlatformAccountItem.ParseBrandBrush(SourceBrandColor, 0xFF, Brushes.Gray);
}

public sealed class ArtistItem
{
    public string Id { get; set; } = string.Empty;
    public string SourceId { get; set; } = string.Empty;
    public string SourceName { get; set; } = string.Empty;
    public string Name { get; set; } = string.Empty;
    public List<string> Aliases { get; set; } = new();
    public string? AvatarUrl { get; set; }
    public int MusicSize { get; set; }
    public int AlbumSize { get; set; }
    public string BriefDesc { get; set; } = string.Empty;

    public string AliasLine => Aliases.Count > 0 ? string.Join(" / ", Aliases.Take(3)) : string.Empty;

    public string StatsLine
    {
        get
        {
            var parts = new List<string>();
            if (MusicSize > 0) parts.Add($"{MusicSize} 首歌曲");
            if (AlbumSize > 0) parts.Add($"{AlbumSize} 张专辑");
            return parts.Count > 0 ? string.Join(" · ", parts) : (string.IsNullOrWhiteSpace(SourceName) ? "歌手主页" : SourceName);
        }
    }

    public string InitialGlyph => string.IsNullOrWhiteSpace(Name) ? "歌" : Name.Trim()[..1].ToUpperInvariant();
    public string PlatformTag => string.Equals(SourceId, "local", StringComparison.OrdinalIgnoreCase)
        ? "本地"
        : (string.IsNullOrWhiteSpace(SourceName) ? SourceId : SourceName);
    public System.Windows.Visibility AvatarVisibility =>
        string.IsNullOrWhiteSpace(AvatarUrl) ? System.Windows.Visibility.Collapsed : System.Windows.Visibility.Visible;
    public System.Windows.Visibility FallbackVisibility =>
        string.IsNullOrWhiteSpace(AvatarUrl) ? System.Windows.Visibility.Visible : System.Windows.Visibility.Collapsed;

    public string? SourceIconUrl { get; set; }
    public string SourceShortName { get; set; } = string.Empty;
    public string SourceBrandColor { get; set; } = "#8E8E93";
    public bool ShowSourceBadge { get; set; }
    public Visibility SourceBadgeVisibility =>
        ShowSourceBadge && !string.IsNullOrWhiteSpace(SourceShortName) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SourceBadgeIconVisibility =>
        !string.IsNullOrWhiteSpace(SourceIconUrl) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SourceBadgeDotVisibility =>
        string.IsNullOrWhiteSpace(SourceIconUrl) ? Visibility.Visible : Visibility.Collapsed;
    public Brush SourceBadgeBrandBrush => PlatformAccountItem.ParseBrandBrush(SourceBrandColor, 0xFF, Brushes.Gray);
}

public sealed class AlbumItem
{
    public string Id { get; set; } = string.Empty;
    public string SourceId { get; set; } = string.Empty;
    public string SourceName { get; set; } = string.Empty;
    public string Name { get; set; } = string.Empty;
    public string? ArtistId { get; set; }
    public string ArtistName { get; set; } = "未知歌手";
    public string? CoverUrl { get; set; }
    public string PublishDate { get; set; } = string.Empty;
    public string Company { get; set; } = string.Empty;
    public string Description { get; set; } = string.Empty;
    public int TrackCount { get; set; }

    public string MetaLine
    {
        get
        {
            var parts = new List<string>();
            if (!string.IsNullOrWhiteSpace(PublishDate)) parts.Add(PublishDate);
            if (TrackCount > 0) parts.Add($"{TrackCount} 首歌曲");
            if (!string.IsNullOrWhiteSpace(Company)) parts.Add(Company);
            return parts.Count > 0 ? string.Join(" · ", parts) : SourceName;
        }
    }

    public string TrackCountLabel => TrackCount > 0
        ? $"{TrackCount} 首歌曲"
        : (!string.IsNullOrWhiteSpace(Company) ? Company : SourceName);

    public string SubtitleLine => string.IsNullOrWhiteSpace(PublishDate)
        ? ArtistName
        : $"{ArtistName} · {PublishDate[..Math.Min(4, PublishDate.Length)]}";

    public string? SourceIconUrl { get; set; }
    public string SourceShortName { get; set; } = string.Empty;
    public string SourceBrandColor { get; set; } = "#8E8E93";
    public bool ShowSourceBadge { get; set; }
    public Visibility SourceBadgeVisibility =>
        ShowSourceBadge && !string.IsNullOrWhiteSpace(SourceShortName) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SourceBadgeIconVisibility =>
        !string.IsNullOrWhiteSpace(SourceIconUrl) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SourceBadgeDotVisibility =>
        string.IsNullOrWhiteSpace(SourceIconUrl) ? Visibility.Visible : Visibility.Collapsed;
    public Brush SourceBadgeBrandBrush => PlatformAccountItem.ParseBrandBrush(SourceBrandColor, 0xFF, Brushes.Gray);
}

public sealed class UserPlaylistItem : INotifyPropertyChanged
{
    private bool _isNowPlaying;
    private CodaOmni.Windows.Services.PlaylistCoverImage? _coverImage;

    public event PropertyChangedEventHandler? PropertyChanged;

    [JsonIgnore]
    public bool IsNowPlaying
    {
        get => _isNowPlaying;
        set
        {
            if (_isNowPlaying == value) return;
            _isNowPlaying = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IsNowPlaying)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(PlayingWaveVisibility)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(IdlePlayVisibility)));
        }
    }

    [JsonIgnore]
    public Visibility PlayingWaveVisibility => _isNowPlaying ? Visibility.Visible : Visibility.Collapsed;

    [JsonIgnore]
    public Visibility IdlePlayVisibility => _isNowPlaying ? Visibility.Collapsed : Visibility.Visible;

    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("sourceId")]
    public string SourceId { get; set; } = "local";

    [JsonPropertyName("sourceName")]
    public string SourceName { get; set; } = "本地歌单";

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("coverUrl")]
    public string? CoverUrl { get; set; }

    [JsonPropertyName("coverImage")]
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
    public CodaOmni.Windows.Services.PlaylistCoverImage? CoverImage
    {
        get => _coverImage;
        set
        {
            _coverImage = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CoverImage)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(DisplayCoverUrl)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(CoverVisibility)));
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(FallbackVisibility)));
        }
    }

    [JsonIgnore]
    public string? DisplayCoverUrl => _coverImage?.ToDataUri() ?? CoverUrl;

    [JsonPropertyName("trackCount")]
    public int TrackCount { get; set; }

    [JsonPropertyName("isCloud")]
    public bool IsCloud { get; set; }

    [JsonPropertyName("copywriter")]
    public string Copywriter { get; set; } = string.Empty;

    [JsonPropertyName("playCount")]
    public long PlayCount { get; set; }

    [JsonPropertyName("isPersonalized")]
    public bool IsPersonalized { get; set; }

    [JsonPropertyName("groupId")]
    public string GroupId { get; set; } = string.Empty;

    [JsonPropertyName("groupName")]
    public string GroupName { get; set; } = string.Empty;

    [JsonPropertyName("groupOrder")]
    public int GroupOrder { get; set; } = 50;

    [JsonPropertyName("isSubscribed")]
    public bool IsSubscribed { get; set; }

    [JsonPropertyName("creatorName")]
    public string CreatorName { get; set; } = string.Empty;

    [JsonPropertyName("songs")]
    public List<SongItem> Songs { get; set; } = new();

    [JsonIgnore]
    public string ResolvedGroupId => !string.IsNullOrWhiteSpace(GroupId)
        ? GroupId
        : (IsCloud ? $"{SourceId}:{(IsSubscribed ? "subscribed" : "created")}" : "local:created");

    [JsonIgnore]
    public string ResolvedGroupName => !string.IsNullOrWhiteSpace(GroupName)
        ? GroupName
        : (IsCloud ? (IsSubscribed ? "收藏的歌单" : "创建的歌单") : "本地歌单");

    [JsonIgnore]
    public int ResolvedGroupOrder => GroupOrder > 0
        ? GroupOrder
        : (IsCloud ? (IsSubscribed ? 20 : 10) : 90);

    [JsonIgnore]
    public string PlatformShortName => string.Equals(SourceId, "local", StringComparison.OrdinalIgnoreCase)
        ? "本地"
        : (string.IsNullOrWhiteSpace(SourceName) ? SourceId : SourceName);

    [JsonIgnore]
    public string PlaylistKey => $"{SourceId}:{Id}";

    [JsonIgnore]
    public int EffectiveCount => TrackCount > 0 ? TrackCount : Songs.Count;

    [JsonIgnore]
    public bool HasCompleteTracks => Songs.Count > 0 && (!IsCloud || Songs.Count >= TrackCount);

    [JsonIgnore]
    public string CountLabel => EffectiveCount > 0 ? EffectiveCount.ToString() : string.Empty;

    [JsonIgnore]
    public string PlayCountBadge
    {
        get
        {
            if (IsPersonalized && Id.EndsWith("-daily-recommend", StringComparison.OrdinalIgnoreCase)) return "每日专属";
            if (PlayCount >= 100_000_000) return $"{PlayCount / 100_000_000.0:0.0}亿";
            if (PlayCount >= 10_000) return $"{PlayCount / 10_000.0:0.#}万";
            if (PlayCount >= 1_000) return $"{PlayCount / 1_000.0:0.#}K";
            return PlayCount > 0 ? PlayCount.ToString() : string.Empty;
        }
    }

    [JsonIgnore]
    public System.Windows.Visibility PlayCountBadgeVisibility =>
        string.IsNullOrEmpty(PlayCountBadge) ? System.Windows.Visibility.Collapsed : System.Windows.Visibility.Visible;

    [JsonIgnore]
    public string CardSubtitle
    {
        get
        {
            if (!string.IsNullOrWhiteSpace(Copywriter)) return Copywriter;
            if (EffectiveCount > 0) return $"{EffectiveCount} 首歌曲";
            return string.IsNullOrWhiteSpace(SourceName) ? "精选歌单" : SourceName;
        }
    }

    [JsonIgnore]
    public string SubtitleLine
    {
        get
        {
            var groupTag = IsCloud
                ? $"{PlatformShortName} · {ResolvedGroupName}"
                : "本地歌单";
            return EffectiveCount > 0 ? $"{groupTag} · {EffectiveCount} 首" : groupTag;
        }
    }

    [JsonIgnore]
    public System.Windows.Visibility CoverVisibility =>
        string.IsNullOrWhiteSpace(DisplayCoverUrl) ? System.Windows.Visibility.Collapsed : System.Windows.Visibility.Visible;

    [JsonIgnore]
    public System.Windows.Visibility FallbackVisibility =>
        string.IsNullOrWhiteSpace(DisplayCoverUrl) ? System.Windows.Visibility.Visible : System.Windows.Visibility.Collapsed;
}

public sealed class ListeningRecordItem
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = Guid.NewGuid().ToString("N");

    [JsonPropertyName("songKey")]
    public string SongKey { get; set; } = string.Empty;

    [JsonPropertyName("song")]
    public SongItem Song { get; set; } = new();

    [JsonPropertyName("playedAt")]
    public long PlayedAt { get; set; }

    [JsonPropertyName("listenedMs")]
    public long ListenedMs { get; set; }

    [JsonPropertyName("completed")]
    public bool Completed { get; set; }
}

public sealed class PluginSummary
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("version")]
    public string Version { get; set; } = "1.0.0";

    [JsonPropertyName("mode")]
    public string Mode { get; set; } = "enabled";

    [JsonPropertyName("active")]
    public bool Active { get; set; }

    [JsonPropertyName("sha256")]
    public string Sha256 { get; set; } = string.Empty;
}

public sealed class ReportSummary
{
    public int TotalPlays { get; set; }
    public int TotalMinutes { get; set; }
    public int UniqueSongs { get; set; }
    public int PeakHour { get; set; } = 21;
    public List<(SongItem Song, int Count)> TopSongs { get; set; } = new();
}

public sealed class CommentItem
{
    public string Id { get; set; } = string.Empty;
    public string Nickname { get; set; } = "听友";
    public string? AvatarUrl { get; set; }
    public string TimeLabel { get; set; } = string.Empty;
    public string Content { get; set; } = string.Empty;
    public int LikedCount { get; set; }

    public string FormattedLikes => LikedCount > 0 ? LikedCount.ToString("N0") : string.Empty;
    public string InitialGlyph => string.IsNullOrWhiteSpace(Nickname)
        ? "乐"
        : Nickname.Trim()[..1].ToUpperInvariant();
    public System.Windows.Visibility TimeVisibility =>
        string.IsNullOrWhiteSpace(TimeLabel) ? System.Windows.Visibility.Collapsed : System.Windows.Visibility.Visible;
}

public enum PlaybackLoopMode
{
    RepeatAll,
    Shuffle,
    RepeatOne,
    Sequence
}

public sealed class TrackQualityOptionItem
{
    public string Id { get; set; } = "standard";
    public string Label { get; set; } = "标准音质";
    public string Detail { get; set; } = string.Empty;
    public string Badge { get; set; } = string.Empty;
    public bool Available { get; set; } = true;
    public bool Selectable { get; set; } = true;
    public bool RequiresVip { get; set; }
    public string Reason { get; set; } = string.Empty;
}

public sealed class TrackQualitiesPayload
{
    public string SourceId { get; set; } = string.Empty;
    public string SourceName { get; set; } = string.Empty;
    public bool SupportsQualitySwitch { get; set; }
    public string DefaultQuality { get; set; } = "standard";
    public List<TrackQualityOptionItem> Qualities { get; set; } = new();
}

public sealed class AudioResolveOutcome
{
    public string Status { get; set; } = "unavailable";
    public string? Url { get; set; }
    public string QualityId { get; set; } = "standard";
    public string ActualQualityId { get; set; } = string.Empty;
    public string QualityLabel { get; set; } = "暂不可播";
    public bool IsTrial { get; set; }
    public string Reason { get; set; } = "unavailable";
    public string Message { get; set; } = string.Empty;
    public string SourceName { get; set; } = string.Empty;
    public List<TrackQualityOptionItem> AvailableQualities { get; set; } = new();
    public bool IsPlayable => !string.IsNullOrWhiteSpace(Url) && Status != "unavailable";
}

public static class FormatHelpers
{
    private static readonly Dictionary<string, string> QualityNames = new(StringComparer.OrdinalIgnoreCase)
    {
        ["standard"] = "标准",
        ["higher"] = "较高",
        ["aac-256"] = "高质量",
        ["aac256"] = "高质量",
        ["aac_256"] = "高质量",
        ["exhigh"] = "极高",
        ["alac"] = "无损",
        ["lossless"] = "无损",
        ["trial"] = "试听",
        ["preview"] = "试听",
        ["hires"] = "Hi-Res",
        ["jyeffect"] = "高清臻音",
        ["sky"] = "全景声",
        ["jymaster"] = "母带"
    };

    public static string FormatDuration(long ms)
    {
        if (ms <= 0) return "0:00";
        var totalSec = ms / 1000;
        var hours = totalSec / 3600;
        var minutes = (totalSec % 3600) / 60;
        var seconds = totalSec % 60;
        return hours > 0 ? $"{hours}:{minutes:D2}:{seconds:D2}" : $"{minutes}:{seconds:D2}";
    }

    public static string? TryGetKnownQualityName(string? quality)
    {
        var key = quality?.Trim();
        if (string.IsNullOrEmpty(key)) return null;
        return QualityNames.TryGetValue(key, out var label) ? label : null;
    }

    public static string FormatQualityLabel(string quality, double? bitrate = null)
    {
        var key = quality.Trim();
        var name = QualityNames.TryGetValue(key, out var label) ? label : key;
        if (bitrate is > 0)
        {
            var kbps = bitrate.Value > 10000 ? bitrate.Value / 1000.0 : bitrate.Value;
            var rounded = Math.Round(kbps, 1);
            var numText = Math.Abs(rounded - Math.Truncate(rounded)) < 0.01
                ? ((int)rounded).ToString()
                : rounded.ToString("F1");
            return $"{name} · {numText} kbps";
        }
        return name;
    }

    public static string ResolveDisplayQualityLabel(
        string? qualityId,
        string? actualQualityId,
        bool isTrial,
        double? bitrate,
        IReadOnlyList<TrackQualityOptionItem>? qualities,
        string? sourceName = null)
    {
        if (isTrial)
        {
            return string.IsNullOrWhiteSpace(sourceName) ? "试听" : $"{sourceName} · 试听";
        }

        var actual = actualQualityId?.Trim() ?? string.Empty;
        if (!string.IsNullOrEmpty(actual))
        {
            if (TryGetKnownQualityName(actual) is not null)
            {
                return FormatQualityLabel(actual, bitrate);
            }
            var actualOption = qualities?.FirstOrDefault(x => string.Equals(x.Id, actual, StringComparison.OrdinalIgnoreCase));
            if (actualOption is not null && !string.IsNullOrWhiteSpace(actualOption.Label))
            {
                return bitrate is > 0
                    ? $"{actualOption.Label} · {FormatQualityLabel(actual, bitrate).Split('·').Last().Trim()}"
                    : actualOption.Label;
            }
        }

        var logical = qualityId?.Trim() ?? string.Empty;
        var matchedOption = !string.IsNullOrEmpty(logical)
            ? qualities?.FirstOrDefault(x => string.Equals(x.Id, logical, StringComparison.OrdinalIgnoreCase))
            : null;
        if (matchedOption is not null && !string.IsNullOrWhiteSpace(matchedOption.Label))
        {
            return bitrate is > 0
                ? $"{matchedOption.Label} · {FormatQualityLabel(logical, bitrate).Split('·').Last().Trim()}"
                : matchedOption.Label;
        }
        if (!string.IsNullOrEmpty(logical))
        {
            return FormatQualityLabel(logical, bitrate);
        }
        if (qualities is { Count: 1 } && !string.IsNullOrWhiteSpace(qualities[0].Label))
        {
            return qualities[0].Label;
        }
        return "音质未知";
    }
}
