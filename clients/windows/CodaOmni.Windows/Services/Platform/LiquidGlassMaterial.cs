// 全应用唯一液态玻璃光学参数基准：深色与浅色各仅维护一套统一参数（悬浮播放胶囊、卡片播放钮、轻提示、抽屉、音质浮层、托盘菜单与进度水珠全部复用）。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;

namespace CodaOmni.Windows.Services;

public enum LiquidGlassVariant
{
    Pill,
    FeatheredNav,
    Panel
}

/// 不可变液态玻璃单一光学参数集：严格区分深色与浅色两套唯一配方，杜绝组件各自为政。
public sealed class LiquidGlassOpticalSpec
{
    public bool IsLight { get; init; }
    public double BackdropBlurRadius { get; init; }
    public double BlurBleedPx { get; init; }
    public bool UsesLightLensShader { get; init; }
    public double ReferenceMinDimPx { get; init; }
    public double BevelPx { get; init; }
    public double RefractPx { get; init; }
    public double ChromaticAberrationPx { get; init; }
    public double CenterSaturation { get; init; }
    public double EdgeSaturationBoost { get; init; }
    public double CenterVeil { get; init; }
    public double EdgeVeilDrop { get; init; }
    public double RimGloss { get; init; }
    public double LensMagnification { get; init; }
    public double DarkLiftGain { get; init; }
    public double GrainOpacity { get; init; }
    public double EdgeThickness { get; init; }
    public double ShadowBlurRadius { get; init; }
    public double ShadowDepth { get; init; }
    public double ShadowOpacity { get; init; }
    public byte ShadowPlateAlpha { get; init; }
    public required Brush LiveFaceBrush { get; init; }
    public required Brush StandaloneFaceBrush { get; init; }
    public required Brush LiveSheenBrush { get; init; }
    public required Brush StandaloneSheenBrush { get; init; }
    public required Brush EdgeBrush { get; init; }
    public required Brush ForegroundInkBrush { get; init; }
    public required Brush SecondaryInkBrush { get; init; }
}

public static class LiquidGlassMaterial
{
    /// 浅色模式唯一液态玻璃光学参数（1:1 同步底部 iPadOS 26 / Coda 晶透双区折射播放胶囊）。
    public static LiquidGlassOpticalSpec LightSpec { get; } = new()
    {
        IsLight = true,
        BackdropBlurRadius = 4.8,
        BlurBleedPx = 42.0,
        UsesLightLensShader = true,
        ReferenceMinDimPx = 62.0,
        BevelPx = 12.5,
        RefractPx = 26.0,
        ChromaticAberrationPx = 2.8,
        CenterSaturation = 1.28,
        EdgeSaturationBoost = 0.44,
        CenterVeil = 0.58,
        EdgeVeilDrop = 0.36,
        RimGloss = 0.34,
        LensMagnification = 0.022,
        DarkLiftGain = 0.22,
        GrainOpacity = 0.003,
        EdgeThickness = 0.0,
        ShadowBlurRadius = 28.0,
        ShadowDepth = 6.0,
        ShadowOpacity = 0.145,
        ShadowPlateAlpha = 0x14,
        LiveFaceBrush = Brushes.Transparent,
        StandaloneFaceBrush = CreateVerticalGradient(Color.FromArgb(0xFB, 0xFF, 0xFF, 0xFF), Color.FromArgb(0xF5, 0xF6, 0xF8, 0xFC)),
        LiveSheenBrush = Brushes.Transparent,
        StandaloneSheenBrush = CreateVerticalGradient(Color.FromArgb(0x64, 0xFF, 0xFF, 0xFF), Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.48),
        EdgeBrush = Brushes.Transparent,
        ForegroundInkBrush = CreateFrozenSolid(0xE8, 0x14, 0x15, 0x18),
        SecondaryInkBrush = CreateFrozenSolid(0x9E, 0x1A, 0x1B, 0x1F)
    };

