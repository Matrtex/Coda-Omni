// 全应用唯一液态玻璃光学参数基准：深色与浅色各仅维护一套统一参数（悬浮播放胶囊、卡片播放钮、轻提示、抽屉、音质浮层、托盘菜单与控制簇全部复用）。

using System.Collections.Concurrent;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;

namespace CodaOmni.Windows.Services;

public enum LiquidGlassVariant
{
    Pill,
    FeatheredNav,
    Panel,
    Chip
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
    public double VeilAlpha { get; init; }
    public double ShadowLift { get; init; }
    public double EdgeDarken { get; init; }
    public double TopGloss { get; init; }
    public double LensMagnification { get; init; }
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
    public required Brush StandaloneRimEdgeBrush { get; init; }
    public required Brush StandalonePressGlowBrush { get; init; }
    public double StandaloneEdgeThickness { get; init; } = 0.85;
    public required Brush ForegroundInkBrush { get; init; }
    public required Brush SecondaryInkBrush { get; init; }
}

public static class LiquidGlassMaterial
{
    /// 浅色模式唯一 OriginOS 7 / iOS 26 物理液态玻璃光学参数（晶透银雾：10px 轻透空间模糊 + 7.5px 倒角折射 + 1.32x 透彩 + 1px 45° 边缘光）。
    public static LiquidGlassOpticalSpec LightSpec { get; } = new()
    {
        IsLight = true,
        BackdropBlurRadius = 10.0,
        BlurBleedPx = 16.0,
        UsesLightLensShader = true,
        ReferenceMinDimPx = 52.0,
        BevelPx = 7.5,
        RefractPx = 6.5,
        ChromaticAberrationPx = 0.75,
        CenterSaturation = 1.32,
        VeilAlpha = 0.22,
        ShadowLift = 0.22,
        EdgeDarken = 0.05,
        TopGloss = 0.36,
        LensMagnification = 0.018,
        GrainOpacity = 0.006,
        EdgeThickness = 0.0,
        ShadowBlurRadius = 18.0,
        ShadowDepth = 3.5,
        ShadowOpacity = 0.085,
        ShadowPlateAlpha = 0xE8,
        LiveFaceBrush = Brushes.Transparent,
        StandaloneFaceBrush = CreateVerticalGradient(Color.FromArgb(0xFD, 0xFF, 0xFF, 0xFF), Color.FromArgb(0xF5, 0xF8, 0xFB, 0xFF)),
        LiveSheenBrush = Brushes.Transparent,
        StandaloneSheenBrush = CreateDiagonalSpecularBrush(
            Color.FromArgb(0x74, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.42,
            Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.68,
            Color.FromArgb(0x34, 0xFF, 0xFF, 0xFF), 1.00),
        EdgeBrush = Brushes.Transparent,
        // 浅色模式彻底零黑边：仅以纯净 45° 白色光学掠射高光勾勒倒角，绝不含任何暗灰/黑色描边
        StandaloneRimEdgeBrush = CreateDiagonalRimBrush(
            Color.FromArgb(0xFC, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0x48, 0xFF, 0xFF, 0xFF), 0.18,
            Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.50,
            Color.FromArgb(0x30, 0xFF, 0xFF, 0xFF), 0.82,
            Color.FromArgb(0xDE, 0xFF, 0xFF, 0xFF), 1.00),
        StandalonePressGlowBrush = CreateRadialPressGlow(Color.FromArgb(0x66, 0xFF, 0xFF, 0xFF)),
        StandaloneEdgeThickness = 0.85,
        ForegroundInkBrush = CreateFrozenSolid(0xE8, 0x14, 0x15, 0x18),
        SecondaryInkBrush = CreateFrozenSolid(0xA4, 0x1A, 0x1B, 0x1F)
    };

    /// 深色模式唯一 OriginOS 7 / iOS 26 物理液态玻璃光学参数（黑曜水晶：11.5px 轻透空间模糊 + 7.5px 倒角折射 + 1.38x 透彩 + 1px 45° 边缘光，零 360° 白边）。
    public static LiquidGlassOpticalSpec DarkSpec { get; } = new()
    {
        IsLight = false,
        BackdropBlurRadius = 11.5,
        BlurBleedPx = 19.0,
        UsesLightLensShader = true,
        ReferenceMinDimPx = 52.0,
        BevelPx = 7.5,
        RefractPx = 6.5,
        ChromaticAberrationPx = 0.75,
        CenterSaturation = 1.38,
        VeilAlpha = 0.22,
        ShadowLift = 0.24,
        EdgeDarken = 0.0,
        TopGloss = 0.22,
        LensMagnification = 0.018,
        GrainOpacity = 0.008,
        EdgeThickness = 0.0,
        ShadowBlurRadius = 26.0,
        ShadowDepth = 6.5,
        ShadowOpacity = 0.34,
        ShadowPlateAlpha = 0xC0,
        LiveFaceBrush = Brushes.Transparent,
        StandaloneFaceBrush = CreateVerticalGradient(Color.FromArgb(0xEA, 0x16, 0x18, 0x20), Color.FromArgb(0xE2, 0x0F, 0x11, 0x18)),
        LiveSheenBrush = Brushes.Transparent,
        StandaloneSheenBrush = CreateDiagonalSpecularBrush(
            Color.FromArgb(0x0F, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0x03, 0xFF, 0xFF, 0xFF), 0.36,
            Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.66,
            Color.FromArgb(0x07, 0xFF, 0xFF, 0xFF), 1.00),
        EdgeBrush = Brushes.Transparent,
        StandaloneRimEdgeBrush = CreateDiagonalRimBrush(
            Color.FromArgb(0x20, 0xE6, 0xEE, 0xFF), 0.00,
            Color.FromArgb(0x08, 0xE6, 0xEE, 0xFF), 0.16,
            Color.FromArgb(0x03, 0xFF, 0xFF, 0xFF), 0.50,
            Color.FromArgb(0x07, 0xE6, 0xEE, 0xFF), 0.84,
            Color.FromArgb(0x15, 0xE2, 0xEA, 0xFF), 1.00),
        StandalonePressGlowBrush = CreateRadialPressGlow(Color.FromArgb(0x2A, 0xFF, 0xFF, 0xFF)),
        StandaloneEdgeThickness = 0.85,
        ForegroundInkBrush = CreateFrozenSolid(0xF5, 0xFF, 0xFF, 0xFF),
        SecondaryInkBrush = CreateFrozenSolid(0xA6, 0xFF, 0xFF, 0xFF)
    };

    public static LiquidGlassOpticalSpec GetSpec(bool light) => light ? LightSpec : DarkSpec;

    /// iOS 26 液态玻璃滑动透镜珠统一光学材质：中段高通透折射露出底下轨道分界，环绕菲涅尔高光边与弧面焦散，彻底告别浑浊灰块。
    public sealed class SliderLensSpec
    {
        public required Brush BodyBrush { get; init; }
        public required Brush FresnelEdgeBrush { get; init; }
        public required Brush OuterRimBrush { get; init; }
        public required Brush TopSheenBrush { get; init; }
        public required Brush BottomCausticBrush { get; init; }
        public required Brush RailTrackBrush { get; init; }
        public required Brush FillTrackBrush { get; init; }
        public required double ShadowBlurRadius { get; init; }
        public required double ShadowDepth { get; init; }
        public required double ShadowOpacity { get; init; }
        public required byte ShadowPlateAlpha { get; init; }
    }

    public static SliderLensSpec LightSliderLensSpec { get; } = new()
    {
        BodyBrush = CreateThreeStopGradient(
            Color.FromArgb(0xF0, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0x64, 0xFF, 0xFF, 0xFF), 0.48,
            Color.FromArgb(0xD8, 0xF2, 0xF6, 0xFF), 1.00),
        FresnelEdgeBrush = CreateThreeStopGradient(
            Color.FromArgb(0xFF, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0xA4, 0xFF, 0xFF, 0xFF), 0.48,
            Color.FromArgb(0xCC, 0xDC, 0xE6, 0xF8), 1.00),
        OuterRimBrush = Brushes.Transparent,
        TopSheenBrush = CreateVerticalGradient(Color.FromArgb(0xE8, 0xFF, 0xFF, 0xFF), Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF)),
        BottomCausticBrush = CreateVerticalGradient(Color.FromArgb(0x00, 0xD4, 0xE8, 0xFF), Color.FromArgb(0x9A, 0xE4, 0xF0, 0xFF)),
        RailTrackBrush = CreateFrozenSolid(0x22, 0x14, 0x16, 0x20),
        FillTrackBrush = LightSpec.ForegroundInkBrush,
        ShadowBlurRadius = 8.5,
        ShadowDepth = 1.6,
        ShadowOpacity = 0.22,
        ShadowPlateAlpha = 0x22
    };

