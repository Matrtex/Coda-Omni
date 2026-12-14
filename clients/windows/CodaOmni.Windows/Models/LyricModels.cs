// Windows 原生多格式歌词解析与逐字/逐行游标定位（与 core/ 行为基线保持一致）。

using System.Text.RegularExpressions;

namespace CodaOmni.Windows.Models;

public sealed class LyricWordSpan
{
    public string Text { get; set; } = string.Empty;
    public long StartMs { get; set; }
    public long EndMs { get; set; }
}

public sealed class LyricLineItem
{
    public long StartMs { get; set; }
    public long EndMs { get; set; }
    public string Text { get; set; } = string.Empty;
    public string? Translation { get; set; }
    public List<LyricWordSpan> Words { get; set; } = new();
}

public static partial class LyricParser
{
    [GeneratedRegex(@"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]")]
    private static partial Regex LrcTimeRegex();

    [GeneratedRegex(@"^\s*(作词|作曲|编曲|制作人|混音|母带|出品|版权|Lyrics|Composed)\s*[:：]", RegexOptions.IgnoreCase)]
    private static partial Regex MetadataLineRegex();

    public static List<LyricLineItem> ParseLrc(string rawLrc, string? translationLrc = null, bool filterMetadata = true)
    {
        var lines = ParseRawLrcLines(rawLrc);
        if (!string.IsNullOrWhiteSpace(translationLrc))
        {
            var transLines = ParseRawLrcLines(translationLrc);
            foreach (var line in lines)
            {
                var best = transLines
                    .OrderBy(t => Math.Abs(t.StartMs - line.StartMs))
                    .FirstOrDefault(t => Math.Abs(t.StartMs - line.StartMs) <= 350);
                if (best is not null && !string.IsNullOrWhiteSpace(best.Text) && best.Text != "//")
                {
                    line.Translation = best.Text;
                }
            }
        }

        if (filterMetadata && lines.Count > 3)
        {
            var start = 0;
            while (start < Math.Min(lines.Count - 1, 8) && MetadataLineRegex().IsMatch(lines[start].Text))
            {
                start++;
            }
            lines = lines.Skip(start).ToList();
        }

        return lines;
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
