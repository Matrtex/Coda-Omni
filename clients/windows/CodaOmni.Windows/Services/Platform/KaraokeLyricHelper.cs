// Apple Music 风格逐字/逐行进度同步歌词变色辅助器：支持多行自然折行、柔焦过渡羽化边缘与零 GC 冻结画刷。

using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public static class KaraokeLyricHelper
{
    private static readonly SolidColorBrush DarkSungFull = Freeze(0xFF, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush DarkEdge1 = Freeze(0xDD, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush DarkEdge2 = Freeze(0xA4, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush DarkUnsung = Freeze(0x6B, 0xFF, 0xFF, 0xFF);

    private static readonly SolidColorBrush LightSungFull = Freeze(0xF5, 0x14, 0x16, 0x20);
    private static readonly SolidColorBrush LightEdge1 = Freeze(0xCC, 0x14, 0x16, 0x20);
    private static readonly SolidColorBrush LightEdge2 = Freeze(0x92, 0x14, 0x16, 0x20);
    private static readonly SolidColorBrush LightUnsung = Freeze(0x5E, 0x14, 0x16, 0x20);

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
        // 仅在激活行或属性切换导致激活态变更时更新，避免非当前行每次进度跳动都重建 Inlines
        var isActive = GetIsActive(tb);
        if (!isActive && e.Property != LineProperty && e.Property != IsActiveProperty && e.Property != IsLightBackdropProperty)
        {
            return;
        }
        RenderKaraoke(tb);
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

        var sungBrush = light ? LightSungFull : DarkSungFull;
        var edge1Brush = light ? LightEdge1 : DarkEdge1;
        var edge2Brush = light ? LightEdge2 : DarkEdge2;
        var unsungBrush = light ? LightUnsung : DarkUnsung;

        var cursor = ComputeSungCharPosition(line, GetProgress(tb), GetPositionMs(tb), GetOffsetMs(tb));
        var solidCount = Math.Clamp((int)Math.Floor(cursor), 0, elements.Count);
        var frac = cursor - solidCount;

        tb.Inlines.Clear();
        if (solidCount > 0)
        {
            tb.Inlines.Add(new Run(string.Concat(elements.GetRange(0, solidCount))) { Foreground = sungBrush });
        }

        var nextIdx = solidCount;
        // 在已唱与未唱交界处渲染 1-2 个柔焦羽化过渡字，复刻 Apple Music 如流光推进的丝滑变色质感
        if (nextIdx < elements.Count && cursor > 0.01 && cursor < elements.Count)
        {
            var leadBrush = frac >= 0.52 ? edge1Brush : edge2Brush;
            tb.Inlines.Add(new Run(elements[nextIdx]) { Foreground = leadBrush });
            nextIdx++;
            if (nextIdx < elements.Count && frac >= 0.65)
            {
                tb.Inlines.Add(new Run(elements[nextIdx]) { Foreground = edge2Brush });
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

    private static SolidColorBrush Freeze(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
