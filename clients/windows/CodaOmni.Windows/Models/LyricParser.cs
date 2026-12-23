// Windows 原生多格式歌词解析器：支持 YRC、AMLL TTML（XML DOM 抗嵌套）、KRC、LRCX 与标准 LRC 空时间戳截断。

using System.Globalization;
using System.IO;
using System.Net;
using System.Text;
using System.Text.RegularExpressions;
using System.Xml;
using System.Xml.Linq;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Models;

public static partial class LyricParser
{
    private const string TtmNamespace = "http://www.w3.org/ns/ttml#metadata";

    [GeneratedRegex(@"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]")]
    private static partial Regex LrcTimeRegex();

    [GeneratedRegex(@"^\[(\d+),(\d+)\](.*)$")]
    private static partial Regex YrcLineRegex();

    // 使用正向前瞻精确切分每个 (start,dur,flag) 逐字块，允许词文本中正常包含括号（如「(合)」）
    [GeneratedRegex(@"\((\d+),(\d+),\d+\)(.*?)(?=\(\d+,\d+,\d+\)|$)")]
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
            MergeAuxLines(lines, ParseAuxLines(translationLrc), isTranslation: true);
        }
        if (!string.IsNullOrWhiteSpace(romanizationLrc))
        {
            MergeAuxLines(lines, ParseAuxLines(romanizationLrc), isTranslation: false);
        }

        if (filterMetadata && lines.Count > 3)
        {
            var start = 0;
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
            var startMs = long.Parse(lm.Groups[1].Value, CultureInfo.InvariantCulture);
            var durationMs = long.Parse(lm.Groups[2].Value, CultureInfo.InvariantCulture);
            var words = new List<LyricWordSpan>();
            foreach (Match wm in KrcWordRegex().Matches(lm.Groups[3].Value))
            {
                var off = long.Parse(wm.Groups[1].Value, CultureInfo.InvariantCulture);
                var wd = long.Parse(wm.Groups[2].Value, CultureInfo.InvariantCulture);
                var wt = wm.Groups[3].Value;
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = startMs + off, EndMs = startMs + off + Math.Max(wd, 1) });
                }
            }
            var text = NormalizeTrimmedWords(words);
            if (string.IsNullOrEmpty(text)) continue;
            var endMs = Math.Max(startMs + Math.Max(durationMs, 1), words[^1].EndMs);
            lines.Add(new LyricLineItem { StartMs = startMs, EndMs = endMs, Text = text, Words = words });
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
                var off = long.Parse(wm.Groups[2].Value, CultureInfo.InvariantCulture);
                var wd = long.Parse(wm.Groups[3].Value, CultureInfo.InvariantCulture);
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = startMs + off, EndMs = startMs + off + Math.Max(wd, 1) });
                }
            }
            var text = NormalizeTrimmedWords(words);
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

            var startMs = long.Parse(lm.Groups[1].Value, CultureInfo.InvariantCulture);
            var durationMs = long.Parse(lm.Groups[2].Value, CultureInfo.InvariantCulture);
            var body = lm.Groups[3].Value;
            var words = new List<LyricWordSpan>();

            foreach (Match wm in YrcWordRegex().Matches(body))
            {
                var ws = long.Parse(wm.Groups[1].Value, CultureInfo.InvariantCulture);
                var wd = long.Parse(wm.Groups[2].Value, CultureInfo.InvariantCulture);
                var wt = wm.Groups[3].Value;
                if (!string.IsNullOrEmpty(wt))
                {
                    words.Add(new LyricWordSpan { Text = wt, StartMs = ws, EndMs = ws + Math.Max(wd, 1) });
                }
            }

            var text = NormalizeTrimmedWords(words);
            if (string.IsNullOrEmpty(text)) continue;
            var wordEnd = words.Count > 0 ? words[^1].EndMs : startMs + durationMs;
            var endMs = Math.Max(startMs + Math.Max(durationMs, 1), wordEnd);

            lines.Add(new LyricLineItem
            {
                StartMs = startMs,
                EndMs = endMs,
                Text = text,
                Words = words
            });
        }
        lines.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        return lines;
    }

    public static List<LyricLineItem> ParseTtml(string xmlText)
    {
        var domLines = TryParseTtmlDom(xmlText);
        if (domLines.Count > 0) return domLines;
        return ParseTtmlRegexFallback(xmlText);
    }

    /// 优先使用严格 XML DOM 解析 TTML：精准跳过嵌套 x-bg 和声节点，并保留 span 之间的英文/中日词间空格。
    private static List<LyricLineItem> TryParseTtmlDom(string xmlText)
    {
        var lines = new List<LyricLineItem>();
        try
        {
            var nt = new NameTable();
            var nsMgr = new XmlNamespaceManager(nt);
            nsMgr.AddNamespace("ttm", TtmNamespace);
            nsMgr.AddNamespace("itunes", "http://music.apple.com/lyric-ttml-internal");
            nsMgr.AddNamespace("amll", "http://www.example.com/ns/amll");
            var ctx = new XmlParserContext(nt, nsMgr, null, XmlSpace.Preserve);
            var settings = new XmlReaderSettings
            {
                DtdProcessing = DtdProcessing.Prohibit,
                XmlResolver = null,
                IgnoreComments = true
            };
            using var reader = XmlReader.Create(new StringReader(xmlText), settings, ctx);
            var doc = XDocument.Load(reader, LoadOptions.PreserveWhitespace);

            foreach (var p in doc.Descendants().Where(el => el.Name.LocalName.Equals("p", StringComparison.OrdinalIgnoreCase)))
            {
                var beginRaw = GetAttrLocal(p, "begin");
                if (string.IsNullOrEmpty(beginRaw)) continue;

                var startMs = ParseTimestampToMs(beginRaw);
                var endRaw = GetAttrLocal(p, "end");
                var endMs = string.IsNullOrEmpty(endRaw) ? startMs + 4000 : ParseTimestampToMs(endRaw);
                var isSecondary = (GetAttrLocal(p, "agent") ?? string.Empty).Contains("v2", StringComparison.OrdinalIgnoreCase);

                var words = new List<LyricWordSpan>();
                var plainBuilder = new StringBuilder();
                string? translation = null;
                string? romanization = null;

                foreach (var node in p.Nodes())
                {
                    if (node is XText txt)
                    {
                        var val = txt.Value;
                        if (string.IsNullOrEmpty(val)) continue;
                        // 保留 span 之间的单空格，同时过滤 XML 格式化缩进换行
                        var cleaned = val.Replace('\r', ' ').Replace('\n', ' ').Replace('\t', ' ');
                        if (string.IsNullOrWhiteSpace(cleaned))
                        {
                            if (words.Count > 0 && !words[^1].Text.EndsWith(' '))
                            {
                                words[^1].Text += " ";
                            }
                            if (plainBuilder.Length > 0 && plainBuilder[^1] != ' ')
                            {
                                plainBuilder.Append(' ');
                            }
                        }
                        else
                        {
                            plainBuilder.Append(cleaned);
                        }
                        continue;
                    }
                    if (node is not XElement el || !el.Name.LocalName.Equals("span", StringComparison.OrdinalIgnoreCase)) continue;

                    var role = GetAttrLocal(el, "role");
                    if (string.Equals(role, "x-translation", StringComparison.OrdinalIgnoreCase))
                    {
                        var clean = el.Value.Trim();
                        if (!string.IsNullOrEmpty(clean)) translation = translation is null ? clean : $"{translation} {clean}";
                        continue;
                    }
                    if (string.Equals(role, "x-roman", StringComparison.OrdinalIgnoreCase))
                    {
                        var clean = el.Value.Trim();
                        if (!string.IsNullOrEmpty(clean)) romanization = romanization is null ? clean : $"{romanization} {clean}";
                        continue;
                    }
                    if (string.Equals(role, "x-bg", StringComparison.OrdinalIgnoreCase)) continue;

                    var wb = GetAttrLocal(el, "begin");
                    var content = el.Value;
                    if (!string.IsNullOrEmpty(wb) && !string.IsNullOrEmpty(content))
                    {
                        var ws = ParseTimestampToMs(wb);
                        var weRaw = GetAttrLocal(el, "end");
                        var we = string.IsNullOrEmpty(weRaw) ? ws + 200 : ParseTimestampToMs(weRaw);
                        words.Add(new LyricWordSpan { Text = content, StartMs = ws, EndMs = Math.Max(we, ws + 1) });
                    }
                    else if (!string.IsNullOrEmpty(content))
                    {
                        plainBuilder.Append(content);
                    }
                }

                var plain = words.Count > 0
                    ? NormalizeTrimmedWords(words)
                    : Regex.Replace(plainBuilder.ToString(), @"\s+", " ").Trim();
                if (string.IsNullOrEmpty(plain)) continue;

                var computedEnd = words.Count > 0 ? Math.Max(endMs, words[^1].EndMs) : Math.Max(endMs, startMs + 100);
                lines.Add(new LyricLineItem
                {
                    StartMs = startMs,
                    EndMs = computedEnd,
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
        catch
        {
            return new List<LyricLineItem>();
        }
    }

    private static List<LyricLineItem> ParseTtmlRegexFallback(string xmlText)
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
                ? NormalizeTrimmedWords(words)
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

    /// 同步修剪逐字列表首尾空白，保证 Words 拼接结果与 Line.Text 字符长度 100% 对齐，杜绝逐字游标偏移。
    private static string NormalizeTrimmedWords(List<LyricWordSpan> words)
    {
        while (words.Count > 0 && string.IsNullOrWhiteSpace(words[0].Text))
        {
            words.RemoveAt(0);
        }
        while (words.Count > 0 && string.IsNullOrWhiteSpace(words[^1].Text))
        {
            words.RemoveAt(words.Count - 1);
        }
        if (words.Count == 0) return string.Empty;

        words[0].Text = words[0].Text.TrimStart();
        words[^1].Text = words[^1].Text.TrimEnd();
        return string.Concat(words.Select(w => w.Text));
    }

    private static string? GetAttrLocal(XElement el, string localName) =>
        el.Attributes().FirstOrDefault(a => a.Name.LocalName.Equals(localName, StringComparison.OrdinalIgnoreCase))?.Value;

    private static long ParseTimestampToMs(string raw)
    {
        var s = raw.Trim();
        if (s.EndsWith("ms", StringComparison.OrdinalIgnoreCase))
            return long.TryParse(s[..^2], NumberStyles.Integer, CultureInfo.InvariantCulture, out var ms) ? ms : 0;
        if (s.EndsWith('s') || s.EndsWith('S'))
            return double.TryParse(s[..^1], NumberStyles.Float, CultureInfo.InvariantCulture, out var secOnly) ? (long)Math.Round(secOnly * 1000) : 0;

        var parts = s.Split(':');
        if (parts.Length == 3)
        {
            double.TryParse(parts[0], NumberStyles.Float, CultureInfo.InvariantCulture, out var h);
            double.TryParse(parts[1], NumberStyles.Float, CultureInfo.InvariantCulture, out var m);
            double.TryParse(parts[2], NumberStyles.Float, CultureInfo.InvariantCulture, out var sec);
            return (long)Math.Round((h * 3600 + m * 60 + sec) * 1000);
        }
        if (parts.Length == 2)
        {
            double.TryParse(parts[0], NumberStyles.Float, CultureInfo.InvariantCulture, out var m);
            double.TryParse(parts[1], NumberStyles.Float, CultureInfo.InvariantCulture, out var sec);
            return (long)Math.Round((m * 60 + sec) * 1000);
        }
        return double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture, out var rawSec) ? (long)Math.Round(rawSec * 1000) : 0;
    }

    private static string? GetXmlAttr(string attrs, string name)
    {
        var m = Regex.Match(attrs, $@"(?:^|\s){Regex.Escape(name)}\s*=\s*""([^""]*)""", RegexOptions.IgnoreCase);
        return m.Success ? WebUtility.HtmlDecode(m.Groups[1].Value) : null;
    }

    private static List<LyricLineItem> ParseAuxLines(string raw)
    {
        var trimmed = raw.Trim();
        if (trimmed.Contains("](", StringComparison.Ordinal) && trimmed.Contains(','))
        {
            var yrc = ParseYrc(trimmed);
            if (yrc.Count > 0) return yrc;
        }
        return ParseRawLrcLines(trimmed);
    }

    private static void MergeAuxLines(List<LyricLineItem> lines, List<LyricLineItem> auxLines, bool isTranslation)
    {
        if (auxLines.Count == 0) return;
        // 主副时间轴均已排序，双指针向前匹配，距离相同时保留最先出现的行。
        var current = 0;
        var next = 1;
        foreach (var line in lines)
        {
            while (next < auxLines.Count)
            {
                if (auxLines[next].StartMs == auxLines[current].StartMs)
                {
                    next++;
                    continue;
                }
                if (Math.Abs(auxLines[next].StartMs - line.StartMs) >= Math.Abs(auxLines[current].StartMs - line.StartMs))
                    break;
                current = next++;
            }
            var best = auxLines[current];
            if (Math.Abs(best.StartMs - line.StartMs) > 650 || string.IsNullOrWhiteSpace(best.Text) || best.Text == "//")
                continue;
            if (isTranslation) line.Translation = best.Text;
            else line.Romanization = best.Text;
        }
    }

    private static List<LyricLineItem> ParseRawLrcLines(string text)
    {
        if (string.IsNullOrWhiteSpace(text)) return new List<LyricLineItem>();
        if (RustAudioSession.TryParseLrc(text) is { } parsed) return parsed;
        var timeline = new List<(long StartMs, string Content)>();

        foreach (var raw in text.Split('\n'))
        {
            var matches = LrcTimeRegex().Matches(raw);
            if (matches.Count == 0) continue;
            var content = LrcTimeRegex().Replace(raw, string.Empty).Trim();

            foreach (Match m in matches)
            {
                var min = int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture);
                var sec = int.Parse(m.Groups[2].Value, CultureInfo.InvariantCulture);
                var fracRaw = m.Groups[3].Success ? m.Groups[3].Value : "0";
                var fracMs = fracRaw.Length switch
                {
                    1 => int.Parse(fracRaw, CultureInfo.InvariantCulture) * 100,
                    2 => int.Parse(fracRaw, CultureInfo.InvariantCulture) * 10,
                    _ => int.Parse(fracRaw[..Math.Min(3, fracRaw.Length)], CultureInfo.InvariantCulture)
                };
                var startMs = min * 60_000L + sec * 1000L + fracMs;
                timeline.Add((startMs, content));
            }
        }

        timeline.Sort((a, b) => a.StartMs.CompareTo(b.StartMs));
        var result = new List<LyricLineItem>();
        for (var i = 0; i < timeline.Count; i++)
        {
            var (startMs, content) = timeline[i];
            if (string.IsNullOrEmpty(content)) continue;

            // 保留空时间戳屏障作为本句结束点，避免将句尾间奏错误计入歌词时长
            long endMs = startMs + 5000;
            for (var j = i + 1; j < timeline.Count; j++)
            {
                if (timeline[j].StartMs > startMs)
                {
                    endMs = Math.Max(startMs + 200, timeline[j].StartMs);
                    break;
                }
            }
            result.Add(new LyricLineItem { StartMs = startMs, EndMs = endMs, Text = content });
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
