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
    private static readonly SolidColorBrush[] LightRamp = BuildRamp(0x14, 0x16, 0x20, 0x5A, 0xF5);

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

    private static void RenderKaraoke(TextBlock tb)
    {
        var line = GetLine(tb);
        if (line is null)
        {
            tb.Inlines.Clear();
            return;
        }

        var text = line.Text ?? string.Empty;
        var isActive = GetIsActive(tb);
        var manual = GetIsManualBrowsing(tb);
        var light = GetIsLightBackdrop(tb);

        // 非激活行、手动滚动浏览态或无逐字时间戳且尚无进度时，直接清晰整行显示避免误导性半灰裁切
        if (!isActive || manual || string.IsNullOrEmpty(text))
        {
            tb.Inlines.Clear();
            tb.Text = text;
            return;
        }

        var elements = SplitTextElements(text);
        if (elements.Count == 0)
        {
            tb.Inlines.Clear();
            tb.Text = text;
            return;
        }

        var ramp = light ? LightRamp : DarkRamp;
        var sungBrush = ramp[^1];
        var unsungBrush = ramp[0];

        var cursor = ComputeSungCharPosition(line, GetProgress(tb), GetPositionMs(tb), GetOffsetMs(tb));
        var solidCount = Math.Clamp((int)Math.Floor(cursor), 0, elements.Count);
        var frac = Math.Clamp(cursor - solidCount, 0.0, 1.0);

        tb.Inlines.Clear();
        if (solidCount > 0)
        {
            tb.Inlines.Add(new Run(string.Concat(elements.GetRange(0, solidCount))) { Foreground = sungBrush });
        }

        var nextIdx = solidCount;
        // 在当前发声字与后续 1 个预告字上应用 16 阶平滑不透明度插值，呈丝滑流光推进感
        if (nextIdx < elements.Count && cursor > 0.005 && cursor < elements.Count)
        {
            var leadIndex = Math.Clamp((int)Math.Round(frac * (RampSteps - 1)), 0, RampSteps - 1);
            tb.Inlines.Add(new Run(elements[nextIdx]) { Foreground = ramp[leadIndex] });
            nextIdx++;
            if (nextIdx < elements.Count && frac > 0.55)
            {
                var trailRatio = (frac - 0.55) / 0.45 * 0.45;
                var trailIndex = Math.Clamp((int)Math.Round(trailRatio * (RampSteps - 1)), 0, RampSteps - 1);
                tb.Inlines.Add(new Run(elements[nextIdx]) { Foreground = ramp[trailIndex] });
                nextIdx++;
            }
        }

        if (nextIdx < elements.Count)
        {
            tb.Inlines.Add(new Run(string.Concat(elements.GetRange(nextIdx, elements.Count - nextIdx))) { Foreground = unsungBrush });
        }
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
