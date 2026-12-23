// iOS 26 晶透液态玻璃自适应进度/音量条后台逻辑：精确边缘齐平几何（100% 满轨零露尾）、弹性液珠折射胶囊与 144Hz 拖拽锁定。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class LiquidProgressBar : UserControl
{
    public const double RestBeadWidth = 11.0;
    public const double RestBeadHeight = 11.0;
    public const double HoverBeadWidth = 14.0;
    public const double HoverBeadHeight = 12.0;
    public const double DragCapsuleWidth = 22.0;
    public const double DragCapsuleHeight = 14.0;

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

    public static readonly DependencyProperty AlwaysShowThumbProperty =
        DependencyProperty.Register(nameof(AlwaysShowThumb), typeof(bool), typeof(LiquidProgressBar),
            new PropertyMetadata(false, OnAlwaysShowThumbChanged));

    public static readonly DependencyProperty SlimIdleModeProperty =
        DependencyProperty.Register(nameof(SlimIdleMode), typeof(bool), typeof(LiquidProgressBar),
            new PropertyMetadata(false, OnTrackStyleModeChanged));

    public static readonly DependencyProperty ApplePillVolumeModeProperty =
        DependencyProperty.Register(nameof(ApplePillVolumeMode), typeof(bool), typeof(LiquidProgressBar),
            new PropertyMetadata(false, OnTrackStyleModeChanged));

    public event Action? ScrubStarted;
    public event Action<double>? ScrubPreview;
    public event Action<double>? ScrubCommitted;
    public event Action? EmptyTrackClicked;

    private bool _isDragging;
    private double _dragValue;
    private double _lastMouseX;
    private double _targetThumbW = RestBeadWidth;
    private double _targetThumbH = RestBeadHeight;
    private readonly RectangleGeometry _fillClip = new(new Rect(0, 0, 0, 4), 2, 2);

    public double Minimum { get => (double)GetValue(MinimumProperty); set => SetValue(MinimumProperty, value); }
    public double Maximum { get => (double)GetValue(MaximumProperty); set => SetValue(MaximumProperty, value); }
    public double Value { get => (double)GetValue(ValueProperty); set => SetValue(ValueProperty, value); }
    public bool IsLightBackdrop { get => (bool)GetValue(IsLightBackdropProperty); set => SetValue(IsLightBackdropProperty, value); }
    public bool IsLiveCommit { get => (bool)GetValue(IsLiveCommitProperty); set => SetValue(IsLiveCommitProperty, value); }
    public bool AlwaysShowThumb { get => (bool)GetValue(AlwaysShowThumbProperty); set => SetValue(AlwaysShowThumbProperty, value); }
    public bool SlimIdleMode { get => (bool)GetValue(SlimIdleModeProperty); set => SetValue(SlimIdleModeProperty, value); }
    public bool ApplePillVolumeMode { get => (bool)GetValue(ApplePillVolumeModeProperty); set => SetValue(ApplePillVolumeModeProperty, value); }

    public LiquidProgressBar()
    {
        InitializeComponent();
        FillBar.Clip = _fillClip;
        ApplyBackdropPolarity(false);
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible) UpdateVisualLayout();
        };
        Loaded += (_, _) =>
        {
            ApplyThumbVisualState(instant: true);
            UpdateVisualLayout();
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

    private static void OnAlwaysShowThumbChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidProgressBar bar)
        {
            bar.ApplyThumbVisualState(instant: true);
            bar.UpdateVisualLayout();
        }
    }

    private static void OnTrackStyleModeChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is LiquidProgressBar bar)
        {
            var h = bar.ApplePillVolumeMode ? 5.6 : (bar.SlimIdleMode ? 2.4 : 4.0);
            var r = new CornerRadius(h * 0.5);
            bar.RailBg.Height = h;
            bar.RailBg.CornerRadius = r;
            bar.FillBar.Height = h;
            bar.FillBar.CornerRadius = r;
            bar.ApplyThumbVisualState(instant: true);
            bar.UpdateVisualLayout();
        }
    }

    /// 供测试与视图调用，精准计算任意比例下的滑珠左缘与填充轨宽度：0% 左缘齐平 0，100% 右缘严丝合缝齐平 trackWidth，绝不露黑尾。
    public static (double ThumbLeft, double FillWidth) ComputeThumbGeometry(
        double trackWidth,
        double ratio,
        double thumbVisualWidth,
        bool thumbVisible)
    {
        if (trackWidth <= 0.5) return (0.0, 0.0);
        var r = Math.Clamp(ratio, 0.0, 1.0);
        var clampedThumb = Math.Clamp(thumbVisualWidth, 0.0, trackWidth);
        var travel = Math.Max(0.0, trackWidth - clampedThumb);
        var thumbLeft = travel * r;

        double fillWidth;
        if (!thumbVisible)
        {
            fillWidth = trackWidth * r;
        }
        else if (r <= 0.0001)
        {
            fillWidth = 0.0;
        }
        else if (r >= 0.9999)
        {
            fillWidth = trackWidth;
        }
        else
        {
            // 填充轨精准终止在晶透玻璃滑珠正中，透过胶囊直接看到明暗两段轨道在透镜内折射过渡
            fillWidth = Math.Clamp(thumbLeft + clampedThumb * 0.5, 0.0, trackWidth);
        }
        return (Math.Round(thumbLeft, 2), Math.Round(fillWidth, 2));
    }

    /// 严格复用 LiquidGlassMaterial 深浅两套统一滑块透镜光学基准驱动轨道与晶透折射胶囊。
    public void ApplyBackdropPolarity(bool lightBackdrop)
    {
        var lens = LiquidGlassMaterial.GetSliderLensSpec(lightBackdrop);
        RailBg.Background = lens.RailTrackBrush;
        FillBar.Background = lens.FillTrackBrush;

        DropletGlassPill.Background = lens.BodyBrush;
        DropletGlassPill.BorderBrush = lens.FresnelEdgeBrush;
        DropletOuterRim.BorderBrush = lens.OuterRimBrush;
        DropletTopSheen.Background = lens.TopSheenBrush;
        DropletBottomCaustic.Background = lens.BottomCausticBrush;
        DropletShadow.Background = CreateFrozenBrush(lens.ShadowPlateAlpha, 0x00, 0x00, 0x00);
        DropletDropShadow.BlurRadius = lens.ShadowBlurRadius;
        DropletDropShadow.ShadowDepth = lens.ShadowDepth;
        DropletDropShadow.Opacity = lens.ShadowOpacity;
    }

    /// 供自动化视觉验收强制展示悬停或按住拖拽态（SlimIdleMode 下悬停呈现 Apple Music 圆润胶囊厚轨）。
    private void SetFillVisualWidth(double fillW)
    {
        var h = Math.Max(1.0, FillBar.Height);
        var w = Math.Max(0.0, fillW);
        var r = h * 0.5;
        _fillClip.Rect = new Rect(0, 0, w, h);
        _fillClip.RadiusX = r;
        _fillClip.RadiusY = r;
    }

    public void SetPreviewScrubVisual(bool active, double previewRatio = 0.36)
    {
        if (active)
        {
            if (SlimIdleMode)
            {
                _targetThumbW = RestBeadWidth;
                _targetThumbH = RestBeadHeight;
                ApplyThumbDimensionsInstant(RestBeadWidth, RestBeadHeight, opacity: 0.0);
                RailScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                FillScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                RailScale.ScaleY = 2.15;
                FillScale.ScaleY = 2.15;
                var width = Math.Max(1.0, RootTrackGrid.ActualWidth);
                var (_, fillW) = ComputeThumbGeometry(width, previewRatio, RestBeadWidth, thumbVisible: false);
                SetFillVisualWidth(fillW);
            }
            else
            {
                _targetThumbW = DragCapsuleWidth;
                _targetThumbH = DragCapsuleHeight;
                ApplyThumbDimensionsInstant(DragCapsuleWidth, DragCapsuleHeight, opacity: 1.0);
                RailScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                FillScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                RailScale.ScaleY = 1.48;
                FillScale.ScaleY = 1.48;
                var width = Math.Max(1.0, RootTrackGrid.ActualWidth);
                var (left, fillW) = ComputeThumbGeometry(width, previewRatio, DragCapsuleWidth, thumbVisible: true);
                SetFillVisualWidth(fillW);
                DropletTranslate.X = left;
            }
        }
        else
        {
            RailScale.ScaleY = 1.0;
            FillScale.ScaleY = 1.0;
            ApplyThumbVisualState(instant: true);
            UpdateVisualLayout();
        }
    }

    private void OnTrackSizeChanged(object sender, SizeChangedEventArgs e) => UpdateVisualLayout();

    private bool IsThumbVisuallyShown => AlwaysShowThumb || _isDragging || (!SlimIdleMode && !ApplePillVolumeMode && IsMouseOver);

    private void UpdateVisualLayout()
    {
        var width = RootTrackGrid.ActualWidth;
        if (width <= 1) return;
        var span = Maximum - Minimum;
        if (span <= 0.0001)
        {
            SetFillVisualWidth(0);
            DropletTranslate.X = 0;
            return;
        }
        var current = _isDragging ? _dragValue : Value;
        var ratio = Math.Clamp((current - Minimum) / span, 0.0, 1.0);
        var (thumbLeft, fillW) = ComputeThumbGeometry(width, ratio, _targetThumbW, IsThumbVisuallyShown);
        SetFillVisualWidth(fillW);
        DropletTranslate.BeginAnimation(TranslateTransform.XProperty, null);
        DropletTranslate.X = thumbLeft;
    }

    private double ValueFromMouseX(double x)
    {
        var width = Math.Max(1.0, RootTrackGrid.ActualWidth);
        var span = Math.Max(0.0, Maximum - Minimum);
        if (span <= 0.0001) return Minimum;

        // 当滑珠常显或拖拽中，以滑珠有效可移动中心区间映射 0..1，点左端轻松归零、点右端精准拉满 100%
        var half = Math.Min(_targetThumbW * 0.5, width * 0.45);
        var usable = Math.Max(1.0, width - half * 2.0);
        var ratio = Math.Clamp((x - half) / usable, 0.0, 1.0);
        return Minimum + ratio * span;
    }

    private void ApplyThumbVisualState(bool instant)
    {
        double targetW;
        double targetH;
        double targetOpacity;
        double targetTrackScaleY;

        if (_isDragging)
        {
            targetW = DragCapsuleWidth;
            targetH = DragCapsuleHeight;
            targetOpacity = ApplePillVolumeMode ? 0.0 : 1.0;
            targetTrackScaleY = ApplePillVolumeMode ? 1.24 : (SlimIdleMode ? 2.15 : 1.48);
        }
        else if (IsMouseOver && Maximum - Minimum > 0.0001)
        {
            targetW = HoverBeadWidth;
            targetH = HoverBeadHeight;
            // SlimIdleMode / ApplePillVolumeMode：悬停呈现 Apple Music 饱满圆润胶囊轨，干净利落无突兀滑珠遮挡
            targetOpacity = (SlimIdleMode || ApplePillVolumeMode) ? 0.0 : 1.0;
            targetTrackScaleY = ApplePillVolumeMode ? 1.16 : (SlimIdleMode ? 2.08 : 1.32);
        }
        else if (AlwaysShowThumb)
        {
            targetW = RestBeadWidth;
            targetH = RestBeadHeight;
            targetOpacity = 0.96;
            targetTrackScaleY = 1.0;
        }
        else
        {
            targetW = RestBeadWidth;
            targetH = RestBeadHeight;
            targetOpacity = 0.0;
            targetTrackScaleY = 1.0;
        }

        _targetThumbW = targetW;
        _targetThumbH = targetH;

        if (instant)
        {
            ApplyThumbDimensionsInstant(targetW, targetH, targetOpacity);
            RailScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            FillScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            RailScale.ScaleY = targetTrackScaleY;
            FillScale.ScaleY = targetTrackScaleY;
            UpdateVisualLayout();
            return;
        }

        AnimateTrackThickness(targetTrackScaleY);
        AnimateThumbDimensions(targetW, targetH, targetOpacity, spring: _isDragging || IsMouseOver);
        SyncThumbPositionAnimated(spring: _isDragging || IsMouseOver);
    }

    private void SyncThumbPositionAnimated(bool spring)
    {
        var width = RootTrackGrid.ActualWidth;
        var span = Maximum - Minimum;
        if (width <= 1 || span <= 0.0001) return;
        var current = _isDragging ? _dragValue : Value;
        var ratio = Math.Clamp((current - Minimum) / span, 0.0, 1.0);
        var (thumbLeft, fillW) = ComputeThumbGeometry(width, ratio, _targetThumbW, IsThumbVisuallyShown);
        SetFillVisualWidth(fillW);

        var dur = TimeSpan.FromMilliseconds(spring ? 220 : 180);
        IEasingFunction ease = spring
            ? new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.24 }
            : new CubicEase { EasingMode = EasingMode.EaseOut };
        DropletTranslate.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(thumbLeft, dur) { EasingFunction = ease });
    }

    private void ApplyThumbDimensionsInstant(double w, double h, double opacity)
    {
        WaterDroplet.BeginAnimation(WidthProperty, null);
        WaterDroplet.BeginAnimation(HeightProperty, null);
        WaterDroplet.BeginAnimation(OpacityProperty, null);
        DropletScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        DropletScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        WaterDroplet.Width = w;
        WaterDroplet.Height = h;
        WaterDroplet.Opacity = opacity;
        DropletScale.ScaleX = 1.0;
        DropletScale.ScaleY = 1.0;
        UpdateThumbCornerRadii(h);
    }

    private void UpdateThumbCornerRadii(double h)
    {
        var r = Math.Max(4.0, h * 0.5);
        DropletOuterRim.CornerRadius = new CornerRadius(r);
        DropletGlassPill.CornerRadius = new CornerRadius(Math.Max(3.5, r - 0.5));
        DropletShadow.CornerRadius = new CornerRadius(Math.Max(3.5, r - 0.5));
        DropletTopSheen.Height = Math.Clamp(h * 0.30, 2.8, 4.2);
        DropletTopSheen.CornerRadius = new CornerRadius(DropletTopSheen.Height * 0.5);
    }

    private void OnTrackMouseEnter(object sender, MouseEventArgs e)
    {
        if (_isDragging || Maximum - Minimum <= 0.0001) return;
        ApplyThumbVisualState(instant: false);
    }

    private void OnTrackMouseLeave(object sender, MouseEventArgs e)
    {
        if (_isDragging) return;
        ApplyThumbVisualState(instant: false);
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
        _targetThumbW = DragCapsuleWidth;
        _targetThumbH = DragCapsuleHeight;
        _dragValue = ValueFromMouseX(pos.X);
        RootTrackGrid.CaptureMouse();
        ScrubStarted?.Invoke();
        // 使用 SetCurrentValue 更新显示值，严禁直接赋值 Value 破坏 OneWay 进度绑定导致播放时进度条静止
        if (IsLiveCommit) SetCurrentValue(ValueProperty, _dragValue);
        ScrubPreview?.Invoke(_dragValue);
        ApplyThumbVisualState(instant: false);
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
        var stretchX = 1.0 + Math.Clamp(velocity * 0.011, 0.0, 0.14);
        var squashY = 1.0 - Math.Clamp(velocity * 0.005, 0.0, 0.08);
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
            SetCurrentValue(ValueProperty, _dragValue);
            ScrubCommitted?.Invoke(_dragValue);
        }
        ApplyThumbVisualState(instant: false);
    }

    private void AnimateTrackThickness(double targetScaleY)
    {
        var dur = TimeSpan.FromMilliseconds(210);
        var ease = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.22 };
        RailScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(targetScaleY, dur) { EasingFunction = ease });
        FillScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(targetScaleY, dur) { EasingFunction = ease });
    }

    private void AnimateThumbDimensions(double targetW, double targetH, double opacity, bool spring)
    {
        UpdateThumbCornerRadii(targetH);
        var dur = TimeSpan.FromMilliseconds(spring ? 220 : 180);
        IEasingFunction ease = spring
            ? new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.34 }
            : new CubicEase { EasingMode = EasingMode.EaseOut };
        WaterDroplet.BeginAnimation(OpacityProperty, new DoubleAnimation(opacity, TimeSpan.FromMilliseconds(150)));
        WaterDroplet.BeginAnimation(WidthProperty, new DoubleAnimation(targetW, dur) { EasingFunction = ease });
        WaterDroplet.BeginAnimation(HeightProperty, new DoubleAnimation(targetH, dur) { EasingFunction = ease });
        DropletScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        DropletScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
