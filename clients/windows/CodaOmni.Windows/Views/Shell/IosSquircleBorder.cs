// Windows 原生可复用 iOS 连续圆角（Squircle）容器组件：使用 G² 超椭圆矢量曲线绘制背景、抗锯齿描边与子内容裁剪，彻底消除直角跳变与浅色黑边。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace CodaOmni.Windows.Views.Shell;

public sealed class IosSquircleBorder : Decorator
{
    public static readonly DependencyProperty CornerRadiusProperty =
        DependencyProperty.Register(
            nameof(CornerRadius),
            typeof(double),
            typeof(IosSquircleBorder),
            new FrameworkPropertyMetadata(14.0, FrameworkPropertyMetadataOptions.AffectsArrange | FrameworkPropertyMetadataOptions.AffectsRender));

    public static readonly DependencyProperty BackgroundProperty =
        DependencyProperty.Register(
            nameof(Background),
            typeof(Brush),
            typeof(IosSquircleBorder),
            new FrameworkPropertyMetadata(null, FrameworkPropertyMetadataOptions.AffectsRender));

    public static readonly DependencyProperty BorderBrushProperty =
        DependencyProperty.Register(
            nameof(BorderBrush),
            typeof(Brush),
            typeof(IosSquircleBorder),
            new FrameworkPropertyMetadata(null, FrameworkPropertyMetadataOptions.AffectsRender));

    public static readonly DependencyProperty BorderThicknessProperty =
        DependencyProperty.Register(
            nameof(BorderThickness),
            typeof(double),
            typeof(IosSquircleBorder),
            new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.AffectsRender));

    public static readonly DependencyProperty PaddingProperty =
        DependencyProperty.Register(
            nameof(Padding),
            typeof(Thickness),
            typeof(IosSquircleBorder),
            new FrameworkPropertyMetadata(new Thickness(0), FrameworkPropertyMetadataOptions.AffectsMeasure | FrameworkPropertyMetadataOptions.AffectsArrange));

    public static readonly DependencyProperty ClipContentProperty =
        DependencyProperty.Register(
            nameof(ClipContent),
            typeof(bool),
            typeof(IosSquircleBorder),
            new FrameworkPropertyMetadata(true, FrameworkPropertyMetadataOptions.AffectsArrange | FrameworkPropertyMetadataOptions.AffectsRender));

    public double CornerRadius
    {
        get => (double)GetValue(CornerRadiusProperty);
        set => SetValue(CornerRadiusProperty, value);
    }

    public Brush? Background
    {
        get => (Brush?)GetValue(BackgroundProperty);
        set => SetValue(BackgroundProperty, value);
    }

    public Brush? BorderBrush
    {
        get => (Brush?)GetValue(BorderBrushProperty);
        set => SetValue(BorderBrushProperty, value);
    }

    public double BorderThickness
    {
        get => (double)GetValue(BorderThicknessProperty);
        set => SetValue(BorderThicknessProperty, value);
    }

    public Thickness Padding
    {
        get => (Thickness)GetValue(PaddingProperty);
        set => SetValue(PaddingProperty, value);
    }

    public bool ClipContent
    {
        get => (bool)GetValue(ClipContentProperty);
        set => SetValue(ClipContentProperty, value);
    }

    public IosSquircleBorder()
    {
        SnapsToDevicePixels = false;
        UseLayoutRounding = false;
        RenderOptions.SetEdgeMode(this, EdgeMode.Unspecified);
    }

    private bool HasVisibleBorder =>
        BorderThickness > 0.01
        && BorderBrush is not null
        && BorderBrush is not SolidColorBrush { Color.A: 0 };

    private double EffectiveBorderInset => HasVisibleBorder ? BorderThickness : 0.0;

    protected override Size MeasureOverride(Size constraint)
    {
        var pad = Padding;
        var b = EffectiveBorderInset;
        var insetW = pad.Left + pad.Right + b * 2.0;
        var insetH = pad.Top + pad.Bottom + b * 2.0;
        if (Child is null) return new Size(insetW, insetH);
        var childConstraint = new Size(Math.Max(0, constraint.Width - insetW), Math.Max(0, constraint.Height - insetH));
        Child.Measure(childConstraint);
        return new Size(Child.DesiredSize.Width + insetW, Child.DesiredSize.Height + insetH);
    }

    protected override Size ArrangeOverride(Size arrangeSize)
    {
        var pad = Padding;
        var b = EffectiveBorderInset;
        var left = pad.Left + b;
        var top = pad.Top + b;
        var innerW = Math.Max(0, arrangeSize.Width - left - pad.Right - b);
        var innerH = Math.Max(0, arrangeSize.Height - top - pad.Bottom - b);

        if (Child is not null)
        {
            Child.Arrange(new Rect(left, top, innerW, innerH));
            if (ClipContent && arrangeSize.Width > 0.5 && arrangeSize.Height > 0.5 && CornerRadius > 0.05)
            {
                // 仅裁剪子元素而不对自身描边二次裁剪，避免 a*a 双重抗锯齿发灰或裁切描边外缘
                var childClip = Services.IosSquircleGeometry.Create(arrangeSize.Width, arrangeSize.Height, CornerRadius, inset: b);
                if (left > 0.01 || top > 0.01)
                {
                    var shifted = childClip.Clone();
                    shifted.Transform = new TranslateTransform(-left, -top);
                    shifted.Freeze();
                    Child.Clip = shifted;
                }
                else
                {
                    Child.Clip = childClip;
                }
            }
            else
            {
                Child.Clip = null;
            }
        }

        Clip = null;
        return arrangeSize;
    }

    protected override void OnRender(DrawingContext dc)
    {
        var w = ActualWidth;
        var h = ActualHeight;
        if (w <= 0.5 || h <= 0.5) return;

        if (Background is not null && Background is not SolidColorBrush { Color.A: 0 })
        {
            var fillGeo = Services.IosSquircleGeometry.Create(w, h, CornerRadius);
            dc.DrawGeometry(Background, null, fillGeo);
        }

        if (HasVisibleBorder && BorderBrush is not null)
        {
            var halfStroke = BorderThickness * 0.5;
            var strokeGeo = Services.IosSquircleGeometry.Create(w, h, CornerRadius, inset: halfStroke);
            var pen = new Pen(BorderBrush, BorderThickness) { LineJoin = PenLineJoin.Round };
            pen.Freeze();
            dc.DrawGeometry(null, pen, strokeGeo);
        }
    }
}
