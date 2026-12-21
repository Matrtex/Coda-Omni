// Windows Direct3D (ps_2_0) 全应用统一浅色液态玻璃透镜 ShaderEffect 封装：严格从 LiquidGlassMaterial.LightSpec 读取唯一光学折射参数。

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
            new UIPropertyMetadata(new Point4D(860, 62, 430, 31), PixelShaderConstantCallback(0)));

    public static readonly DependencyProperty Params1Property =
        DependencyProperty.Register(
            nameof(Params1),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(1.0 / 860.0, 1.0 / 62.0, 399.0, 0.0), PixelShaderConstantCallback(1)));

    public static readonly DependencyProperty Params2Property =
        DependencyProperty.Register(
            nameof(Params2),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(26.0, 2.8, 1.28, 0.44), PixelShaderConstantCallback(2)));

    public static readonly DependencyProperty Params3Property =
        DependencyProperty.Register(
            nameof(Params3),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(0.58, 0.36, 0.34, 1.0 / 12.5), PixelShaderConstantCallback(3)));

    public static readonly DependencyProperty Params4Property =
        DependencyProperty.Register(
            nameof(Params4),
            typeof(Point4D),
            typeof(LightLiquidGlassEffect),
            new UIPropertyMetadata(new Point4D(31.0, 0.022, 0.22, 0.0), PixelShaderConstantCallback(4)));

    public LightLiquidGlassEffect()
    {
        PixelShader = CompiledShader;
        UpdateShaderValue(InputProperty);
        UpdateShaderValue(Params0Property);
        UpdateShaderValue(Params1Property);
        UpdateShaderValue(Params2Property);
        UpdateShaderValue(Params3Property);
        UpdateShaderValue(Params4Property);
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

    /// 绑定任意圆角矩形、胶囊或正圆的几何尺寸，所有光学物理常量统一取自 LiquidGlassMaterial.LightSpec。
    public void UpdateBounds(double width, double height, double cornerRadius = -1.0)
    {
        var spec = LiquidGlassMaterial.LightSpec;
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

        // 小尺寸球/胶囊按几何直径与基准高度(62px)等比缩放曲面厚度与位移像素，确保折射弧度与底部播放胶囊完全一致
        var geomScale = Math.Clamp(minDim / spec.ReferenceMinDimPx, 0.35, 1.0);
        var bevel = Math.Max(3.5, spec.BevelPx * geomScale);
        var refract = spec.RefractPx * geomScale;
        var ca = spec.ChromaticAberrationPx * geomScale;

        Params0 = new Point4D(w, h, halfW, halfH);
        Params1 = new Point4D(1.0 / w, 1.0 / h, innerHalfX, innerHalfY);
        Params2 = new Point4D(refract, ca, spec.CenterSaturation, spec.EdgeSaturationBoost);
        Params3 = new Point4D(spec.CenterVeil, spec.EdgeVeilDrop, spec.RimGloss, 1.0 / bevel);
        Params4 = new Point4D(r, spec.LensMagnification, spec.DarkLiftGain, 0.0);
    }
}
