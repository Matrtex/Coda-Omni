// 统一动态背景亮度检测与自适应文字对比度组件：默认保持纯净白字，当音乐光幕或浅色容器背景偏亮时自动微调为高对比墨色体系。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CodaOmni.Windows.Services;

public sealed record AdaptiveContrastPalette(
    bool IsBrightBackdrop,
    double Luminance,
    SolidColorBrush InkPrimary,
    SolidColorBrush InkSecondary,
    SolidColorBrush InkMuted,
    SolidColorBrush Divider,
    SolidColorBrush Surface,
    SolidColorBrush SurfaceStrong,
    SolidColorBrush Border,
    SolidColorBrush ButtonBg,
    SolidColorBrush ButtonFg,
    SolidColorBrush Caret);

public static class AdaptiveContrast
{
    /// 感知亮度超过该阈值时判定背景偏白，自动将默认白字微调为高对比深墨色系（满足 WCAG AA 可读性）。
    public const double BrightBackdropThreshold = 0.62;

    public const string InkPrimaryKey = "AdaptiveInkPrimaryBrush";
    public const string InkSecondaryKey = "AdaptiveInkSecondaryBrush";
    public const string InkMutedKey = "AdaptiveInkMutedBrush";
    public const string DividerKey = "AdaptiveDividerBrush";
    public const string SurfaceKey = "AdaptiveSurfaceBrush";
    public const string SurfaceStrongKey = "AdaptiveSurfaceStrongBrush";
    public const string BorderKey = "AdaptiveBorderBrush";
    public const string ButtonBgKey = "AdaptiveButtonBgBrush";
    public const string ButtonFgKey = "AdaptiveButtonFgBrush";
    public const string CaretKey = "AdaptiveCaretBrush";

    private static readonly AdaptiveContrastPalette DefaultDarkBackdropPalette = BuildPalette(0.16);
    private static readonly AdaptiveContrastPalette DefaultBrightBackdropPalette = BuildPalette(0.88);

    public static readonly DependencyProperty IsBrightBackdropProperty = DependencyProperty.RegisterAttached(
        "IsBrightBackdrop",
        typeof(bool),
        typeof(AdaptiveContrast),
        new PropertyMetadata(false, OnBrightFlagChanged));

    public static readonly DependencyProperty BackdropLuminanceProperty = DependencyProperty.RegisterAttached(
        "BackdropLuminance",
        typeof(double),
        typeof(AdaptiveContrast),
        new PropertyMetadata(0.16, OnLuminanceChanged));

    public static bool GetIsBrightBackdrop(DependencyObject d) => (bool)d.GetValue(IsBrightBackdropProperty);
    public static void SetIsBrightBackdrop(DependencyObject d, bool value) => d.SetValue(IsBrightBackdropProperty, value);

    public static double GetBackdropLuminance(DependencyObject d) => (double)d.GetValue(BackdropLuminanceProperty);
    public static void SetBackdropLuminance(DependencyObject d, double value) => d.SetValue(BackdropLuminanceProperty, value);

    /// 计算任意 RGB 颜色的 ITU-R BT.709 相对感知亮度（0=纯黑，1=纯白）。
    public static double ComputeRelativeLuminance(Color c) =>
        (0.2126 * c.R + 0.7152 * c.G + 0.0722 * c.B) / 255.0;

    /// 从画刷提取近似感知亮度，供纯色与渐变容器复用。
    public static double EstimateBrushLuminance(Brush? brush, double fallback = 0.16)
    {
        if (brush is SolidColorBrush solid)
        {
            if (solid.Color.A < 32) return fallback;
            var alpha = solid.Color.A / 255.0;
            var lum = ComputeRelativeLuminance(solid.Color);
            return fallback * (1.0 - alpha) + lum * alpha;
        }
        if (brush is GradientBrush grad && grad.GradientStops.Count > 0)
        {
            double sum = 0;
            foreach (var stop in grad.GradientStops) sum += ComputeRelativeLuminance(stop.Color);
            return sum / grad.GradientStops.Count;
        }
        return fallback;
    }

    /// 采样全画幅专辑封面（加权兼顾上下与中央区域）计算背景综合感知亮度，杜绝浅天空/纯白封面上出现白底白字。
    public static double EstimateBitmapLuminance(BitmapSource? bitmap, double fallback = 0.16)
    {
        if (bitmap is null) return fallback;
        try
        {
            var fmt = new FormatConvertedBitmap(bitmap, PixelFormats.Bgra32, null, 0);
            var w = fmt.PixelWidth;
            var h = fmt.PixelHeight;
            if (w <= 0 || h <= 0) return fallback;
            var stride = w * 4;
            var pixels = new byte[h * stride];
            fmt.CopyPixels(pixels, stride, 0);

            double weightedSum = 0;
            double totalWeight = 0;
            for (var y = 0; y < h; y++)
            {
                // 中下部承载歌词、评论与播控，权重略高，同时完整纳入上半幅防止白顶封面漏判
                var rowWeight = y >= h * 0.35 ? 1.35 : 0.85;
                for (var x = 0; x < w; x++)
                {
                    var idx = y * stride + x * 4;
                    var b = pixels[idx] / 255.0;
                    var g = pixels[idx + 1] / 255.0;
                    var r = pixels[idx + 2] / 255.0;
                    weightedSum += (0.2126 * r + 0.7152 * g + 0.0722 * b) * rowWeight;
                    totalWeight += rowWeight;
                }
            }
            return totalWeight > 0 ? Math.Clamp(weightedSum / totalWeight, 0.0, 1.0) : fallback;
        }
        catch
        {
            return fallback;
        }
    }

