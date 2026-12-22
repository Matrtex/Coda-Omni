// 正在播放三柱律动声波后台逻辑：仅在可见且处于播放态时启动 60fps 错相 SineEase 动画，暂停或隐藏即刻卸载动画零后台耗电。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace CodaOmni.Windows.Views.Shell;

public partial class NowPlayingWaveIndicator : UserControl
{
    private static readonly SolidColorBrush DefaultAccentTint = CreateFrozenBrush(0xFF, 0xFA, 0x2D, 0x48);

    public static readonly DependencyProperty IsActiveProperty =
        DependencyProperty.Register(nameof(IsActive), typeof(bool), typeof(NowPlayingWaveIndicator),
            new PropertyMetadata(false, OnVisualStateChanged));

    public static readonly DependencyProperty TintProperty =
        DependencyProperty.Register(nameof(Tint), typeof(Brush), typeof(NowPlayingWaveIndicator),
            new PropertyMetadata(DefaultAccentTint, OnTintChanged));

    private bool _running;

    public bool IsActive
    {
        get => (bool)GetValue(IsActiveProperty);
        set => SetValue(IsActiveProperty, value);
    }

    public Brush Tint
    {
        get => (Brush)GetValue(TintProperty);
        set => SetValue(TintProperty, value);
    }

    public NowPlayingWaveIndicator()
    {
        InitializeComponent();
        ApplyTint(DefaultAccentTint);
        Loaded += (_, _) => SyncAnimation();
        IsVisibleChanged += (_, _) => SyncAnimation();
        Unloaded += (_, _) => StopAnimations(resetRestPose: false);
    }

    private static void OnVisualStateChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is NowPlayingWaveIndicator wave) wave.SyncAnimation();
    }

    private static void OnTintChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is NowPlayingWaveIndicator wave) wave.ApplyTint(e.NewValue as Brush ?? DefaultAccentTint);
    }

    private void ApplyTint(Brush brush)
    {
        Bar1Rect.Background = brush;
        Bar2Rect.Background = brush;
        Bar3Rect.Background = brush;
    }

    private void SyncAnimation()
    {
        var shouldRun = IsActive && IsVisible && IsLoaded;
        if (shouldRun)
        {
            if (_running) return;
            _running = true;
            StartBarAnim(Bar1Scale, 0.28, 0.98, 390, 0);
            StartBarAnim(Bar2Scale, 0.40, 1.00, 320, 110);
            StartBarAnim(Bar3Scale, 0.24, 0.90, 430, 60);
        }
        else
        {
            StopAnimations(resetRestPose: true);
        }
    }

    private void StopAnimations(bool resetRestPose)
    {
        if (!_running && !resetRestPose) return;
        _running = false;
        Bar1Scale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        Bar2Scale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        Bar3Scale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        if (resetRestPose)
        {
            Bar1Scale.ScaleY = 0.34;
            Bar2Scale.ScaleY = 0.58;
            Bar3Scale.ScaleY = 0.40;
        }
    }

    private static void StartBarAnim(ScaleTransform target, double from, double to, int ms, int beginMs)
    {
        var anim = new DoubleAnimation(from, to, TimeSpan.FromMilliseconds(ms))
        {
            AutoReverse = true,
            RepeatBehavior = RepeatBehavior.Forever,
            BeginTime = TimeSpan.FromMilliseconds(beginMs),
            EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut }
        };
        Timeline.SetDesiredFrameRate(anim, 60);
        target.BeginAnimation(ScaleTransform.ScaleYProperty, anim);
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
