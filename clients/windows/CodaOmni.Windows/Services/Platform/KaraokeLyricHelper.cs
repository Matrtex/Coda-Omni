// Apple Music 风格逐字/逐行进度同步歌词变色辅助器：支持 YRC/TTML 毫秒级逐字同步、16 阶零 GC 平滑羽化与纯 LRC 智能演唱时长估算。

using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public static class KaraokeLyricHelper
{
    private const int RampSteps = 16;
    private static readonly SolidColorBrush[] DarkRamp = BuildRamp(0xFF, 0xFF, 0xFF, 0x68, 0xFF);
    // 浅色背景采用柔和克制的 Apple 灰阶（#3A3A3C），消除刺眼纯黑并提供高级阅读对比度
    private static readonly SolidColorBrush[] LightRamp = BuildRamp(0x3A, 0x3A, 0x3C, 0x4E, 0xDC);

    private static readonly DependencyProperty RunCacheProperty = DependencyProperty.RegisterAttached(
        "RunCache", typeof(KaraokeRunCache), typeof(KaraokeLyricHelper),
        new PropertyMetadata(null));

    private static readonly DependencyProperty VisibilityHookedProperty = DependencyProperty.RegisterAttached(
        "VisibilityHooked", typeof(bool), typeof(KaraokeLyricHelper),
        new PropertyMetadata(false));

    private sealed class KaraokeRunCache
    {
        public string Text = string.Empty;
        public Run[] Runs = Array.Empty<Run>();
        public bool IsKaraokePainted;
        public int LastQuantizedCursor = int.MinValue;
        public bool LastIsLight;
    }

    public static readonly DependencyProperty LineProperty = DependencyProperty.RegisterAttached(
        "Line", typeof(LyricLineItem), typeof(KaraokeLyricHelper),
        new PropertyMetadata(null, OnVisualPropChanged));

    public static readonly DependencyProperty IsActiveProperty = DependencyProperty.RegisterAttached(
        "IsActive", typeof(bool), typeof(KaraokeLyricHelper),
        new PropertyMetadata(false, OnVisualPropChanged));

    public static readonly DependencyProperty ProgressProperty = DependencyProperty.RegisterAttached(
        "Progress", typeof(double), typeof(KaraokeLyricHelper),
        new PropertyMetadata(0.0, OnVisualPropChanged));

    public static readonly DependencyProperty PositionMsProperty = DependencyProperty.RegisterAttached(
        "PositionMs", typeof(long), typeof(KaraokeLyricHelper),
        new PropertyMetadata(0L, OnVisualPropChanged));

    public static readonly DependencyProperty OffsetMsProperty = DependencyProperty.RegisterAttached(
        "OffsetMs", typeof(long), typeof(KaraokeLyricHelper),
        new PropertyMetadata(0L, OnVisualPropChanged));

    public static readonly DependencyProperty IsLightBackdropProperty = DependencyProperty.RegisterAttached(
        "IsLightBackdrop", typeof(bool), typeof(KaraokeLyricHelper),
        new PropertyMetadata(false, OnVisualPropChanged));

    public static readonly DependencyProperty IsManualBrowsingProperty = DependencyProperty.RegisterAttached(
        "IsManualBrowsing", typeof(bool), typeof(KaraokeLyricHelper),
        new PropertyMetadata(false, OnVisualPropChanged));

    public static LyricLineItem? GetLine(DependencyObject d) => (LyricLineItem?)d.GetValue(LineProperty);
    public static void SetLine(DependencyObject d, LyricLineItem? v) => d.SetValue(LineProperty, v);

    public static bool GetIsActive(DependencyObject d) => (bool)d.GetValue(IsActiveProperty);
    public static void SetIsActive(DependencyObject d, bool v) => d.SetValue(IsActiveProperty, v);

    public static double GetProgress(DependencyObject d) => (double)d.GetValue(ProgressProperty);
    public static void SetProgress(DependencyObject d, double v) => d.SetValue(ProgressProperty, v);

    public static long GetPositionMs(DependencyObject d) => (long)d.GetValue(PositionMsProperty);
    public static void SetPositionMs(DependencyObject d, long v) => d.SetValue(PositionMsProperty, v);

    public static long GetOffsetMs(DependencyObject d) => (long)d.GetValue(OffsetMsProperty);
    public static void SetOffsetMs(DependencyObject d, long v) => d.SetValue(OffsetMsProperty, v);

    public static bool GetIsLightBackdrop(DependencyObject d) => (bool)d.GetValue(IsLightBackdropProperty);
    public static void SetIsLightBackdrop(DependencyObject d, bool v) => d.SetValue(IsLightBackdropProperty, v);

    public static bool GetIsManualBrowsing(DependencyObject d) => (bool)d.GetValue(IsManualBrowsingProperty);
    public static void SetIsManualBrowsing(DependencyObject d, bool v) => d.SetValue(IsManualBrowsingProperty, v);

    private static void OnVisualPropChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not TextBlock tb) return;
        EnsureVisibilityHook(tb);
        if (!tb.IsVisible)
        {
            if (e.Property == LineProperty)
            {
                var nextText = GetLine(tb)?.Text ?? string.Empty;
                ReleaseRunsToPlainText(tb, nextText);
            }
            return;
        }
        var isActive = GetIsActive(tb);
        if (!isActive
            && e.Property != LineProperty
            && e.Property != IsActiveProperty
            && e.Property != IsLightBackdropProperty
            && e.Property != IsManualBrowsingProperty)
        {
            return;
        }
        RenderKaraoke(tb);
    }

    private static void EnsureVisibilityHook(TextBlock tb)
    {
        if ((bool)tb.GetValue(VisibilityHookedProperty)) return;
        tb.SetValue(VisibilityHookedProperty, true);
        tb.IsVisibleChanged += OnTextBlockIsVisibleChanged;
    }

    private static void OnTextBlockIsVisibleChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (sender is not TextBlock tb) return;
        if (tb.IsVisible)
        {
            RenderKaraoke(tb);
        }
        else
        {
            ReleaseRunsToPlainText(tb, GetLine(tb)?.Text ?? string.Empty);
        }
    }

    private static void ReleaseRunsToPlainText(TextBlock tb, string text)
    {
        if (tb.GetValue(RunCacheProperty) is not null)
        {
            tb.SetValue(RunCacheProperty, null);
            tb.Inlines.Clear();
        }
        if (!string.Equals(tb.Text, text, StringComparison.Ordinal))
        {
            tb.Text = text;
        }
    }

    /// 统一计算某行在当前时刻的真实归一化演唱进度（0..1），优先严格使用逐字时间轴，纯 LRC 时自动剔除长间奏失真。
    public static double ComputeEffectiveLineProgress(
        LyricLineItem line,
        long positionMs,
        long offsetMs,
        long? nextLineStartMs = null,
        long durationMs = 0)
    {
        var fullText = line.Text ?? string.Empty;
        var totalElements = new StringInfo(fullText).LengthInTextElements;
        if (totalElements <= 0) return 0.0;

        var adjusted = positionMs + offsetMs;
        if (adjusted <= line.StartMs) return 0.0;

        if (line.Words is { Count: > 0 })
        {
            var cursor = ComputeSungCharPosition(line, 0.0, positionMs, offsetMs);
            return Math.Clamp(cursor / totalElements, 0.0, 1.0);
        }

        // 纯逐行 LRC 无逐字时间轴：用字数估算合理演唱时长上限，防止 8~15s 间奏把本句推进拖慢成假滞后
        var rawEnd = line.EndMs > line.StartMs
            ? line.EndMs
            : (nextLineStartMs.HasValue && nextLineStartMs.Value > line.StartMs
                ? nextLineStartMs.Value
                : Math.Max(line.StartMs + 4200, durationMs));
        var rawSpan = Math.Max(300L, rawEnd - line.StartMs);
        var estimatedVocalSpan = Math.Clamp(totalElements * 340L, 1200L, 6200L);
        var effectiveSpan = Math.Min(rawSpan, estimatedVocalSpan);
        return Math.Clamp((adjusted - line.StartMs) / (double)effectiveSpan, 0.0, 1.0);
    }

    /// 供测试与视图调用，计算当前演唱行已唱字符浮点游标（支持逐字 YRC/KRC/TTML 与常规逐行 LRC）。
    public static double ComputeSungCharPosition(LyricLineItem line, double fallbackProgress, long positionMs, long offsetMs)
    {
        var fullText = line.Text ?? string.Empty;
        var totalElements = new StringInfo(fullText).LengthInTextElements;
        if (totalElements <= 0) return 0.0;

        if (line.Words is { Count: > 0 })
        {
            var adjusted = positionMs + offsetMs;
            double charCursor = 0.0;
            foreach (var w in line.Words)
            {
                var wLen = new StringInfo(w.Text ?? string.Empty).LengthInTextElements;
                if (wLen <= 0) continue;
                if (adjusted >= w.EndMs)
                {
                    charCursor += wLen;
                }
                else if (adjusted > w.StartMs)
                {
                    var span = Math.Max(1.0, w.EndMs - w.StartMs);
                    var ratio = Math.Clamp((adjusted - w.StartMs) / span, 0.0, 1.0);
                    charCursor += wLen * ratio;
                    break;
                }
                else
                {
                    break;
                }
            }
            return Math.Clamp(charCursor, 0.0, totalElements);
        }

        return Math.Clamp(fallbackProgress, 0.0, 1.0) * totalElements;
    }

    /// 严格单调递增的逐字软边亮度函数：随着游标推进，任意字符的亮度绝不会在切字边界回落闪烁。
    public static double ComputeCharIllumination(int charIndex, double cursor, int totalChars)
    {
        if (totalChars <= 0 || cursor <= 0.005) return 0.0;
        if (cursor >= totalChars) return 1.0;
        if (charIndex <= 0) return Math.Clamp(cursor, 0.0, 1.0);
        const double leadFeather = 0.35;
        return Math.Clamp((cursor - (charIndex - leadFeather)) / (1.0 + leadFeather), 0.0, 1.0);
    }

    private static void RenderKaraoke(TextBlock tb)
    {
        var line = GetLine(tb);
        if (line is null)
        {
            tb.SetValue(RunCacheProperty, null);
            tb.Inlines.Clear();
            return;
        }

        var text = line.Text ?? string.Empty;
        var isActive = GetIsActive(tb);
        var manual = GetIsManualBrowsing(tb);
        var light = GetIsLightBackdrop(tb);

        if (string.IsNullOrEmpty(text))
        {
            tb.SetValue(RunCacheProperty, null);
            tb.Inlines.Clear();
            tb.Text = string.Empty;
            return;
        }

        // 稳态逐字 Run 复用缓存：仅在歌词文本变更时构建一次 Run 数组，播放推进全程严禁 Inlines.Clear()，
        // 只原地替换变更字符的 Foreground 画刷（仅触发 AffectsRender），彻底杜绝 ClearType 亚像素重排与字体闪烁。
        var cache = EnsureRunCache(tb, text);

        var posMs = GetPositionMs(tb);
        var offsetMs = GetOffsetMs(tb);
        var cursor = ComputeSungCharPosition(line, GetProgress(tb), posMs, offsetMs);
        // 前奏尚未进入首句或刚踩在起点（游标近零）时保持实心聚焦色，避免从亮白骤降到暗色首阶。
        var isPreLineIntro = (posMs + offsetMs) < line.StartMs
            || (cursor <= 0.005 && (posMs + offsetMs - line.StartMs) <= 200);

        // 非激活行、手动滚动浏览态或前奏等待态：还原各 Run 继承 TextBlock.Foreground，零 Inlines 重建闪动
        if (!isActive || manual || isPreLineIntro)
        {
            if (cache.IsKaraokePainted)
            {
                for (var i = 0; i < cache.Runs.Length; i++)
                {
                    cache.Runs[i].ClearValue(TextElement.ForegroundProperty);
                }
                cache.IsKaraokePainted = false;
                cache.LastQuantizedCursor = int.MinValue;
            }
            return;
        }

        var count = cache.Runs.Length;
        if (count == 0) return;

        var ramp = light ? LightRamp : DarkRamp;

        var quantizedCursor = Math.Clamp((int)Math.Round(cursor * RampSteps), 0, count * RampSteps);
        if (cache.IsKaraokePainted
            && cache.LastQuantizedCursor == quantizedCursor
            && cache.LastIsLight == light)
        {
            return;
        }

        for (var i = 0; i < count; i++)
        {
            var t = ComputeCharIllumination(i, cursor, count);
            var idx = Math.Clamp((int)Math.Round(t * (RampSteps - 1)), 0, RampSteps - 1);
            var target = ramp[idx];
            var run = cache.Runs[i];
            if (!ReferenceEquals(run.Foreground, target))
            {
                run.Foreground = target;
            }
        }

        cache.IsKaraokePainted = true;
        cache.LastQuantizedCursor = quantizedCursor;
        cache.LastIsLight = light;
    }

    private static KaraokeRunCache EnsureRunCache(TextBlock tb, string text)
    {
        if (tb.GetValue(RunCacheProperty) is KaraokeRunCache existing
            && string.Equals(existing.Text, text, StringComparison.Ordinal)
            && tb.Inlines.Count == existing.Runs.Length)
        {
            return existing;
        }

        var elements = SplitTextElements(text);
        var runs = new Run[elements.Count];
        tb.Inlines.Clear();
        for (var i = 0; i < elements.Count; i++)
        {
            var run = new Run(elements[i]);
            runs[i] = run;
            tb.Inlines.Add(run);
        }

        var created = new KaraokeRunCache
        {
            Text = text,
            Runs = runs,
            IsKaraokePainted = false,
        };
        tb.SetValue(RunCacheProperty, created);
        return created;
    }

    private static List<string> SplitTextElements(string text)
    {
        var list = new List<string>(text.Length);
        var enumerator = StringInfo.GetTextElementEnumerator(text);
        while (enumerator.MoveNext())
        {
            list.Add(enumerator.GetTextElement());
        }
        return list;
    }

    private static SolidColorBrush[] BuildRamp(byte r, byte g, byte b, byte minAlpha, byte maxAlpha)
    {
        var arr = new SolidColorBrush[RampSteps];
        for (var i = 0; i < RampSteps; i++)
        {
            var t = i / (double)(RampSteps - 1);
            var a = (byte)Math.Round(minAlpha + (maxAlpha - minAlpha) * t);
            var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
            brush.Freeze();
            arr[i] = brush;
        }
        return arr;
    }
}
