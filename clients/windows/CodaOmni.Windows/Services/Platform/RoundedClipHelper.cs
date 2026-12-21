// Windows 原生 iOS 连续圆角（Squircle）无黑边矢量裁剪附加属性：统一采用 G² 超椭圆曲线裁剪封面与控件，彻底消除黑边与曲率锯齿。

using System.Windows;

namespace CodaOmni.Windows.Services;

public static class RoundedClipHelper
{
    public static readonly DependencyProperty CornerRadiusProperty =
        DependencyProperty.RegisterAttached(
            "CornerRadius",
            typeof(double),
            typeof(RoundedClipHelper),
            new PropertyMetadata(0.0, OnCornerRadiusChanged));

    public static double GetCornerRadius(DependencyObject obj) => (double)obj.GetValue(CornerRadiusProperty);
    public static void SetCornerRadius(DependencyObject obj, double value) => obj.SetValue(CornerRadiusProperty, value);

    private static void OnCornerRadiusChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not FrameworkElement fe) return;
        fe.SizeChanged -= OnElementSizeChanged;
        fe.Loaded -= OnElementLoaded;
        if ((double)e.NewValue > 0.0)
        {
            fe.SizeChanged += OnElementSizeChanged;
            fe.Loaded += OnElementLoaded;
            ApplyClip(fe);
        }
        else
        {
            fe.Clip = null;
        }
    }

    private static void OnElementLoaded(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement fe) ApplyClip(fe);
    }

    private static void OnElementSizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (sender is FrameworkElement fe) ApplyClip(fe);
    }

    private static void ApplyClip(FrameworkElement fe)
    {
        var r = GetCornerRadius(fe);
        var w = fe.ActualWidth;
        var h = fe.ActualHeight;
        if (r <= 0.0 || w <= 0.5 || h <= 0.5) return;

        var clamped = Math.Min(r, Math.Min(w, h) * 0.5);
        fe.Clip = IosSquircleGeometry.Create(w, h, clamped);
    }
}
