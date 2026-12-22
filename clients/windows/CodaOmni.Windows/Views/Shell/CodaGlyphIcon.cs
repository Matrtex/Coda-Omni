// 可声明式绑定的 iOS 纯色实心 + 银盐颗粒噪点小图标控件：直接替换原生细线 Path，自动响应深浅主题、动态对比与状态触发器。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public sealed class CodaGlyphIcon : Image
{
    public static readonly DependencyProperty IconProperty =
        DependencyProperty.Register(
            nameof(Icon),
            typeof(string),
            typeof(CodaGlyphIcon),
            new PropertyMetadata("musicNote", OnVisualPropertyChanged));

    public static readonly DependencyProperty TintProperty =
        DependencyProperty.Register(
            nameof(Tint),
            typeof(Brush),
            typeof(CodaGlyphIcon),
            new PropertyMetadata(null, OnVisualPropertyChanged));

    public string Icon
    {
        get => (string)GetValue(IconProperty);
        set => SetValue(IconProperty, value);
    }

    public Brush? Tint
    {
        get => (Brush?)GetValue(TintProperty);
        set => SetValue(TintProperty, value);
    }

    public CodaGlyphIcon()
    {
        Stretch = Stretch.Uniform;
        RenderOptions.SetBitmapScalingMode(this, BitmapScalingMode.HighQuality);
        Loaded += (_, _) => RefreshGlyph();
    }

    private static void OnVisualPropertyChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is CodaGlyphIcon icon) icon.RefreshGlyph();
    }

    private void RefreshGlyph()
    {
        var key = string.IsNullOrWhiteSpace(Icon) ? "musicNote" : Icon;
        var color = ResolveBrushColor(Tint);
        Source = CodaIconFactory.Get(key, color);
    }

    private static Color ResolveBrushColor(Brush? brush)
    {
        if (brush is SolidColorBrush scb) return scb.Color;
        if (brush is GradientBrush { GradientStops.Count: > 0 } gb) return gb.GradientStops[0].Color;
        return Color.FromRgb(0x9A, 0x9E, 0xA8);
    }
}
