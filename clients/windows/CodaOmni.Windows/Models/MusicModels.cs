// Windows 原生端核心音乐领域模型、统一音质格式化与开放跨端同步快照定义。

using System.Text.Json.Serialization;

namespace CodaOmni.Windows.Models;

public sealed class ArtistCredit
{
    [JsonPropertyName("id")]
    public string? Id { get; set; }

    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;
}

public sealed class SongItem
{
    [JsonPropertyName("id")]
    public string Id { get; set; } = string.Empty;

    [JsonPropertyName("sourceId")]
    public string SourceId { get; set; } = "local";

    [JsonPropertyName("title")]
    public string Title { get; set; } = string.Empty;

    [JsonPropertyName("artistText")]
    public string ArtistText { get; set; } = "未知歌手";

    [JsonPropertyName("albumName")]
    public string AlbumName { get; set; } = string.Empty;

    [JsonPropertyName("durationMs")]
    public long DurationMs { get; set; }

    [JsonPropertyName("coverUrl")]
    public string? CoverUrl { get; set; }

    [JsonPropertyName("localPath")]
    public string? LocalPath { get; set; }

    [JsonPropertyName("localLrcPath")]
    public string? LocalLrcPath { get; set; }

    [JsonIgnore]
    public string SongKey => $"{SourceId}:{Id}";

    [JsonIgnore]
    public string DurationLabel => FormatHelpers.FormatDuration(DurationMs);

    [JsonIgnore]
    public string EyebrowLabel { get; set; } = "每日精选";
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
    public string Content { get; set; } = string.Empty;
    public int LikedCount { get; set; }
}

public enum PlaybackLoopMode
{
    RepeatAll,
    Shuffle,
    RepeatOne,
    Sequence
}

public static class FormatHelpers
{
    private static readonly Dictionary<string, string> QualityNames = new(StringComparer.OrdinalIgnoreCase)
    {
        ["standard"] = "标准",
        ["higher"] = "较高",
        ["exhigh"] = "极高",
        ["lossless"] = "无损",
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

    public static string FormatQualityLabel(string quality, double? bitrate = null)
    {
        var name = QualityNames.TryGetValue(quality, out var label) ? label : quality;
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
}
