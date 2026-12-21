// Windows 原生多格式歌词解析与逐字/逐行游标定位（含 Apple Music 景深聚焦状态与制作人员元数据自动过滤）。

using System.ComponentModel;
using System.Net;
using System.Runtime.CompilerServices;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Models;

public sealed class LyricWordSpan
{
    public string Text { get; set; } = string.Empty;
    public long StartMs { get; set; }
    public long EndMs { get; set; }
}

public sealed class LyricLineItem : INotifyPropertyChanged
{
    private static readonly SolidColorBrush ActiveLightInk = CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush InactiveLightInk = CreateFrozenBrush(0xE8, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush ActiveDarkInk = CreateFrozenBrush(0xF5, 0x14, 0x16, 0x20);
    private static readonly SolidColorBrush InactiveDarkInk = CreateFrozenBrush(0xD8, 0x1A, 0x1E, 0x2C);

    private bool _isActive;
    private double _lineOpacity = 0.36;
    private double _blurRadius = 3.2;
    private double _lineScale = 0.96;
    private double _lineFontSize = 24.0;
    private double _lineHeightValue = 32.0;
    private double _translationFontSize = 14.5;
    private FontWeight _lineWeight = FontWeights.SemiBold;
    private Brush _lineForeground = InactiveLightInk;

    public event PropertyChangedEventHandler? PropertyChanged;

    public long StartMs { get; set; }
    public long EndMs { get; set; }
    public string Text { get; set; } = string.Empty;
    public string? Translation { get; set; }
    public string? Romanization { get; set; }
    public bool IsSecondaryAgent { get; set; }
    public List<LyricWordSpan> Words { get; set; } = new();
    public Visibility TranslationVisibility =>
        string.IsNullOrWhiteSpace(Translation) ? Visibility.Collapsed : Visibility.Visible;

    public bool IsActive { get => _isActive; private set => SetField(ref _isActive, value); }
    public double LineOpacity { get => _lineOpacity; private set => SetField(ref _lineOpacity, value); }
    public double BlurRadius { get => _blurRadius; private set => SetField(ref _blurRadius, value); }
    public double LineScale { get => _lineScale; private set => SetField(ref _lineScale, value); }
    public double LineFontSize { get => _lineFontSize; private set => SetField(ref _lineFontSize, value); }
    public double LineHeightValue { get => _lineHeightValue; private set => SetField(ref _lineHeightValue, value); }
    public double TranslationFontSize { get => _translationFontSize; private set => SetField(ref _translationFontSize, value); }
    public FontWeight LineWeight { get => _lineWeight; private set => SetField(ref _lineWeight, value); }
    public Brush LineForeground { get => _lineForeground; private set => SetField(ref _lineForeground, value); }

    /// 按与当前演唱行的绝对距离对称更新景深效果：当前行更大更锐利突出，上下越往外越模糊、越淡入朦胧背景。
    public void ApplyFocusDistance(int distance, bool lightBackdrop)
    {
        var d = Math.Abs(distance);
        IsActive = d == 0;
        LineWeight = d == 0 ? FontWeights.Bold : FontWeights.SemiBold;
        LineForeground = lightBackdrop
            ? (d == 0 ? ActiveDarkInk : InactiveDarkInk)
            : (d == 0 ? ActiveLightInk : InactiveLightInk);
        LineFontSize = d switch
        {
            0 => 32.5,
            1 => 24.5,
            2 => 23.8,
            3 => 23.2,
            _ => 22.6
        };
        LineHeightValue = d switch
        {
            0 => 43.0,
            1 => 33.0,
            2 => 32.0,
            _ => 30.5
        };
        TranslationFontSize = d == 0 ? 16.5 : 14.0;
        LineOpacity = d switch
        {
            0 => 1.00,
            1 => 0.46,
            2 => 0.31,
            3 => 0.19,
            4 => 0.11,
            _ => 0.06
        };
        BlurRadius = d switch
        {
            0 => 0.0,
            1 => 2.1,
            2 => 4.4,
            3 => 6.8,
            4 => 9.2,
            _ => 11.4
        };
        LineScale = d switch
        {
            0 => 1.03,
            1 => 0.98,
            2 => 0.96,
            3 => 0.94,
            _ => 0.91
        };
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }

    private void SetField<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return;
        field = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}

public static partial class LyricParser
{
    [GeneratedRegex(@"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]")]
    private static partial Regex LrcTimeRegex();

    [GeneratedRegex(@"^\[(\d+),(\d+)\](.*)$")]
    private static partial Regex YrcLineRegex();

    [GeneratedRegex(@"\((\d+),(\d+),\d+\)([^(]*)")]
    private static partial Regex YrcWordRegex();

    [GeneratedRegex(@"<(\d+),(\d+),\d+>([^<]*)")]
    private static partial Regex KrcWordRegex();

