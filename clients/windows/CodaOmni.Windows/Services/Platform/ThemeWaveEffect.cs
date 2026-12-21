// Windows Direct3D (ps_2_0) 全环境硬件/合成液态玻璃主题波纹 ShaderEffect 封装：将不规则水波折射与色散运算交由着色器执行。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Media3D;

namespace CodaOmni.Windows.Services;

public sealed class ThemeWaveEffect : ShaderEffect
{
    private static readonly PixelShader CompiledShader = new()
    {
        UriSource = new Uri("pack://application:,,,/Assets/Shaders/ThemeWaveEffect.ps", UriKind.Absolute)
    };

    public static readonly DependencyProperty InputProperty =
        RegisterPixelShaderSamplerProperty(nameof(Input), typeof(ThemeWaveEffect), 0);

    public static readonly DependencyProperty OldInputProperty =
        RegisterPixelShaderSamplerProperty(nameof(OldInput), typeof(ThemeWaveEffect), 1);

    public static readonly DependencyProperty Params0Property =
        DependencyProperty.Register(
            nameof(Params0),
            typeof(Point4D),
            typeof(ThemeWaveEffect),
            new UIPropertyMetadata(new Point4D(1280, 820, 1180, 18), PixelShaderConstantCallback(0)));

    public static readonly DependencyProperty Params1Property =
        DependencyProperty.Register(
            nameof(Params1),
            typeof(Point4D),
            typeof(ThemeWaveEffect),
            new UIPropertyMetadata(new Point4D(1.0 / 1280.0, 1.0 / 820.0, 0, 1), PixelShaderConstantCallback(1)));

    public static readonly DependencyProperty Params2Property =
        DependencyProperty.Register(
            nameof(Params2),
            typeof(Point4D),
            typeof(ThemeWaveEffect),
            new UIPropertyMetadata(new Point4D(1.0 / 108.0, 74, 18, 48), PixelShaderConstantCallback(2)));

    public static readonly DependencyProperty Params3Property =
        DependencyProperty.Register(
            nameof(Params3),
            typeof(Point4D),
            typeof(ThemeWaveEffect),
            new UIPropertyMetadata(new Point4D(1, 0, 1, 0), PixelShaderConstantCallback(3)));

    public static readonly DependencyProperty Params4Property =
        DependencyProperty.Register(
            nameof(Params4),
            typeof(Point4D),
            typeof(ThemeWaveEffect),
            new UIPropertyMetadata(new Point4D(1, 0, 0, 0), PixelShaderConstantCallback(4)));

    public ThemeWaveEffect()
    {
        PixelShader = CompiledShader;
        UpdateShaderValue(InputProperty);
        UpdateShaderValue(OldInputProperty);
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

    public Brush OldInput
    {
        get => (Brush)GetValue(OldInputProperty);
        set => SetValue(OldInputProperty, value);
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
}
