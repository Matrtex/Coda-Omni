// Windows 原生歌词扩展解析器：提供 QRC 逐字解析、辅助轨自动探测与两阶段邻域双轨对齐。

using System.Globalization;
using System.Net;
using System.Text.RegularExpressions;

namespace CodaOmni.Windows.Models;

public static partial class LyricParser
{
    [GeneratedRegex(@"^\[[a-zA-Z]+:")]
    private static partial Regex LyricHeaderTagRegex();

    [GeneratedRegex(@"([\s\S]*?)\((\d+),(\d+)\)")]
    private static partial Regex QrcWordRegex();

    public static List<LyricLineItem> ParseQrc(string qrcText)
    {
        var candidates = new List<(long StartMs, long DurationMs, List<LyricWordSpan> Words, string FallbackText)>();
        var hasQrcWordToken = false;

        foreach (var rawLine in qrcText.Split('\n'))
        {
            var trimmed = rawLine.Trim();
            if (string.IsNullOrEmpty(trimmed) || trimmed.StartsWith('{') || LyricHeaderTagRegex().IsMatch(trimmed))
                continue;
            var lm = YrcLineRegex().Match(trimmed);
            if (!lm.Success) continue;

            var startMs = long.Parse(lm.Groups[1].Value, CultureInfo.InvariantCulture);
            var durationMs = long.Parse(lm.Groups[2].Value, CultureInfo.InvariantCulture);
            var body = lm.Groups[3].Value;
            var words = new List<LyricWordSpan>();

            foreach (Match wm in QrcWordRegex().Matches(body))
            {
                hasQrcWordToken = true;
                var wt = WebUtility.HtmlDecode(wm.Groups[1].Value);
                var ws = long.Parse(wm.Groups[2].Value, CultureInfo.InvariantCulture);
                var wd = long.Parse(wm.Groups[3].Value, CultureInfo.InvariantCulture);
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = ws, EndMs = ws + Math.Max(wd, 1) });
                }
            }

            var fallbackText = words.Count == 0 && !body.StartsWith('(') && !body.StartsWith('<')
                ? WebUtility.HtmlDecode(body).Trim()
                : string.Empty;
            candidates.Add((startMs, durationMs, words, fallbackText));
        }

        if (!hasQrcWordToken) return new List<LyricLineItem>();

        var lines = new List<LyricLineItem>();
        foreach (var item in candidates)
        {
            if (item.Words.Count > 0)
            {
                var text = NormalizeTrimmedWords(item.Words);
                if (string.IsNullOrEmpty(text)) continue;
                var endMs = Math.Max(item.StartMs + Math.Max(item.DurationMs, 1), item.Words[^1].EndMs);
                lines.Add(new LyricLineItem
                {
                    StartMs = item.StartMs,
                    EndMs = endMs,
                    Text = text,
                    Words = item.Words
                });
            }
            else if (!string.IsNullOrEmpty(item.FallbackText))
            {
                lines.Add(new LyricLineItem
                {
                    StartMs = item.StartMs,
                    EndMs = item.StartMs + Math.Max(item.DurationMs, 1),
                    Text = item.FallbackText
                });
            }
        }

        lines.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        return lines;
    }

    private static List<LyricLineItem> ParseAuxLines(string raw)
    {
        return ParseAutoDetect(raw);
    }

    /// 两阶段邻域约束双轨对齐：先毫秒精确消费匹配，再在相邻辅助行时间边界内按容差匹配最近未消费主行。
    private static void MergeAuxLines(
        List<LyricLineItem> lines,
        List<LyricLineItem> auxLines,
        bool isTranslation,
        long toleranceMs = 500)
    {
        if (auxLines.Count == 0 || lines.Count == 0) return;

        var validAux = auxLines
            .Where(a => !string.IsNullOrWhiteSpace(a.Text) && a.Text.Trim() != "//")
            .OrderBy(a => a.StartMs)
            .ToList();
        if (validAux.Count == 0) return;

        var usedMain = new bool[lines.Count];
        for (var i = 0; i < lines.Count; i++)
        {
            var existing = isTranslation ? lines[i].Translation : lines[i].Romanization;
            if (!string.IsNullOrEmpty(existing)) usedMain[i] = true;
        }
        var usedAux = new bool[validAux.Count];

        // 第一阶段：毫秒精确匹配并消费双方，杜绝译文被邻行重复复用
        for (var j = 0; j < validAux.Count; j++)
        {
            var aux = validAux[j];
            for (var i = 0; i < lines.Count; i++)
            {
                if (usedMain[i]) continue;
                if (lines[i].StartMs == aux.StartMs)
                {
                    if (isTranslation) lines[i].Translation = aux.Text;
                    else lines[i].Romanization = aux.Text;
                    usedMain[i] = true;
                    usedAux[j] = true;
                    break;
                }
                if (lines[i].StartMs > aux.StartMs) break;
            }
        }

        // 第二阶段：在相邻不同时间戳辅助行的边界内，就近匹配唯一未消费主行
        for (var j = 0; j < validAux.Count; j++)
        {
            if (usedAux[j]) continue;
            var aux = validAux[j];

            long prevBound = long.MinValue;
            for (var p = j - 1; p >= 0; p--)
            {
                if (validAux[p].StartMs < aux.StartMs)
                {
                    prevBound = validAux[p].StartMs + 1;
                    break;
                }
            }
            long nextBound = long.MaxValue;
            for (var n = j + 1; n < validAux.Count; n++)
            {
                if (validAux[n].StartMs > aux.StartMs)
                {
                    nextBound = validAux[n].StartMs - 1;
                    break;
                }
            }

            var lo = Math.Max(prevBound, aux.StartMs - toleranceMs);
            var hi = Math.Min(nextBound, aux.StartMs + toleranceMs);
            if (lo > hi) continue;

            var bestIdx = -1;
            var bestDiff = toleranceMs + 1;
            for (var i = 0; i < lines.Count; i++)
            {
                if (usedMain[i]) continue;
                var ms = lines[i].StartMs;
                if (ms < lo) continue;
                if (ms > hi) break;
                var diff = Math.Abs(ms - aux.StartMs);
                if (diff < bestDiff)
                {
                    bestDiff = diff;
                    bestIdx = i;
                }
            }

            if (bestIdx >= 0)
            {
                if (isTranslation) lines[bestIdx].Translation = aux.Text;
                else lines[bestIdx].Romanization = aux.Text;
                usedMain[bestIdx] = true;
                usedAux[j] = true;
            }
        }
    }
}
