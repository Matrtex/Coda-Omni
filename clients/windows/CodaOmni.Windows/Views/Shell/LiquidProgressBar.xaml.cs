// iOS 26 液态玻璃自适应进度/音量条后台逻辑：144Hz 拖拽锁定、无黑边晶透液态胶囊与空歌提示联动。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class LiquidProgressBar : UserControl
{
    public static readonly DependencyProperty MinimumProperty =
        DependencyProperty.Register(nameof(Minimum), typeof(double), typeof(LiquidProgressBar),
            new PropertyMetadata(0.0, OnRangeChanged));

    public static readonly DependencyProperty MaximumProperty =
        DependencyProperty.Register(nameof(Maximum), typeof(double), typeof(LiquidProgressBar),
            new PropertyMetadata(100.0, OnRangeChanged));

    public static readonly DependencyProperty ValueProperty =
        DependencyProperty.Register(nameof(Value), typeof(double), typeof(LiquidProgressBar),
            new FrameworkPropertyMetadata(0.0, FrameworkPropertyMetadataOptions.BindsTwoWayByDefault, OnValueChanged));

    public static readonly DependencyProperty IsLightBackdropProperty =
        DependencyProperty.Register(nameof(IsLightBackdrop), typeof(bool), typeof(LiquidProgressBar),
            new PropertyMetadata(false, OnBackdropPolarityChanged));

    public static readonly DependencyProperty IsLiveCommitProperty =
        DependencyProperty.Register(nameof(IsLiveCommit), typeof(bool), typeof(LiquidProgressBar),
            new PropertyMetadata(false));

    public event Action? ScrubStarted;
    public event Action<double>? ScrubPreview;
    public event Action<double>? ScrubCommitted;
    public event Action? EmptyTrackClicked;

    private bool _isDragging;
    private double _dragValue;
    private double _lastMouseX;

    public double Minimum { get => (double)GetValue(MinimumProperty); set => SetValue(MinimumProperty, value); }
    public double Maximum { get => (double)GetValue(MaximumProperty); set => SetValue(MaximumProperty, value); }
    public double Value { get => (double)GetValue(ValueProperty); set => SetValue(ValueProperty, value); }
    public bool IsLightBackdrop { get => (bool)GetValue(IsLightBackdropProperty); set => SetValue(IsLightBackdropProperty, value); }
    public bool IsLiveCommit { get => (bool)GetValue(IsLiveCommitProperty); set => SetValue(IsLiveCommitProperty, value); }

    public LiquidProgressBar()
    {
        InitializeComponent();
        ApplyBackdropPolarity(false);
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible) UpdateVisualLayout();
        };
    }

    private static void OnRangeChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidProgressBar bar) bar.UpdateVisualLayout();
    }

    private static void OnValueChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidProgressBar bar && !bar._isDragging) bar.UpdateVisualLayout();
    }

    private static void OnBackdropPolarityChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidProgressBar bar) bar.ApplyBackdropPolarity((bool)e.NewValue);
    }

    /// 严格复用 LiquidGlassMaterial 深浅两套唯一光学参数驱动进度轨道与可拖拽液态玻璃胶囊（零独立材质常量）。
    public void ApplyBackdropPolarity(bool lightBackdrop)
    {
        var spec = LiquidGlassMaterial.GetSpec(lightBackdrop);
        RailBg.Background = lightBackdrop
            ? CreateFrozenBrush(0x24, 0x14, 0x15, 0x1C)
            : CreateFrozenBrush(0x3A, 0xFF, 0xFF, 0xFF);
        FillBar.Background = spec.ForegroundInkBrush;

        DropletGlassPill.Background = spec.StandaloneFaceBrush;
        DropletGlassPill.BorderBrush = spec.EdgeBrush;
        DropletGlassPill.BorderThickness = new Thickness(spec.EdgeThickness);
        DropletShadow.Background = CreateFrozenBrush(spec.ShadowPlateAlpha, 0x00, 0x00, 0x00);
        DropletDropShadow.BlurRadius = Math.Round(spec.ShadowBlurRadius * 0.42, 1);
        DropletDropShadow.ShadowDepth = Math.Round(spec.ShadowDepth * 0.35, 1);
        DropletDropShadow.Opacity = spec.ShadowOpacity;
        DropletTopSheen.Opacity = lightBackdrop ? 0.92 : 0.32;
    }

    /// 供自动化视觉验收强制展示按住拖拽态的 iOS 26 液态玻璃胶囊。
    public void SetPreviewScrubVisual(bool active, double previewRatio = 0.36)
    {
        if (active)
        {
            var width = Math.Max(1.0, RootTrackGrid.ActualWidth);
            var fillW = width * Math.Clamp(previewRatio, 0.0, 1.0);
            FillBar.Width = fillW;
            Canvas.SetLeft(WaterDroplet, Math.Clamp(fillW - WaterDroplet.Width * 0.5, -2, width - WaterDroplet.Width + 2));
            RailScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            FillScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            WaterDroplet.BeginAnimation(OpacityProperty, null);
            DropletScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            DropletScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            RailScale.ScaleY = 1.48;
            FillScale.ScaleY = 1.48;
            WaterDroplet.Opacity = 1.0;
            DropletScale.ScaleX = 1.0;
            DropletScale.ScaleY = 1.0;
        }
        else
        {
            RailScale.ScaleY = 1.0;
            FillScale.ScaleY = 1.0;
            WaterDroplet.Opacity = 0.0;
            DropletScale.ScaleX = 0.4;
            DropletScale.ScaleY = 0.4;
            UpdateVisualLayout();
        }
    }

    private void OnTrackSizeChanged(object sender, SizeChangedEventArgs e) => UpdateVisualLayout();

    private void UpdateVisualLayout()
    {
        var width = RootTrackGrid.ActualWidth;
        if (width <= 1) return;
        var span = Maximum - Minimum;
        if (span <= 0.0001)
        {
            FillBar.Width = 0;
            Canvas.SetLeft(WaterDroplet, -WaterDroplet.Width * 0.5);
            return;
        }
        var current = _isDragging ? _dragValue : Value;
        var ratio = Math.Clamp((current - Minimum) / span, 0.0, 1.0);
        var fillW = width * ratio;
        FillBar.Width = fillW;
        Canvas.SetLeft(WaterDroplet, Math.Clamp(fillW - WaterDroplet.Width * 0.5, -2, width - WaterDroplet.Width + 2));
    }

    private double ValueFromMouseX(double x)
    {
        var width = Math.Max(1.0, RootTrackGrid.ActualWidth);
        var ratio = Math.Clamp(x / width, 0.0, 1.0);
        return Minimum + ratio * Math.Max(0.0, Maximum - Minimum);
    }

    private void OnTrackMouseEnter(object sender, MouseEventArgs e)
    {
        if (_isDragging || Maximum - Minimum <= 0.0001) return;
        AnimateTrackThickness(1.36);
        AnimateDroplet(opacity: 0.92, scaleX: 0.58, scaleY: 0.72, durationMs: 220, spring: true);
    }

    private void OnTrackMouseLeave(object sender, MouseEventArgs e)
    {
        if (_isDragging) return;
        AnimateTrackThickness(1.0);
        AnimateDroplet(opacity: 0.0, scaleX: 0.4, scaleY: 0.4, durationMs: 180, spring: false);
    }

    private void OnTrackMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (Maximum - Minimum <= 0.0001)
        {
            EmptyTrackClicked?.Invoke();
            e.Handled = true;
            return;
        }

        var pos = e.GetPosition(RootTrackGrid);
        _lastMouseX = pos.X;
        _isDragging = true;
        _dragValue = ValueFromMouseX(pos.X);
        RootTrackGrid.CaptureMouse();
        ScrubStarted?.Invoke();
        // 使用 SetCurrentValue 更新显示值，严禁直接赋值 Value 破坏 OneWay 进度绑定导致播放时进度条静止
        if (IsLiveCommit) SetCurrentValue(ValueProperty, _dragValue);
        ScrubPreview?.Invoke(_dragValue);
        UpdateVisualLayout();

        // 点击瞬间以 iOS 26 弹簧舒展为完整晶透液态玻璃胶囊
        AnimateTrackThickness(1.50);
        AnimateDroplet(opacity: 1.0, scaleX: 1.02, scaleY: 1.02, durationMs: 220, spring: true);
        e.Handled = true;
    }

    private void OnTrackMouseMove(object sender, MouseEventArgs e)
    {
        if (!_isDragging) return;
        var pos = e.GetPosition(RootTrackGrid);
        var velocity = Math.Abs(pos.X - _lastMouseX);
        _lastMouseX = pos.X;
        _dragValue = ValueFromMouseX(pos.X);
        if (IsLiveCommit) SetCurrentValue(ValueProperty, _dragValue);
        ScrubPreview?.Invoke(_dragValue);
        UpdateVisualLayout();

        // 随拖动速度产生克制的液态拉伸弹性形变
        var stretchX = 1.0 + Math.Clamp(velocity * 0.012, 0.0, 0.16);
        var squashY = 1.0 - Math.Clamp(velocity * 0.006, 0.0, 0.09);
        DropletScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        DropletScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        DropletScale.ScaleX = stretchX;
        DropletScale.ScaleY = squashY;
    }

    private void OnTrackMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (!_isDragging) return;
        FinishDrag(commit: true);
        e.Handled = true;
    }

    private void OnTrackLostMouseCapture(object sender, MouseEventArgs e)
    {
        if (_isDragging) FinishDrag(commit: true);
    }

    private void FinishDrag(bool commit)
    {
        _isDragging = false;
        if (RootTrackGrid.IsMouseCaptured) RootTrackGrid.ReleaseMouseCapture();
        if (commit)
        {
            // SetCurrentValue 在更新本地预览值的同时完整保留 OneWay/TwoWay 数据绑定，松手后进度条持续随播放前进
            SetCurrentValue(ValueProperty, _dragValue);
            ScrubCommitted?.Invoke(_dragValue);
        }
        UpdateVisualLayout();

        if (IsMouseOver)
        {
            AnimateTrackThickness(1.36);
            AnimateDroplet(opacity: 0.92, scaleX: 0.58, scaleY: 0.72, durationMs: 200, spring: true);
        }
        else
        {
            AnimateTrackThickness(1.0);
            AnimateDroplet(opacity: 0.0, scaleX: 0.4, scaleY: 0.4, durationMs: 180, spring: false);
        }
    }

    private void AnimateTrackThickness(double targetScaleY)
    {
        var dur = TimeSpan.FromMilliseconds(220);
        var ease = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.24 };
        RailScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(targetScaleY, dur) { EasingFunction = ease });
        FillScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(targetScaleY, dur) { EasingFunction = ease });
    }

    private void AnimateDroplet(double opacity, double scaleX, double scaleY, double durationMs, bool spring)
    {
        var dur = TimeSpan.FromMilliseconds(durationMs);
        IEasingFunction ease = spring
            ? new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.38 }
            : new CubicEase { EasingMode = EasingMode.EaseOut };
        WaterDroplet.BeginAnimation(OpacityProperty, new DoubleAnimation(opacity, TimeSpan.FromMilliseconds(150)));
        DropletScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(scaleX, dur) { EasingFunction = ease });
        DropletScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(scaleY, dur) { EasingFunction = ease });
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