    [GeneratedRegex(@"^\[(\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?)\](.*)$")]
    private static partial Regex LrcxLineRegex();

    [GeneratedRegex(@"([^<]+)<(\d+),(\d+)>")]
    private static partial Regex LrcxWordRegex();

    [GeneratedRegex(@"<p\b([^>]*)>([\s\S]*?)</p>", RegexOptions.IgnoreCase)]
    private static partial Regex TtmlPRegex();

    [GeneratedRegex(@"<span\b([^>]*)>([\s\S]*?)</span>", RegexOptions.IgnoreCase)]
    private static partial Regex TtmlSpanRegex();

    [GeneratedRegex(@"<[^>]+>")]
    private static partial Regex HtmlTagRegex();

    [GeneratedRegex(@"^\s*(作词|作曲|编曲|词|曲|制作人|制作|混音|母带|出品|版权|项目统筹|策划推广|营销执行|联合营销|统筹|策划|推广|营销|企划|监制|录音|和声|吉他|贝斯|鼓|弦乐|发行|演唱|原唱|OP|SP|Lyrics|Composed|Compose|Arranged|Arrangement|Producer|Mixing)(?:\s*[\(（][^\)\）]{1,24}[\)）])?\s*[:：]", RegexOptions.IgnoreCase)]
    private static partial Regex MetadataLineRegex();

    [GeneratedRegex(@"^[^:：]{1,42}\s*[-–—]\s*[^:：]{1,36}$")]
    private static partial Regex TitleCreditHeaderRegex();

    public static List<LyricLineItem> ParseLrc(
        string rawLrc,
        string? translationLrc = null,
        bool filterMetadata = true,
        string? romanizationLrc = null)
    {
        var lines = ParseAutoDetect(rawLrc);

        if (!string.IsNullOrWhiteSpace(translationLrc))
        {
            MergeAuxLines(lines, ParseRawLrcLines(translationLrc), isTranslation: true);
        }
        if (!string.IsNullOrWhiteSpace(romanizationLrc))
        {
            MergeAuxLines(lines, ParseRawLrcLines(romanizationLrc), isTranslation: false);
        }

        if (filterMetadata && lines.Count > 3)
        {
            var start = 0;
            // 若首行为「歌名 - 歌手」且紧随词曲制作人员信息，一并略过片头制作名单
            if (lines.Count > 2 && TitleCreditHeaderRegex().IsMatch(lines[0].Text.Trim()) && MetadataLineRegex().IsMatch(lines[1].Text))
            {
                start = 1;
            }
            while (start < Math.Min(lines.Count - 1, 18) && MetadataLineRegex().IsMatch(lines[start].Text))
            {
                start++;
            }
            lines = lines.Skip(start).ToList();
        }

        return lines;
    }

    public static List<LyricLineItem> ParseAutoDetect(string raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return new List<LyricLineItem>();
        var trimmed = raw.Trim();
        if (trimmed.Contains("<tt", StringComparison.OrdinalIgnoreCase) || trimmed.Contains("<p ", StringComparison.OrdinalIgnoreCase))
        {
            var ttml = ParseTtml(trimmed);
            if (ttml.Count > 0) return ttml;
        }
        if (trimmed.Contains("]<", StringComparison.Ordinal) && trimmed.Contains(','))
        {
            var krc = ParseKrc(trimmed);
            if (krc.Count > 0) return krc;
        }
        if (trimmed.Contains("](", StringComparison.Ordinal) && trimmed.Contains(','))
        {
            var yrc = ParseYrc(trimmed);
            if (yrc.Count > 0) return yrc;
        }
        if (trimmed.Contains('<') && trimmed.Contains('>') && trimmed.Contains(','))
        {
            var lrcx = ParseLrcx(trimmed);
            if (lrcx.Count > 0) return lrcx;
        }
        return ParseRawLrcLines(trimmed);
    }