    public static SliderLensSpec DarkSliderLensSpec { get; } = new()
    {
        BodyBrush = CreateThreeStopGradient(
            Color.FromArgb(0xCC, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0x42, 0xFF, 0xFF, 0xFF), 0.48,
            Color.FromArgb(0x94, 0xE6, 0xF2, 0xFF), 1.00),
        FresnelEdgeBrush = CreateThreeStopGradient(
            Color.FromArgb(0xF6, 0xFF, 0xFF, 0xFF), 0.00,
            Color.FromArgb(0x60, 0xFF, 0xFF, 0xFF), 0.50,
            Color.FromArgb(0xAE, 0xFF, 0xFF, 0xFF), 1.00),
        OuterRimBrush = Brushes.Transparent,
        TopSheenBrush = CreateVerticalGradient(Color.FromArgb(0xCE, 0xFF, 0xFF, 0xFF), Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF)),
        BottomCausticBrush = CreateVerticalGradient(Color.FromArgb(0x00, 0x8C, 0xDC, 0xFF), Color.FromArgb(0x78, 0xD6, 0xEE, 0xFF)),
        RailTrackBrush = CreateFrozenSolid(0x36, 0xFF, 0xFF, 0xFF),
        FillTrackBrush = DarkSpec.ForegroundInkBrush,
        ShadowBlurRadius = 10.0,
        ShadowDepth = 2.0,
        ShadowOpacity = 0.46,
        ShadowPlateAlpha = 0x2A
    };

    public static SliderLensSpec GetSliderLensSpec(bool light) => light ? LightSliderLensSpec : DarkSliderLensSpec;

    private static readonly ConcurrentDictionary<(bool Light, LiquidGlassVariant Variant, int BlurTenths, int DepthTenths), DropShadowEffect> ElevationShadowCache = new();
    private static readonly Brush FeatheredFaceLight = BuildFeatheredFaceBrush(light: true);
    private static readonly Brush FeatheredFaceDark = BuildFeatheredFaceBrush(light: false);
    private static readonly Brush FeatheredSheenLight = BuildFeatheredSheenBrush(light: true);
    private static readonly Brush FeatheredSheenDark = BuildFeatheredSheenBrush(light: false);
    private static readonly Brush FeatheredEdgeDark = BuildFeatheredEdgeDarkBrush();
    private static readonly Brush FeatheredShadowPlateLight = BuildFeatheredShadowPlate(light: true);
    private static readonly Brush FeatheredShadowPlateDark = BuildFeatheredShadowPlate(light: false);
    private static readonly Brush SolidShadowPlateLight = CreateFrozenSolid(LightSpec.ShadowPlateAlpha, 0xFF, 0xFF, 0xFF);
    private static readonly Brush SolidShadowPlateDark = CreateFrozenSolid(DarkSpec.ShadowPlateAlpha, 0x00, 0x00, 0x00);

    public static Brush CreateFaceBrush(bool light, LiquidGlassVariant variant, bool hasLiveBackdrop = false)
    {
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            return light ? FeatheredFaceLight : FeatheredFaceDark;
        }
        var spec = GetSpec(light);
        return hasLiveBackdrop ? spec.LiveFaceBrush : spec.StandaloneFaceBrush;
    }

    public static Brush CreateSheenBrush(bool light, LiquidGlassVariant variant, bool hasLiveBackdrop = false)
    {
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            return light ? FeatheredSheenLight : FeatheredSheenDark;
        }
        var spec = GetSpec(light);
        return hasLiveBackdrop ? spec.LiveSheenBrush : spec.StandaloneSheenBrush;
    }

    public static Brush CreateEdgeBrush(bool light, LiquidGlassVariant variant, bool hasLiveBackdrop = true)
    {
        var spec = GetSpec(light);
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            return light ? Brushes.Transparent : FeatheredEdgeDark;
        }
        return hasLiveBackdrop ? spec.EdgeBrush : spec.StandaloneRimEdgeBrush;
    }

    public static double ResolveEdgeThickness(bool light, LiquidGlassVariant variant, bool hasLiveBackdrop)
    {
        if (variant == LiquidGlassVariant.FeatheredNav) return light ? 0.0 : 0.6;
        var spec = GetSpec(light);
        return hasLiveBackdrop ? spec.EdgeThickness : spec.StandaloneEdgeThickness;
    }

    public static Brush CreatePressGlowBrush(bool light) => GetSpec(light).StandalonePressGlowBrush;

    public static DropShadowEffect CreateElevationShadow(bool light, LiquidGlassVariant variant, double minDimensionPx = 52.0)
    {
        var spec = GetSpec(light);
        var dimScale = minDimensionPx > 1.0 ? Math.Clamp(minDimensionPx / spec.ReferenceMinDimPx, 0.44, 1.0) : 1.0;
        var navScale = variant == LiquidGlassVariant.FeatheredNav ? 0.52 : dimScale;
        var blur = Math.Round(spec.ShadowBlurRadius * navScale, 1);
        var depth = Math.Round(spec.ShadowDepth * navScale, 1);
        var key = (light, variant, (int)Math.Round(blur * 10.0), (int)Math.Round(depth * 10.0));
        return ElevationShadowCache.GetOrAdd(key, _ =>
        {
            var shadow = new DropShadowEffect
            {
                Color = Colors.Black,
                BlurRadius = blur,
                ShadowDepth = depth,
                Direction = 270,
                Opacity = variant == LiquidGlassVariant.FeatheredNav
                    ? spec.ShadowOpacity * 0.42
                    : spec.ShadowOpacity,
                RenderingBias = RenderingBias.Performance
            };
            shadow.Freeze();
            return shadow;
        });
    }

    public static Brush CreateShadowPlateBrush(bool light, LiquidGlassVariant variant)
    {
        if (variant == LiquidGlassVariant.FeatheredNav)
        {
            return light ? FeatheredShadowPlateLight : FeatheredShadowPlateDark;
        }
        // 浅色投影背板采用纯白像素：DropShadowEffect 仅用 Alpha 生成自然空气柔影，绝不向半透玻璃底层渗漏暗灰黑底
        return light ? SolidShadowPlateLight : SolidShadowPlateDark;
    }

    private static Brush BuildFeatheredFaceBrush(bool light)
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

    private static Brush BuildFeatheredSheenBrush(bool light)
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

    private static Brush BuildFeatheredEdgeDarkBrush()
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x15, 0xFF, 0xFF, 0xFF), 0.00));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x0A, 0xFF, 0xFF, 0xFF), 0.46));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 0.84));
        brush.Freeze();
        return brush;
    }

    private static Brush BuildFeatheredShadowPlate(bool light)
    {
        var spec = GetSpec(light);
        var fade = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
        byte rgb = light ? (byte)0xFF : (byte)0x00;
        fade.GradientStops.Add(new GradientStop(Color.FromArgb((byte)(spec.ShadowPlateAlpha * 0.58), rgb, rgb, rgb), 0.00));
        fade.GradientStops.Add(new GradientStop(Color.FromArgb((byte)(spec.ShadowPlateAlpha * 0.26), rgb, rgb, rgb), 0.38));
        fade.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, rgb, rgb, rgb), 0.72));
        fade.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, rgb, rgb, rgb), 1.00));
        fade.Freeze();
        return fade;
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

    private static LinearGradientBrush CreateDiagonalSpecularBrush(Color c0, double o0, Color c1, double o1, Color c2, double o2, Color c3, double o3)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 1) };
        brush.GradientStops.Add(new GradientStop(c0, o0));
        brush.GradientStops.Add(new GradientStop(c1, o1));
        brush.GradientStops.Add(new GradientStop(c2, o2));
        brush.GradientStops.Add(new GradientStop(c3, o3));
        brush.Freeze();
        return brush;
    }

    private static LinearGradientBrush CreateDiagonalRimBrush(Color c0, double o0, Color c1, double o1, Color c2, double o2, Color c3, double o3, Color c4, double o4)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 1) };
        brush.GradientStops.Add(new GradientStop(c0, o0));
        brush.GradientStops.Add(new GradientStop(c1, o1));
        brush.GradientStops.Add(new GradientStop(c2, o2));
        brush.GradientStops.Add(new GradientStop(c3, o3));
        brush.GradientStops.Add(new GradientStop(c4, o4));
        brush.Freeze();
        return brush;
    }

    private static RadialGradientBrush CreateRadialPressGlow(Color centerColor)
    {
        var brush = new RadialGradientBrush
        {
            GradientOrigin = new Point(0.5, 0.5),
            Center = new Point(0.5, 0.5),
            RadiusX = 0.72,
            RadiusY = 0.85
        };
        brush.GradientStops.Add(new GradientStop(centerColor, 0.0));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, centerColor.R, centerColor.G, centerColor.B), 1.0));
        brush.Freeze();
        return brush;
    }
}
