// 正在播放页弹性音质切换浮层后台逻辑：按当前平台与单曲真实音质目录动态生成选项，严禁跨平台写死假音质。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public partial class QualityPickerPopover : UserControl
{
    public event Action<string>? QualitySelected;
    public event Action<bool>? OpenStateChanged;

    private static readonly IReadOnlyList<TrackQualityOptionItem> DefaultFallbackOptions =
    [
        new() { Id = "lossless", Label = "无损音质", Detail = "FLAC", Badge = "FLAC", Available = true, Selectable = true },
        new() { Id = "exhigh", Label = "极高音质", Detail = "320 kbps", Badge = "320k", Available = true, Selectable = true },
        new() { Id = "higher", Label = "较高音质", Detail = "192 kbps", Badge = "192k", Available = true, Selectable = true },
        new() { Id = "standard", Label = "标准音质", Detail = "128 kbps", Badge = "128k", Available = true, Selectable = true },
    ];

    private int _animGen;
    public bool IsOpen { get; private set; }

    public QualityPickerPopover()
    {
        InitializeComponent();
        RebuildOptions(DefaultFallbackOptions, "lossless", string.Empty, lightBackdrop: false);
    }

    public void Toggle(
        string currentQuality,
        bool lightBackdrop,
        FrameworkElement? backdropSource = null,
        IReadOnlyList<TrackQualityOptionItem>? options = null,
        string? sourceName = null)
    {
        if (IsOpen) Close();
        else Open(currentQuality, lightBackdrop, backdropSource, instant: false, options: options, sourceName: sourceName);
    }

    public void Open(
        string currentQuality,
        bool lightBackdrop,
        FrameworkElement? backdropSource = null,
        bool instant = false,
        IReadOnlyList<TrackQualityOptionItem>? options = null,
        string? sourceName = null)
    {
        var activeOptions = options is { Count: > 0 } ? options : DefaultFallbackOptions;
        RebuildOptions(activeOptions, currentQuality, sourceName ?? string.Empty, lightBackdrop);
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

    private void RebuildOptions(
        IReadOnlyList<TrackQualityOptionItem> options,
        string currentQuality,
        string sourceName,
        bool lightBackdrop)
    {
        PopoverGlass.IsLightTheme = lightBackdrop;
        var spec = LiquidGlassMaterial.GetSpec(lightBackdrop);
        HeaderLabel.Foreground = spec.SecondaryInkBrush;
        HeaderLabel.Text = string.IsNullOrWhiteSpace(sourceName) ? "选择播放音质" : $"{sourceName} · 播放音质";

        var activeKey = (currentQuality ?? "lossless").Trim().ToLowerInvariant();
        if (activeKey == "high") activeKey = "exhigh";

        OptionsPanel.Children.Clear();
        var itemStyle = TryFindResource("NavItemButtonStyle") as Style;
        foreach (var opt in options)
        {
            var isSelected = string.Equals(opt.Id, activeKey, StringComparison.OrdinalIgnoreCase);
            var canClick = opt.Available && opt.Selectable;
            var btn = new Button
            {
                Tag = opt.Id,
                Style = itemStyle,
                Height = 29,
                Padding = new Thickness(10, 0, 10, 0),
                IsEnabled = canClick,
                Opacity = canClick ? 1.0 : 0.45,
                ToolTip = string.IsNullOrWhiteSpace(opt.Reason) ? opt.Detail : opt.Reason,
            };
            btn.Click += OnOptionClick;

            var dock = new DockPanel { LastChildFill = true };
            var rightText = !opt.Available && !string.IsNullOrWhiteSpace(opt.Reason)
                ? opt.Reason
                : (!string.IsNullOrWhiteSpace(opt.Badge) ? opt.Badge : opt.Detail);
            var sub = new TextBlock
            {
                Text = rightText,
                FontSize = 10.5,
                Foreground = spec.SecondaryInkBrush,
                VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(8, 0, 0, 0),
            };
            DockPanel.SetDock(sub, Dock.Right);
            dock.Children.Add(sub);

            var left = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            left.Children.Add(new Ellipse
            {
                Width = 5.5,
                Height = 5.5,
                Fill = spec.ForegroundInkBrush,
                Margin = new Thickness(0, 0, 8, 0),
                Visibility = isSelected ? Visibility.Visible : Visibility.Collapsed,
            });
            left.Children.Add(new TextBlock
            {
                Text = opt.Label,
                FontSize = 12.5,
                FontWeight = isSelected ? FontWeights.SemiBold : FontWeights.Medium,
                Foreground = spec.ForegroundInkBrush,
                VerticalAlignment = VerticalAlignment.Center,
            });
            dock.Children.Add(left);
            btn.Content = dock;
            OptionsPanel.Children.Add(btn);
        }
    }

    private void OnOptionClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (sender is not Button { Tag: string quality }) return;
        Close();
        QualitySelected?.Invoke(quality);
    }
}