    public static bool IsBright(double luminance) => luminance >= BrightBackdropThreshold;

    /// 根据背景感知亮度返回自适应对比色调色板：默认暗/彩色背景输出纯净白字，背景偏白时按亮度连续微调墨色深度。
    public static AdaptiveContrastPalette ResolvePalette(double luminance)
    {
        var clamped = Math.Clamp(luminance, 0.0, 1.0);
        if (!IsBright(clamped)) return DefaultDarkBackdropPalette;
        if (clamped >= 0.84) return DefaultBrightBackdropPalette;
        return BuildPalette(clamped);
    }

    /// 将自适应调色板注入任意宿主控件的资源字典，子元素直接绑定 Adaptive* DynamicResource 即可全自动响应。
    public static void ApplyToHost(FrameworkElement host, double luminance)
    {
        var p = ResolvePalette(luminance);
        var res = host.Resources;
        res[InkPrimaryKey] = p.InkPrimary;
        res[InkSecondaryKey] = p.InkSecondary;
        res[InkMutedKey] = p.InkMuted;
        res[DividerKey] = p.Divider;
        res[SurfaceKey] = p.Surface;
        res[SurfaceStrongKey] = p.SurfaceStrong;
        res[BorderKey] = p.Border;
        res[ButtonBgKey] = p.ButtonBg;
        res[ButtonFgKey] = p.ButtonFg;
        res[CaretKey] = p.Caret;
        res["IsLightThemeFlag"] = p.IsBrightBackdrop;
    }

    public static void ApplyToHost(FrameworkElement host, bool isBrightBackdrop) =>
        ApplyToHost(host, isBrightBackdrop ? 0.90 : 0.16);

    private static void OnBrightFlagChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is FrameworkElement host)
        {
            ApplyToHost(host, e.NewValue is true);
        }
    }

    private static void OnLuminanceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is FrameworkElement host && e.NewValue is double lum)
        {
            ApplyToHost(host, lum);
        }
    }

    private static AdaptiveContrastPalette BuildPalette(double lum)
    {
        var bright = IsBright(lum);
        if (!bright)
        {
            return new AdaptiveContrastPalette(
                IsBrightBackdrop: false,
                Luminance: lum,
                InkPrimary: Freeze(0xF6, 0xFF, 0xFF, 0xFF),
                InkSecondary: Freeze(0xB8, 0xFF, 0xFF, 0xFF),
                InkMuted: Freeze(0x7C, 0xFF, 0xFF, 0xFF),
                Divider: Freeze(0x16, 0xFF, 0xFF, 0xFF),
                Surface: Freeze(0x1C, 0xFF, 0xFF, 0xFF),
                SurfaceStrong: Freeze(0x2A, 0xFF, 0xFF, 0xFF),
                Border: Freeze(0x22, 0xFF, 0xFF, 0xFF),
                ButtonBg: Freeze(0xFF, 0xF4, 0xF5, 0xF8),
                ButtonFg: Freeze(0xFF, 0x0E, 0x0F, 0x12),
                Caret: Freeze(0xFF, 0xFF, 0xFF, 0xFF));
        }

        // 背景越白，Apple 灰对比度微调越自然，确保浅色封面与浅色卡片字迹清晰高级且不显死黑
        var t = Math.Clamp((lum - BrightBackdropThreshold) / (1.0 - BrightBackdropThreshold), 0.0, 1.0);
        var primaryAlpha = (byte)Math.Round(0xCC + t * (0xE2 - 0xCC));
        var secondaryAlpha = (byte)Math.Round(0x9E + t * (0xB6 - 0x9E));
        var mutedAlpha = (byte)Math.Round(0x74 + t * (0x8A - 0x74));
        return new AdaptiveContrastPalette(
            IsBrightBackdrop: true,
            Luminance: lum,
            InkPrimary: Freeze(primaryAlpha, 0x3A, 0x3A, 0x3C),
            InkSecondary: Freeze(secondaryAlpha, 0x58, 0x58, 0x5E),
            InkMuted: Freeze(mutedAlpha, 0x76, 0x76, 0x7D),
            Divider: Freeze(0x18, 0x3A, 0x3A, 0x3C),
            Surface: Freeze(0x12, 0x3A, 0x3A, 0x3C),
            SurfaceStrong: Freeze(0x1E, 0x3A, 0x3A, 0x3C),
            Border: Freeze(0x00, 0xFF, 0xFF, 0xFF),
            ButtonBg: Freeze(0xFF, 0x3A, 0x3A, 0x3C),
            ButtonFg: Freeze(0xFF, 0xFF, 0xFF, 0xFF),
            Caret: Freeze(0xFF, 0x3A, 0x3A, 0x3C));
    }

    private static SolidColorBrush Freeze(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
