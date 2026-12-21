// 应用中心 3 秒自动消失液态玻璃轻提示后台逻辑：深浅主题零黑边材质自适应与 iOS 弹性淡入淡出。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class CenterToastOverlay : UserControl
{
    private readonly DispatcherTimer _dismissTimer = new();
    private bool _isLightTheme;

    public CenterToastOverlay()
    {
        InitializeComponent();
        _dismissTimer.Interval = TimeSpan.FromSeconds(3.0);
        _dismissTimer.Tick += (_, _) => DismissAnimated();
        ApplyTheme(false);
    }

    public void ApplyTheme(bool isLight)
    {
        _isLightTheme = isLight;
        ToastGlass.IsLightTheme = isLight;
        var spec = LiquidGlassMaterial.GetSpec(isLight);
        ToastIconChip.Background = isLight
            ? CreateFrozenBrush(0x0D, 0x14, 0x15, 0x1A)
            : CreateFrozenBrush(0x1A, 0xFF, 0xFF, 0xFF);
        ToastIconGlyph.Fill = spec.ForegroundInkBrush;
        ToastMessageText.Foreground = spec.ForegroundInkBrush;
    }

    public void SyncBackdrop(FrameworkElement backdropSource)
    {
        if (Visibility == Visibility.Visible)
        {
            ToastGlass.SyncBackdrop(backdropSource);
        }
    }

    public void Show(string message, bool? isLightOverride = null)
    {
        if (string.IsNullOrWhiteSpace(message)) return;
        if (isLightOverride.HasValue) ApplyTheme(isLightOverride.Value);
        else ApplyTheme(_isLightTheme);

        _dismissTimer.Stop();
        ToastMessageText.Text = message.Trim();
        Visibility = Visibility.Visible;

        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.28 };
        var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
        ToastCard.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(200)) { EasingFunction = fade });
        ToastScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.92, 1.0, TimeSpan.FromMilliseconds(280)) { EasingFunction = spring });
        ToastScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.92, 1.0, TimeSpan.FromMilliseconds(280)) { EasingFunction = spring });
        ToastTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(10.0, 0.0, TimeSpan.FromMilliseconds(260)) { EasingFunction = spring });

        _dismissTimer.Start();
    }

    /// 供自动化视觉验收直接定格清晰居中弹窗。
    public void ShowStaticPreview(string message, bool isLight)
    {
        _dismissTimer.Stop();
        ApplyTheme(isLight);
        ToastMessageText.Text = message;
        ToastCard.BeginAnimation(OpacityProperty, null);
        ToastScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        ToastScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        ToastTranslate.BeginAnimation(TranslateTransform.YProperty, null);
        ToastCard.Opacity = 1.0;
        ToastScale.ScaleX = 1.0;
        ToastScale.ScaleY = 1.0;
        ToastTranslate.Y = 0.0;
        Visibility = Visibility.Visible;
    }

    public void HideImmediate()
    {
        _dismissTimer.Stop();
        ToastCard.BeginAnimation(OpacityProperty, null);
        ToastCard.Opacity = 0.0;
        Visibility = Visibility.Collapsed;
    }

    private void DismissAnimated()
    {
        _dismissTimer.Stop();
        var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
        var fadeOut = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease };
        fadeOut.Completed += (_, _) =>
        {
            if (!_dismissTimer.IsEnabled) Visibility = Visibility.Collapsed;
        };
        ToastCard.BeginAnimation(OpacityProperty, fadeOut);
        ToastScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.96, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
        ToastScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.96, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
        ToastTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(-6.0, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
