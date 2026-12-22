// 卡片液态玻璃悬浮播控按钮后台逻辑：复用全应用唯一 LiquidGlassSurface 与深浅光学参数、实时折射卡片封面、独立弹性悬停与三柱律动声波。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class CardPlayButton : UserControl
{
    public static readonly DependencyProperty IsPlayingActiveProperty =
        DependencyProperty.Register(nameof(IsPlayingActive), typeof(bool), typeof(CardPlayButton),
            new PropertyMetadata(false, OnPlayingActiveChanged));

    public static readonly DependencyProperty IsLightThemeProperty =
        DependencyProperty.Register(nameof(IsLightTheme), typeof(bool), typeof(CardPlayButton),
            new PropertyMetadata(false, OnThemeChanged));

    public static readonly DependencyProperty BackdropSourceProperty =
        DependencyProperty.Register(nameof(BackdropSource), typeof(FrameworkElement), typeof(CardPlayButton),
            new PropertyMetadata(null, OnBackdropSourceChanged));

    public event RoutedEventHandler? PlayClicked;

    private bool _pressed;

    public bool IsPlayingActive
    {
        get => (bool)GetValue(IsPlayingActiveProperty);
        set => SetValue(IsPlayingActiveProperty, value);
    }

    public bool IsLightTheme
    {
        get => (bool)GetValue(IsLightThemeProperty);
        set => SetValue(IsLightThemeProperty, value);
    }

    public FrameworkElement? BackdropSource
    {
        get => (FrameworkElement?)GetValue(BackdropSourceProperty);
        set => SetValue(BackdropSourceProperty, value);
    }

    public CardPlayButton()
    {
        InitializeComponent();
        ApplyUnifiedGlassTheme(false);
        Loaded += (_, _) =>
        {
            ApplyUnifiedGlassTheme(IsLightTheme);
            EnsureBackdropBound();
        };
        Unloaded += (_, _) => StopWaveAnimations();
    }

    private FrameworkElement? ResolveBackdropElement()
    {
        if (BackdropSource is not null) return BackdropSource;
        // 自动定位所在卡片封面容器（首个同级底层背景元素），零环路实现与底部播放胶囊一致的实时封面光学折射
        DependencyObject? cur = this;
        while (cur is not null)
        {
            var parent = VisualTreeHelper.GetParent(cur);
            if (parent is Grid grid && VisualTreeHelper.GetChildrenCount(grid) >= 2 &&
                VisualTreeHelper.GetChild(grid, 0) is FrameworkElement firstChild &&
                !ReferenceEquals(firstChild, cur) && !IsAncestorOfSelf(firstChild))
            {
                return firstChild;
            }
            cur = parent;
        }
        return null;
    }

    private bool IsAncestorOfSelf(DependencyObject candidate)
    {
        DependencyObject? cur = this;
        while (cur is not null)
        {
            if (ReferenceEquals(cur, candidate)) return true;
            cur = VisualTreeHelper.GetParent(cur);
        }
        return false;
    }

    private void EnsureBackdropBound()
    {
        if (ResolveBackdropElement() is { } src)
        {
            ButtonGlass.BackdropSource = src;
            ButtonGlass.SyncBackdrop(src);
        }
    }

    private static void OnPlayingActiveChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is CardPlayButton btn) btn.SyncWaveVisual((bool)e.NewValue);
    }

    private static void OnThemeChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is CardPlayButton btn) btn.ApplyUnifiedGlassTheme((bool)e.NewValue);
    }

    private static void OnBackdropSourceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is CardPlayButton btn) btn.ButtonGlass.BackdropSource = e.NewValue as FrameworkElement;
    }

    private void ApplyUnifiedGlassTheme(bool isLight)
    {
        ButtonGlass.IsLightTheme = isLight;
        var ink = LiquidGlassMaterial.GetSpec(isLight).ForegroundInkBrush;
        PlayTriangle.Tint = ink;
        EqBar1Rect.Background = ink;
        EqBar2Rect.Background = ink;
        EqBar3Rect.Background = ink;
    }

    private void SyncWaveVisual(bool active)
    {
        PlayTriangle.Visibility = active ? Visibility.Collapsed : Visibility.Visible;
        EqWaveHost.Visibility = active ? Visibility.Visible : Visibility.Collapsed;
        if (active)
        {
            StartWaveAnimations();
        }
        else
        {
            StopWaveAnimations();
        }
    }

    private void StartWaveAnimations()
    {
        StartBarAnim(EqBar1, 0.30, 1.00, 390, 0);
        StartBarAnim(EqBar2, 0.42, 0.96, 320, 110);
        StartBarAnim(EqBar3, 0.26, 0.92, 430, 60);
    }

    private void StopWaveAnimations()
    {
        EqBar1.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        EqBar2.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        EqBar3.BeginAnimation(ScaleTransform.ScaleYProperty, null);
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

    private void OnBtnMouseEnter(object sender, MouseEventArgs e)
    {
        EnsureBackdropBound();
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.44 };
        var dur = TimeSpan.FromMilliseconds(240);
        BtnScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.16, dur) { EasingFunction = spring });
        BtnScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.16, dur) { EasingFunction = spring });
        TriangleScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.10, dur) { EasingFunction = spring });
        TriangleScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.10, dur) { EasingFunction = spring });
    }

    private void OnBtnMouseLeave(object sender, MouseEventArgs e)
    {
        _pressed = false;
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(200);
        BtnScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        BtnScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        TriangleScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        TriangleScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
    }

    private void OnBtnMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        _pressed = true;
        e.Handled = true;
        var dur = TimeSpan.FromMilliseconds(95);
        BtnScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.90, dur));
        BtnScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.90, dur));
    }

    private void OnBtnMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (!_pressed || e.ChangedButton != MouseButton.Left) return;
        _pressed = false;
        e.Handled = true;
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.36 };
        var target = IsMouseOver ? 1.16 : 1.0;
        var dur = TimeSpan.FromMilliseconds(220);
        BtnScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(target, dur) { EasingFunction = spring });
        BtnScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(target, dur) { EasingFunction = spring });
        PlayClicked?.Invoke(this, new RoutedEventArgs());
    }
}