    /// 深色模式唯一液态玻璃光学参数（1:1 同步底部 T3 Code 烟熏黑曜石全透磨砂播放胶囊）。
    public static LiquidGlassOpticalSpec DarkSpec { get; } = new()
    {
        IsLight = false,
        BackdropBlurRadius = 34.0,
        BlurBleedPx = 42.0,
        UsesLightLensShader = false,
        ReferenceMinDimPx = 62.0,
        BevelPx = 12.5,
        RefractPx = 0.0,
        ChromaticAberrationPx = 0.0,
        CenterSaturation = 1.0,
        EdgeSaturationBoost = 0.0,
        CenterVeil = 0.0,
        EdgeVeilDrop = 0.0,
        RimGloss = 0.0,
        LensMagnification = 0.0,
        DarkLiftGain = 0.0,
        GrainOpacity = 0.022,
        EdgeThickness = 0.6,
        ShadowBlurRadius = 36.0,
        ShadowDepth = 10.0,
        ShadowOpacity = 0.52,
        ShadowPlateAlpha = 0x20,
        LiveFaceBrush = CreateFrozenSolid(0x72, 0x0B, 0x0B, 0x0E),
        StandaloneFaceBrush = CreateVerticalGradient(Color.FromArgb(0xEE, 0x16, 0x17, 0x1D), Color.FromArgb(0xEB, 0x0F, 0x10, 0x15)),
        LiveSheenBrush = CreateThreeStopGradient(Color.FromArgb(0x07, 0xFF, 0xFF, 0xFF), 0.0, Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.45, Color.FromArgb(0x06, 0x00, 0x00, 0x00), 1.0),
        StandaloneSheenBrush = CreateThreeStopGradient(Color.FromArgb(0x07, 0xFF, 0xFF, 0xFF), 0.0, Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.45, Color.FromArgb(0x06, 0x00, 0x00, 0x00), 1.0),
        EdgeBrush = CreateThreeStopGradient(Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF), 0.0, Color.FromArgb(0x0A, 0xFF, 0xFF, 0xFF), 0.50, Color.FromArgb(0x08, 0xFF, 0xFF, 0xFF), 1.0),
        ForegroundInkBrush = CreateFrozenSolid(0xF5, 0xFF, 0xFF, 0xFF),
        SecondaryInkBrush = CreateFrozenSolid(0xA6, 0xFF, 0xFF, 0xFF)
    };

    public static LiquidGlassOpticalSpec GetSpec(bool light) => light ? LightSpec : DarkSpec;

    public static Brush CreateFaceBrush(bool light, LiquidGlassVariant variant, bool hasLiveBackdrop = false)
    {
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            var brush = new LinearGradientBrush { StartPoint = new Point(0, 0.35), EndPoint = new Point(1, 0.65) };
            if (light)
            {
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFB, 0xFF, 0xFF, 0xFF), 0.00));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xE6, 0xF8, 0xFA, 0xFE), 0.38));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x74, 0xF4, 0xF6, 0xFB), 0.74));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 1.00));
            }
            else
            {
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xEE, 0x16, 0x17, 0x1D), 0.00));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xCC, 0x12, 0x13, 0x18), 0.42));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x52, 0x0F, 0x10, 0x15), 0.78));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0x0B, 0x0B, 0x0E), 1.00));
            }
            brush.Freeze();
            return brush;
        }
        var spec = GetSpec(light);
        return hasLiveBackdrop ? spec.LiveFaceBrush : spec.StandaloneFaceBrush;
    }

    public static Brush CreateSheenBrush(bool light, LiquidGlassVariant variant, bool hasLiveBackdrop = false)
    {
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 0.45) };
            if (light)
            {
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x52, 0xFF, 0xFF, 0xFF), 0.00));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.72));
            }
            else
            {
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x07, 0xFF, 0xFF, 0xFF), 0.00));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x03, 0xFF, 0xFF, 0xFF), 0.44));
                brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.85));
            }
            brush.Freeze();
            return brush;
        }
        var spec = GetSpec(light);
        return hasLiveBackdrop ? spec.LiveSheenBrush : spec.StandaloneSheenBrush;
    }

    public static Brush CreateEdgeBrush(bool light, LiquidGlassVariant variant)
    {
        var spec = GetSpec(light);
        if (light) return spec.EdgeBrush;
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            var brush = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF), 0.00));
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x0A, 0xFF, 0xFF, 0xFF), 0.46));
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.84));
            brush.Freeze();
            return brush;
        }
        return spec.EdgeBrush;
    }

    public static DropShadowEffect CreateElevationShadow(bool light, LiquidGlassVariant variant, double minDimensionPx = 62.0)
    {
        var spec = GetSpec(light);
        // 严格保持统一光学阴影透明度与风格；紧凑小组件（如 34px 按钮、侧栏导航）仅按物理几何尺寸等比缩放模糊半径，防止阴影溢裁
        var dimScale = minDimensionPx > 1.0 ? Math.Clamp(minDimensionPx / spec.ReferenceMinDimPx, 0.42, 1.0) : 1.0;
        var navScale = variant == LiquidGlassVariant.FeatheredNav ? 0.52 : dimScale;
        var shadow = new DropShadowEffect
        {
            Color = Colors.Black,
            BlurRadius = Math.Round(spec.ShadowBlurRadius * navScale, 1),
            ShadowDepth = Math.Round(spec.ShadowDepth * navScale, 1),
            Direction = 270,
            Opacity = variant == LiquidGlassVariant.FeatheredNav
                ? spec.ShadowOpacity * 0.45
                : spec.ShadowOpacity,
            RenderingBias = RenderingBias.Performance
        };
        shadow.Freeze();
        return shadow;
    }

    public static Brush CreateShadowPlateBrush(bool light, LiquidGlassVariant variant)
    {
        var spec = GetSpec(light);
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            var fade = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
            fade.GradientStops.Add(new GradientStop(Color.FromArgb((byte)(spec.ShadowPlateAlpha * 0.65), 0, 0, 0), 0.00));
            fade.GradientStops.Add(new GradientStop(Color.FromArgb((byte)(spec.ShadowPlateAlpha * 0.30), 0, 0, 0), 0.38));
            fade.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 0.72));
            fade.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 1.00));
            fade.Freeze();
            return fade;
        }
        return CreateFrozenSolid(spec.ShadowPlateAlpha, 0, 0, 0);
    }

    private static SolidColorBrush CreateFrozenSolid(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }

    private static LinearGradientBrush CreateVerticalGradient(Color top, Color bottom, double endOffset = 1.0)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        brush.GradientStops.Add(new GradientStop(top, 0.0));
        brush.GradientStops.Add(new GradientStop(bottom, endOffset));
        brush.Freeze();
        return brush;
    }

    private static LinearGradientBrush CreateThreeStopGradient(Color c0, double o0, Color c1, double o1, Color c2, double o2)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        brush.GradientStops.Add(new GradientStop(c0, o0));
        brush.GradientStops.Add(new GradientStop(c1, o1));
        brush.GradientStops.Add(new GradientStop(c2, o2));
        brush.Freeze();
        return brush;
    }
}
