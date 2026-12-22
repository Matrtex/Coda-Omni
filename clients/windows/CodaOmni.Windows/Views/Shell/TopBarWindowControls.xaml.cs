// 右上角悬停展开液态玻璃控制簇后台逻辑：120fps 弹簧展开/收起微动画、防抖收起、静息三微点与全应用统一液态玻璃同步。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class TopBarWindowControls : UserControl
{
    private readonly DispatcherTimer _collapseDebounce = new() { Interval = TimeSpan.FromMilliseconds(190) };
    private bool _isExpanded;
    private bool _previewLocked;
    private FrameworkElement? _lastBackdrop;

    public event EventHandler? SettingsClicked;
    public event EventHandler? ThemeToggleClicked;
    public event EventHandler? MinimizeClicked;
    public event EventHandler? MaximizeRestoreClicked;
    public event EventHandler? CloseClicked;

    public bool IsExpanded => _isExpanded;

    public TopBarWindowControls()
    {
        InitializeComponent();
        _collapseDebounce.Tick += (_, _) =>
        {
            _collapseDebounce.Stop();
            if (!_previewLocked && !IsMouseOver) SetExpanded(false, instant: false);
        };
        ApplyAppearance(isLightTheme: false, isLyricsStage: false, isStageBrightBackdrop: false, isSettingsActive: false);
    }

    public void UpdateWindowStateIcon(bool isMaximized) =>
        MaximizeGlyph.Icon = isMaximized ? "restore" : "maximize";

    public void ApplyAppearance(
        bool isLightTheme,
        bool isLyricsStage,
        bool isStageBrightBackdrop,
        bool isSettingsActive)
    {
        var effectiveLight = isLyricsStage ? isStageBrightBackdrop : isLightTheme;
        ControlsGlass.IsLightTheme = effectiveLight;

        var neutralTone = isLightTheme ? CodaIconTone.InactiveLight : CodaIconTone.InactiveDark;
        var activeTone = isLightTheme ? CodaIconTone.ActiveLight : CodaIconTone.Active;
        SettingsToggleIcon.Source = CodaIconFactory.Get("settings", isSettingsActive ? activeTone : neutralTone);
        ThemeToggleIcon.Source = CodaIconFactory.Get(
            isLightTheme ? "themeDark" : "themeLight",
            isLightTheme ? Color.FromRgb(0x34, 0x38, 0x44) : Color.FromRgb(0xE4, 0xE8, 0xF2));
        BtnThemeToggle.ToolTip = isLightTheme ? "切换到深色外观" : "切换到浅色外观";

        var dotBrush = CreateFrozenBrush(effectiveLight
            ? Color.FromArgb(0xFF, 0x16, 0x18, 0x22)
            : Color.FromArgb(0xFF, 0xFF, 0xFF, 0xFF));
        var dotAlpha = effectiveLight ? 0.28 : 0.34;
        IdleDot1.Fill = dotBrush;
        IdleDot2.Fill = dotBrush;
        IdleDot3.Fill = dotBrush;
        IdleDot1.Opacity = dotAlpha;
        IdleDot2.Opacity = dotAlpha;
        IdleDot3.Opacity = dotAlpha;

        if (isLyricsStage)
        {
            var ink = CreateFrozenBrush(isStageBrightBackdrop
                ? Color.FromArgb(0xD8, 0x14, 0x16, 0x20)
                : Color.FromArgb(0xD8, 0xFF, 0xFF, 0xFF));
            BtnMinimize.Foreground = ink;
            BtnMaximize.Foreground = ink;
            BtnClose.Foreground = ink;
        }
        else
        {
            BtnMinimize.ClearValue(ForegroundProperty);
            BtnMaximize.ClearValue(ForegroundProperty);
            BtnClose.ClearValue(ForegroundProperty);
        }
    }

    public void SyncBackdrop(FrameworkElement backdropSource)
    {
        _lastBackdrop = backdropSource;
        if (_isExpanded)
        {
            ControlsGlass.SyncBackdrop(backdropSource);
        }
    }

    public Point GetThemeOriginIn(UIElement relativeTo)
    {
        if (BtnThemeToggle is null || BtnThemeToggle.ActualWidth <= 1 || !BtnThemeToggle.IsVisible)
        {
            return new Point(Math.Max(1, relativeTo.RenderSize.Width - 110), 22);
        }
        try
        {
            return BtnThemeToggle.TranslatePoint(
                new Point(BtnThemeToggle.ActualWidth * 0.5, BtnThemeToggle.ActualHeight * 0.5),
                relativeTo);
        }
        catch
        {
            return new Point(Math.Max(1, relativeTo.RenderSize.Width - 110), 22);
        }
    }

    /// 供自动化视觉验收锁定悬停展开态或静息微点态。
    public void SetPreviewExpanded(bool expanded)
    {
        _previewLocked = expanded;
        _collapseDebounce.Stop();
        SetExpanded(expanded, instant: true);
    }

    private void OnControlsMouseEnter(object sender, MouseEventArgs e)
    {
        _collapseDebounce.Stop();
        SetExpanded(true, instant: false);
    }

    private void OnControlsMouseLeave(object sender, MouseEventArgs e)
    {
        if (_previewLocked) return;
        _collapseDebounce.Stop();
        _collapseDebounce.Start();
    }

    private void SetExpanded(bool expand, bool instant)
    {
        if (_isExpanded == expand && !instant) return;
        _isExpanded = expand;
        ExpandedBarHost.IsHitTestVisible = expand;
        if (expand && _lastBackdrop is not null)
        {
            ControlsGlass.SyncBackdrop(_lastBackdrop);
        }

        if (instant)
        {
            ExpandedBarHost.BeginAnimation(OpacityProperty, null);
            ExpandedPillScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            ExpandedPillScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            IconsRowScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            IconsRowScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            IconsRowTranslate.BeginAnimation(TranslateTransform.XProperty, null);
            IdleDotsPanel.BeginAnimation(OpacityProperty, null);
            IdleDotsScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            IdleDotsScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);

            ExpandedBarHost.Opacity = expand ? 1.0 : 0.0;
            ExpandedPillScale.ScaleX = expand ? 1.0 : 0.44;
            ExpandedPillScale.ScaleY = expand ? 1.0 : 0.92;
            IconsRowScale.ScaleX = expand ? 1.0 : 0.88;
            IconsRowScale.ScaleY = expand ? 1.0 : 0.88;
            IconsRowTranslate.X = expand ? 0.0 : 10.0;
            IdleDotsPanel.Opacity = expand ? 0.0 : 1.0;
            IdleDotsScale.ScaleX = expand ? 0.55 : 1.0;
            IdleDotsScale.ScaleY = expand ? 0.55 : 1.0;
            return;
        }

        if (expand)
        {
            var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.24 };
            var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
            ExpandedBarHost.BeginAnimation(OpacityProperty, CreateAnim(1.0, 170, fade));
            ExpandedPillScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateAnim(1.0, 270, spring));
            ExpandedPillScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateAnim(1.0, 250, spring));
            IconsRowScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateAnim(1.0, 280, spring));
            IconsRowScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateAnim(1.0, 280, spring));
            IconsRowTranslate.BeginAnimation(TranslateTransform.XProperty, CreateAnim(0.0, 270, spring));
            IdleDotsPanel.BeginAnimation(OpacityProperty, CreateAnim(0.0, 110, fade));
            IdleDotsScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateAnim(0.55, 130, fade));
            IdleDotsScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateAnim(0.55, 130, fade));
        }
        else
        {
            var ease = new CubicEase { EasingMode = EasingMode.EaseInOut };
            ExpandedBarHost.BeginAnimation(OpacityProperty, CreateAnim(0.0, 180, ease));
            ExpandedPillScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateAnim(0.44, 210, ease));
            ExpandedPillScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateAnim(0.92, 200, ease));
            IconsRowScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateAnim(0.88, 190, ease));
            IconsRowScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateAnim(0.88, 190, ease));
            IconsRowTranslate.BeginAnimation(TranslateTransform.XProperty, CreateAnim(10.0, 200, ease));
            IdleDotsPanel.BeginAnimation(OpacityProperty, CreateAnim(1.0, 220, ease));
            IdleDotsScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateAnim(1.0, 220, ease));
            IdleDotsScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateAnim(1.0, 220, ease));
        }
    }

    private static DoubleAnimation CreateAnim(double to, int ms, IEasingFunction easing)
    {
        var anim = new DoubleAnimation(to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = easing };
        Timeline.SetDesiredFrameRate(anim, 120);
        return anim;
    }

    private static SolidColorBrush CreateFrozenBrush(Color c)
    {
        var b = new SolidColorBrush(c);
        b.Freeze();
        return b;
    }

    private void OnSettingsClick(object sender, RoutedEventArgs e) => SettingsClicked?.Invoke(this, EventArgs.Empty);
    private void OnThemeToggleClick(object sender, RoutedEventArgs e) => ThemeToggleClicked?.Invoke(this, EventArgs.Empty);
    private void OnMinimizeClick(object sender, RoutedEventArgs e) => MinimizeClicked?.Invoke(this, EventArgs.Empty);
    private void OnMaximizeRestoreClick(object sender, RoutedEventArgs e) => MaximizeRestoreClicked?.Invoke(this, EventArgs.Empty);
    private void OnCloseClick(object sender, RoutedEventArgs e) => CloseClicked?.Invoke(this, EventArgs.Empty);
}