    public static List<LyricLineItem> ParseKrc(string krcText)
    {
        var lines = new List<LyricLineItem>();
        foreach (var rawLine in krcText.Split('\n'))
        {
            var trimmed = rawLine.Trim();
            var lm = YrcLineRegex().Match(trimmed);
            if (!lm.Success) continue;
            var startMs = long.Parse(lm.Groups[1].Value);
            var durationMs = long.Parse(lm.Groups[2].Value);
            var words = new List<LyricWordSpan>();
            foreach (Match wm in KrcWordRegex().Matches(lm.Groups[3].Value))
            {
                var off = long.Parse(wm.Groups[1].Value);
                var wd = long.Parse(wm.Groups[2].Value);
                var wt = wm.Groups[3].Value;
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = startMs + off, EndMs = startMs + off + Math.Max(wd, 1) });
                }
            }
            var text = string.Concat(words.Select(w => w.Text)).Trim();
            if (string.IsNullOrEmpty(text)) continue;
            lines.Add(new LyricLineItem { StartMs = startMs, EndMs = startMs + Math.Max(durationMs, 1), Text = text, Words = words });
        }
        lines.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        return lines;
    }

    public static List<LyricLineItem> ParseLrcx(string lrcxText)
    {
        var lines = new List<LyricLineItem>();
        foreach (var rawLine in lrcxText.Split('\n'))
        {
            var lm = LrcxLineRegex().Match(rawLine.Trim());
            if (!lm.Success) continue;
            var startMs = ParseTimestampToMs(lm.Groups[1].Value);
            var words = new List<LyricWordSpan>();
            foreach (Match wm in LrcxWordRegex().Matches(lm.Groups[2].Value))
            {
                var wt = wm.Groups[1].Value;
                var off = long.Parse(wm.Groups[2].Value);
                var wd = long.Parse(wm.Groups[3].Value);
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = startMs + off, EndMs = startMs + off + Math.Max(wd, 1) });
                }
            }
            if (words.Count == 0) continue;
            var text = string.Concat(words.Select(w => w.Text)).Trim();
            if (string.IsNullOrEmpty(text)) continue;
            lines.Add(new LyricLineItem { StartMs = startMs, EndMs = words[^1].EndMs, Text = text, Words = words });
        }
        lines.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        return lines;
    }

    public static List<LyricLineItem> ParseYrc(string yrcText)
    {
        var lines = new List<LyricLineItem>();
        foreach (var rawLine in yrcText.Split('\n'))
        {
            var trimmed = rawLine.Trim();
            if (string.IsNullOrEmpty(trimmed) || trimmed.StartsWith('{')) continue;
            var lm = YrcLineRegex().Match(trimmed);
            if (!lm.Success) continue;

            var startMs = long.Parse(lm.Groups[1].Value);
            var durationMs = long.Parse(lm.Groups[2].Value);
            var body = lm.Groups[3].Value;
            var words = new List<LyricWordSpan>();

            foreach (Match wm in YrcWordRegex().Matches(body))
            {
                var ws = long.Parse(wm.Groups[1].Value);
                var wd = long.Parse(wm.Groups[2].Value);
                var wt = wm.Groups[3].Value;
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = ws, EndMs = ws + Math.Max(wd, 1) });
                }
            }

            var text = string.Concat(words.Select(w => w.Text)).Trim();
            if (string.IsNullOrEmpty(text)) continue;

            lines.Add(new LyricLineItem
            {
                StartMs = startMs,
                EndMs = startMs + Math.Max(durationMs, 1),
                Text = text,
                Words = words
            });
        }
        lines.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        return lines;
    }

    public static List<LyricLineItem> ParseTtml(string xmlText)
    {
        var lines = new List<LyricLineItem>();
        foreach (Match pm in TtmlPRegex().Matches(xmlText))
        {
            var pAttrs = pm.Groups[1].Value;
            var pInner = pm.Groups[2].Value;
            var beginRaw = GetXmlAttr(pAttrs, "begin");
            if (string.IsNullOrEmpty(beginRaw)) continue;

            var startMs = ParseTimestampToMs(beginRaw);
            var endRaw = GetXmlAttr(pAttrs, "end");
            var endMs = string.IsNullOrEmpty(endRaw) ? startMs + 4000 : ParseTimestampToMs(endRaw);
            var isSecondary = (GetXmlAttr(pAttrs, "ttm:agent") ?? string.Empty).Contains("v2", StringComparison.Ordinal);

            var words = new List<LyricWordSpan>();
            string? translation = null;
            string? romanization = null;

            foreach (Match sm in TtmlSpanRegex().Matches(pInner))
            {
                var sAttrs = sm.Groups[1].Value;
                var content = WebUtility.HtmlDecode(HtmlTagRegex().Replace(sm.Groups[2].Value, string.Empty));
                var role = GetXmlAttr(sAttrs, "ttm:role");

                if (role == "x-translation")
                {
                    var clean = content.Trim();
                    if (!string.IsNullOrEmpty(clean)) translation = translation is null ? clean : $"{translation} {clean}";
                    continue;
                }
                if (role == "x-roman")
                {
                    var clean = content.Trim();
                    if (!string.IsNullOrEmpty(clean)) romanization = romanization is null ? clean : $"{romanization} {clean}";
                    continue;
                }
                if (role == "x-bg") continue;

                var wb = GetXmlAttr(sAttrs, "begin");
                if (!string.IsNullOrEmpty(wb) && !string.IsNullOrEmpty(content))
                {
                    var ws = ParseTimestampToMs(wb);
                    var weRaw = GetXmlAttr(sAttrs, "end");
                    var we = string.IsNullOrEmpty(weRaw) ? ws + 200 : ParseTimestampToMs(weRaw);
                    words.Add(new LyricWordSpan { Text = content, StartMs = ws, EndMs = Math.Max(we, ws + 1) });
                }
            }

            var plain = words.Count > 0
                ? string.Concat(words.Select(w => w.Text)).Trim()
                : WebUtility.HtmlDecode(HtmlTagRegex().Replace(pInner, string.Empty)).Trim();
            if (string.IsNullOrEmpty(plain)) continue;

            lines.Add(new LyricLineItem
            {
                StartMs = startMs,
                EndMs = Math.Max(endMs, startMs + 100),
                Text = plain,
                Words = words,
                Translation = translation,
                Romanization = romanization,
                IsSecondaryAgent = isSecondary
            });
        }
        lines.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        return lines;
    }

    private static long ParseTimestampToMs(string raw)
    {
        var s = raw.Trim();
        if (s.EndsWith("ms", StringComparison.OrdinalIgnoreCase))
            return long.TryParse(s[..^2], out var ms) ? ms : 0;
        if (s.EndsWith('s') || s.EndsWith('S'))
            return double.TryParse(s[..^1], out var secOnly) ? (long)Math.Round(secOnly * 1000) : 0;

        var parts = s.Split(':');
        if (parts.Length == 3)
        {
            double.TryParse(parts[0], out var h);
            double.TryParse(parts[1], out var m);
            double.TryParse(parts[2], out var sec);
            return (long)Math.Round((h * 3600 + m * 60 + sec) * 1000);
        }
        if (parts.Length == 2)
        {
            double.TryParse(parts[0], out var m);
            double.TryParse(parts[1], out var sec);
            return (long)Math.Round((m * 60 + sec) * 1000);
        }
        return double.TryParse(s, out var rawSec) ? (long)Math.Round(rawSec * 1000) : 0;
    }

    private static string? GetXmlAttr(string attrs, string name)
    {
        var m = Regex.Match(attrs, $@"(?:^|\s){Regex.Escape(name)}\s*=\s*""([^""]*)""", RegexOptions.IgnoreCase);
        return m.Success ? WebUtility.HtmlDecode(m.Groups[1].Value) : null;
    }

    private static void MergeAuxLines(List<LyricLineItem> lines, List<LyricLineItem> auxLines, bool isTranslation)
    {
        foreach (var line in lines)
        {
            var best = auxLines
                .OrderBy(t => Math.Abs(t.StartMs - line.StartMs))
                .FirstOrDefault(t => Math.Abs(t.StartMs - line.StartMs) <= 350);
            if (best is null || string.IsNullOrWhiteSpace(best.Text) || best.Text == "//") continue;
            if (isTranslation) line.Translation = best.Text;
            else line.Romanization = best.Text;
        }
    }

    private static List<LyricLineItem> ParseRawLrcLines(string text)
    {
        var result = new List<LyricLineItem>();
        if (string.IsNullOrWhiteSpace(text)) return result;

        foreach (var raw in text.Split('\n'))
        {
            var matches = LrcTimeRegex().Matches(raw);
            if (matches.Count == 0) continue;
            var content = LrcTimeRegex().Replace(raw, string.Empty).Trim();
            if (string.IsNullOrEmpty(content)) continue;

            foreach (Match m in matches)
            {
                var min = int.Parse(m.Groups[1].Value);
                var sec = int.Parse(m.Groups[2].Value);
                var fracRaw = m.Groups[3].Success ? m.Groups[3].Value : "0";
                var fracMs = fracRaw.Length switch
                {
                    1 => int.Parse(fracRaw) * 100,
                    2 => int.Parse(fracRaw) * 10,
                    _ => int.Parse(fracRaw[..Math.Min(3, fracRaw.Length)])
                };
                var startMs = min * 60_000L + sec * 1000L + fracMs;
                result.Add(new LyricLineItem { StartMs = startMs, EndMs = startMs + 4000, Text = content });
            }
        }

        result.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        for (var i = 0; i < result.Count; i++)
        {
            result[i].EndMs = i + 1 < result.Count
                ? Math.Max(result[i].StartMs + 200, result[i + 1].StartMs)
                : result[i].StartMs + 5000;
        }
        return result;
    }

    public static int FindActiveLineIndex(IReadOnlyList<LyricLineItem> lines, long positionMs, long offsetMs = 0)
    {
        if (lines.Count == 0) return -1;
        var t = positionMs + offsetMs;
        if (t < lines[0].StartMs) return -1;

        var lo = 0;
        var hi = lines.Count - 1;
        var ans = 0;
        while (lo <= hi)
        {
            var mid = (lo + hi) >> 1;
            if (lines[mid].StartMs <= t)
            {
                ans = mid;
                lo = mid + 1;
            }
            else
            {
                hi = mid - 1;
            }
        }
        return ans;
    }
}
