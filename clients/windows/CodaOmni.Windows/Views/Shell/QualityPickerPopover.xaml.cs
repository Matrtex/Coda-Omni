// 正在播放页弹性音质切换浮层后台逻辑：复用全应用唯一 LiquidGlassSurface（深浅参数同步底部胶囊 + 实时舞台光幕取景折射）。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class QualityPickerPopover : UserControl
{
    public event Action<string>? QualitySelected;
    public event Action<bool>? OpenStateChanged;

    private int _animGen;
    public bool IsOpen { get; private set; }

    public QualityPickerPopover()
    {
        InitializeComponent();
        ApplyUnifiedGlassTheme(false);
    }

    public void Toggle(string currentQuality, bool lightBackdrop, FrameworkElement? backdropSource = null)
    {
        if (IsOpen) Close();
        else Open(currentQuality, lightBackdrop, backdropSource, instant: false);
    }

    public void Open(string currentQuality, bool lightBackdrop, FrameworkElement? backdropSource = null, bool instant = false)
    {
        ApplyUnifiedGlassTheme(lightBackdrop);
        UpdateActiveDot(currentQuality);
        IsOpen = true;
        var gen = ++_animGen;
        PopoverGlass.SuspendBackdropSync = false;
        PopoverCard.BeginAnimation(OpacityProperty, null);
        CardScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        CardScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        CardTranslate.BeginAnimation(TranslateTransform.YProperty, null);
        CardScale.ScaleX = 1.0;
        CardScale.ScaleY = 1.0;
        CardTranslate.Y = 0.0;
        PopoverCard.Opacity = instant ? 1.0 : 0.0;
        Visibility = Visibility.Visible;
        UpdateLayout();
        if (backdropSource is not null) PopoverGlass.SyncBackdrop(backdropSource);
        OpenStateChanged?.Invoke(true);

        if (instant) return;

        PopoverGlass.SuspendBackdropSync = true;
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.34 };
        var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(280);
        var scaleYAnim = new DoubleAnimation(0.86, 1.0, dur) { EasingFunction = spring };
        scaleYAnim.Completed += (_, _) =>
        {
            if (_animGen == gen && IsOpen)
            {
                PopoverGlass.SuspendBackdropSync = false;
                if (backdropSource is not null) PopoverGlass.SyncBackdrop(backdropSource);
            }
        };
        PopoverCard.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(180)) { EasingFunction = fade });
        CardScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.86, 1.0, dur) { EasingFunction = spring });
        CardScale.BeginAnimation(ScaleTransform.ScaleYProperty, scaleYAnim);
        CardTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(-10.0, 0.0, dur) { EasingFunction = spring });
    }

    public void Close(bool instant = false)
    {
        if (!IsOpen && Visibility != Visibility.Visible) return;
        IsOpen = false;
        var gen = ++_animGen;
        if (instant)
        {
            PopoverGlass.SuspendBackdropSync = false;
            PopoverCard.Opacity = 0.0;
            Visibility = Visibility.Collapsed;
            OpenStateChanged?.Invoke(false);
            return;
        }
        PopoverGlass.SuspendBackdropSync = true;
        OpenStateChanged?.Invoke(false);
        var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
        var fadeOut = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(160)) { EasingFunction = ease };
        fadeOut.Completed += (_, _) =>
        {
            if (_animGen == gen && !IsOpen)
            {
                Visibility = Visibility.Collapsed;
                PopoverGlass.SuspendBackdropSync = false;
            }
        };
        PopoverCard.BeginAnimation(OpacityProperty, fadeOut);
        CardScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.90, TimeSpan.FromMilliseconds(160)) { EasingFunction = ease });
        CardScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.90, TimeSpan.FromMilliseconds(160)) { EasingFunction = ease });
        CardTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(-8.0, TimeSpan.FromMilliseconds(160)) { EasingFunction = ease });
    }

    private void ApplyUnifiedGlassTheme(bool lightBackdrop)
    {
        PopoverGlass.IsLightTheme = lightBackdrop;
        var spec = LiquidGlassMaterial.GetSpec(lightBackdrop);
        HeaderLabel.Foreground = spec.SecondaryInkBrush;
        DotMaster.Fill = spec.ForegroundInkBrush;
        DotHires.Fill = spec.ForegroundInkBrush;
        DotLossless.Fill = spec.ForegroundInkBrush;
        DotExhigh.Fill = spec.ForegroundInkBrush;
        DotHigher.Fill = spec.ForegroundInkBrush;
        DotStandard.Fill = spec.ForegroundInkBrush;
        ApplyButtonTextColors(OptMaster, spec);
        ApplyButtonTextColors(OptHires, spec);
        ApplyButtonTextColors(OptLossless, spec);
        ApplyButtonTextColors(OptExhigh, spec);
        ApplyButtonTextColors(OptHigher, spec);
        ApplyButtonTextColors(OptStandard, spec);
    }

    private static void ApplyButtonTextColors(Button btn, LiquidGlassOpticalSpec spec)
    {
        if (btn.Content is not DockPanel dock) return;
        foreach (var child in dock.Children)
        {
            if (child is TextBlock sub)
            {
                sub.Foreground = spec.SecondaryInkBrush;
            }
            else if (child is StackPanel sp)
            {
                foreach (var inner in sp.Children)
                {
                    if (inner is TextBlock title) title.Foreground = spec.ForegroundInkBrush;
                }
            }
        }
    }

    private void UpdateActiveDot(string quality)
    {
        var q = (quality ?? "lossless").ToLowerInvariant();
        if (q == "high") q = "exhigh";
        DotMaster.Visibility = q == "jymaster" ? Visibility.Visible : Visibility.Collapsed;
        DotHires.Visibility = q == "hires" ? Visibility.Visible : Visibility.Collapsed;
        DotLossless.Visibility = q == "lossless" ? Visibility.Visible : Visibility.Collapsed;
        DotExhigh.Visibility = q == "exhigh" ? Visibility.Visible : Visibility.Collapsed;
        DotHigher.Visibility = q == "higher" ? Visibility.Visible : Visibility.Collapsed;
        DotStandard.Visibility = q == "standard" ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnOptionClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (sender is not Button { Tag: string quality }) return;
        UpdateActiveDot(quality);
        Close();
        QualitySelected?.Invoke(quality);
    }
}
