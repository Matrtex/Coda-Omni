// Windows 原生端时长与音质展示格式化辅助：统一试听标志 > 可识别实际档 > 可识别回执档 > 有效目录标签优先级。

namespace CodaOmni.Windows.Models;

public static class FormatHelpers
{
    private static readonly Dictionary<string, string> QualityNames = new(StringComparer.OrdinalIgnoreCase)
    {
        ["standard"] = "标准",
        ["128k"] = "标准",
        ["low"] = "标准",
        ["higher"] = "较高",
        ["192k"] = "较高",
        ["medium"] = "较高",
        ["aac-256"] = "高质量",
        ["aac256"] = "高质量",
        ["aac_256"] = "高质量",
        ["exhigh"] = "极高",
        ["high"] = "极高",
        ["320k"] = "极高",
        ["hq"] = "极高",
        ["alac"] = "无损",
        ["lossless"] = "无损",
        ["sq"] = "无损",
        ["flac"] = "无损",
        ["trial"] = "试听",
        ["preview"] = "试听",
        ["hires"] = "Hi-Res",
        ["hr"] = "Hi-Res",
        ["hi-res"] = "Hi-Res",
        ["hi_res"] = "Hi-Res",
        ["flac24bit"] = "Hi-Res",
        ["jyeffect"] = "高清臻音",
        ["effect"] = "高清臻音",
        ["surround"] = "高清臻音",
        ["sky"] = "全景声",
        ["atmos"] = "全景声",
        ["dolby"] = "全景声",
        ["spatial"] = "全景声",
        ["immersive"] = "全景声",
        ["jymaster"] = "母带",
        ["master"] = "母带"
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

    private static string? FormatBitrateSuffix(double? bitrate)
    {
        if (bitrate is not > 0) return null;
        var kbps = bitrate.Value > 10000 ? bitrate.Value / 1000.0 : bitrate.Value;
        var rounded = Math.Round(kbps, 1);
        var numText = Math.Abs(rounded - Math.Truncate(rounded)) < 0.01
            ? ((int)rounded).ToString()
            : rounded.ToString("F1");
        return $"{numText} kbps";
    }

    private static bool IsAsciiPlaceholder(string? id, string label) =>
        !string.IsNullOrWhiteSpace(id)
        && string.Equals(label, id.Trim(), StringComparison.OrdinalIgnoreCase)
        && label.All(c => c < 128);

    private static bool IsTrialCatalogLabel(string label) =>
        label.Contains("试听", StringComparison.Ordinal)
        || label.Contains("trial", StringComparison.OrdinalIgnoreCase)
        || label.Contains("preview", StringComparison.OrdinalIgnoreCase);

    private static string? ValidCatalogLabel(string? id, string? rawLabel)
    {
        var label = rawLabel?.Trim() ?? string.Empty;
        if (string.IsNullOrEmpty(label) || IsAsciiPlaceholder(id, label) || IsTrialCatalogLabel(label))
            return null;
        return TryGetKnownQualityName(label) ?? label;
    }

    public static string FormatCatalogOptionLabel(string id, string? rawLabel)
    {
        var label = rawLabel?.Trim() ?? string.Empty;
        if (!string.IsNullOrEmpty(label) && !IsAsciiPlaceholder(id, label))
        {
            return TryGetKnownQualityName(label) ?? label;
        }
        return FormatQualityLabel(id);
    }

    public static string FormatQualityLabel(string quality, double? bitrate = null)
    {
        var key = quality.Trim();
        var name = TryGetKnownQualityName(key)
            ?? (key.Any(c => c >= 128) ? key : "未知音质");
        var suffix = FormatBitrateSuffix(bitrate);
        return suffix is not null ? $"{name} · {suffix}" : name;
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

        var suffix = FormatBitrateSuffix(bitrate);
        string WithBitrate(string name) => suffix is not null ? $"{name} · {suffix}" : name;

        var actual = actualQualityId?.Trim() ?? string.Empty;
        if (TryGetKnownQualityName(actual) is { } knownActual)
        {
            return WithBitrate(knownActual);
        }

        var logical = qualityId?.Trim() ?? string.Empty;
        if (TryGetKnownQualityName(logical) is { } knownLogical)
        {
            return WithBitrate(knownLogical);
        }

        if (!string.IsNullOrEmpty(actual))
        {
            var actualOption = qualities?.FirstOrDefault(x => string.Equals(x.Id, actual, StringComparison.OrdinalIgnoreCase));
            if (ValidCatalogLabel(actual, actualOption?.Label) is { } actualLabel)
            {
                return WithBitrate(actualLabel);
            }
        }

        if (!string.IsNullOrEmpty(logical))
        {
            var matchedOption = qualities?.FirstOrDefault(x => string.Equals(x.Id, logical, StringComparison.OrdinalIgnoreCase));
            if (ValidCatalogLabel(logical, matchedOption?.Label) is { } logicalLabel)
            {
                return WithBitrate(logicalLabel);
            }
            if (logical.Any(c => c >= 128))
            {
                return WithBitrate(logical);
            }
        }

        if (qualities is { Count: 1 } && ValidCatalogLabel(qualities[0].Id, qualities[0].Label) is { } singleLabel)
        {
            return WithBitrate(singleLabel);
        }
        return "未知音质";
    }
}
