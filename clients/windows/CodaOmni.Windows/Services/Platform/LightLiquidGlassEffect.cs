// Windows Direct3D (ps_2_0) 全应用统一 OriginOS 7 / iOS 26 物理液态玻璃 ShaderEffect 封装：兼容硬件与软件截图管线，深浅双模式统一运行物理折射与 45° 边缘光。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Media3D;

namespace CodaOmni.Windows.Services;

public sealed class LightLiquidGlassEffect : ShaderEffect
{
    private static readonly PixelShader CompiledShader = new()
    {
        UriSource = new Uri("pack://application:,,,/Assets/Shaders/LightLiquidGlassEffect.ps", UriKind.Absolute)
    };

    public static readonly DependencyProperty InputProperty =
        RegisterPixelShaderSamplerProperty(nameof(Input), typeof(LightLiquidGlassEffect), 0);

    public static readonly DependencyProperty Params0Property =
        DependencyProperty.Register(
            nameof(Params0),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(644, 52, 322, 26), PixelShaderConstantCallback(0)));

    public static readonly DependencyProperty Params1Property =
        DependencyProperty.Register(
            nameof(Params1),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(1.0 / 644.0, 1.0 / 52.0, 296.0, 0.0), PixelShaderConstantCallback(1)));

    public static readonly DependencyProperty Params2Property =
        DependencyProperty.Register(
            nameof(Params2),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(6.5, 0.75, 0.32, 0.72), PixelShaderConstantCallback(2)));

    public static readonly DependencyProperty Params3Property =
        DependencyProperty.Register(
            nameof(Params3),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(-0.68, 0.18, 0.05, 0.0), PixelShaderConstantCallback(3)));

    public static readonly DependencyProperty Params4Property =
        DependencyProperty.Register(
            nameof(Params4),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(0.968, 0.974, 0.986, 0.36), PixelShaderConstantCallback(4)));

    public static readonly DependencyProperty Params5Property =
        DependencyProperty.Register(
            nameof(Params5),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(26.0, 1.0 / 7.5, 0.0, 0.0), PixelShaderConstantCallback(5)));

    public LightLiquidGlassEffect()
    {
        PixelShader = CompiledShader;
        UpdateShaderValue(InputProperty);
        UpdateShaderValue(Params0Property);
        UpdateShaderValue(Params1Property);
        UpdateShaderValue(Params2Property);
        UpdateShaderValue(Params3Property);
        UpdateShaderValue(Params4Property);
        UpdateShaderValue(Params5Property);
    }

    public Brush Input
    {
        get => (Brush)GetValue(InputProperty);
        set => SetValue(InputProperty, value);
    }

    public Point4D Params0
    {
        get => (Point4D)GetValue(Params0Property);
        set => SetValue(Params0Property, value);
    }

    public Point4D Params1
    {
        get => (Point4D)GetValue(Params1Property);
        set => SetValue(Params1Property, value);
    }

    public Point4D Params2
    {
        get => (Point4D)GetValue(Params2Property);
        set => SetValue(Params2Property, value);
    }

    public Point4D Params3
    {
        get => (Point4D)GetValue(Params3Property);
        set => SetValue(Params3Property, value);
    }

    public Point4D Params4
    {
        get => (Point4D)GetValue(Params4Property);
        set => SetValue(Params4Property, value);
    }

    public Point4D Params5
    {
        get => (Point4D)GetValue(Params5Property);
        set => SetValue(Params5Property, value);
    }

    /// 绑定任意圆角矩形、胶囊或正圆的几何尺寸，深浅光学参数全部由 CPU 预计算后传入 ps_2_0 着色器，兼容硬件与软件截图管线。
    public void UpdateBounds(double width, double height, double cornerRadius = -1.0, bool isLight = true, double pressGlow = 0.0)
    {
        var spec = LiquidGlassMaterial.GetSpec(isLight);
        var w = Math.Max(1.0, width);
        var h = Math.Max(1.0, height);
        var halfW = w * 0.5;
        var halfH = h * 0.5;
        var minDim = Math.Min(w, h);
        var r = cornerRadius >= 0.0
            ? Math.Clamp(cornerRadius, 0.0, minDim * 0.5)
            : minDim * 0.5;
        var innerHalfX = Math.Max(0.0, halfW - r);
        var innerHalfY = Math.Max(0.0, halfH - r);

        var geomScale = Math.Clamp(minDim / spec.ReferenceMinDimPx, 0.45, 1.12);
        var bevel = Math.Max(4.5, spec.BevelPx * geomScale);
        var refract = spec.RefractPx * geomScale;
        var dispersion = spec.ChromaticAberrationPx * geomScale;
        var satDelta = spec.CenterSaturation - 1.0;

        // 单调二次曲线自适应护字系数（L∈[0,1]）：
        // 浅色：0.66 - 0.58*L + 0.16*L^2（暗封面柔和托亮护纯黑字，亮底保持 0.24 清透折射不发白浑）
        // 深色：0.18 + 0.14*L + 0.14*L^2（暗底 0.18 黑曜透亮，白底平滑压暗至 0.46 护白字）
        var veilA = isLight ? 0.66 : 0.18;
        var veilB = isLight ? -0.58 : 0.14;
        var veilC = isLight ? 0.16 : 0.14;
        var liftBias = isLight ? 0.015 : 0.020;
        var tintR = isLight ? 0.992 : 0.050;
        var tintG = isLight ? 0.994 : 0.055;
        var tintB = isLight ? 0.998 : 0.070;
        var pressGlowEffective = Math.Clamp(pressGlow, 0.0, 1.0) * (isLight ? 0.18 : 0.14);

        Params0 = new Point4D(w, h, halfW, halfH);
        Params1 = new Point4D(1.0 / w, 1.0 / h, innerHalfX, innerHalfY);
        Params2 = new Point4D(refract, dispersion, satDelta, veilA);
        Params3 = new Point4D(veilB, veilC, spec.EdgeDarken, liftBias);
        Params4 = new Point4D(tintR, tintG, tintB, spec.TopGloss);
        Params5 = new Point4D(r, 1.0 / bevel, pressGlowEffective, 0.0);
    }
}
