// Windows 悬浮播放胶囊后台逻辑：Apple 5 键播控、封面悬停 4.5% 微放大、底部净空磨砂进度聚焦与点击展开式音量胶囊交互。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Effects;
using System.Windows.Threading;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class FloatingPlayerBarView : UserControl
{
    public const double GoldenWidthRatio = 0.618;
    public const double MinPillWidth = 540.0;
    public const double MaxPillWidth = 720.0;
    private const double VolumeCollapsedWidth = 32.0;
    private const double VolumeExpandedWidth = 156.0;

    public event EventHandler? VisualLayoutChanged;
    public event EventHandler? QueueDrawerToggleRequested;

    private readonly DispatcherTimer _volumeHudHideTimer = new();
    private readonly DispatcherTimer _volumeCollapseTimer = new();
    private readonly BlurEffect _trackInfoBlur = new() { Radius = 0.0, RenderingBias = RenderingBias.Quality };
    private bool _isVolumeDragging;
    private bool _isVolumeExpanded;
    private bool _isProgressScrubbing;
    private bool _isProgressHovering;
    private bool _isScrubFocusActive;
    private int _scrubFocusAnimGen;
    private int _volumeAnimGen;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public FloatingPlayerBarView()
    {
        InitializeComponent();
        _volumeHudHideTimer.Interval = TimeSpan.FromMilliseconds(950);
        _volumeHudHideTimer.Tick += (_, _) =>
        {
            _volumeHudHideTimer.Stop();
            if (!_isVolumeDragging) SetVolumeHudVisible(false);
        };
        _volumeCollapseTimer.Interval = TimeSpan.FromMilliseconds(1650);
        _volumeCollapseTimer.Tick += (_, _) =>
        {
            _volumeCollapseTimer.Stop();
            if (!_isVolumeDragging && !VolumeExpandedPill.IsMouseOver)
            {
                SetVolumeExpanded(false);
            }
        };
        Loaded += (_, _) =>
        {
            ApplyGoldenProportion(ActualWidth);
            ApplyThemeGlassTuning(Vm?.IsLightTheme ?? false);
        };
        Unloaded += (_, _) =>
        {
            _volumeHudHideTimer.Stop();
            _volumeCollapseTimer.Stop();
        };
    }

    /// 根据当前右侧工作区宽度计算 Apple Music 风格黄金比例（0.618）胶囊宽度，兼顾小窗留白与大屏优雅悬浮感。
    public static double ComputeGoldenPillWidth(double workspaceWidth)
    {
        if (workspaceWidth <= 1.0) return 644.0;
        var maxFit = Math.Max(420.0, workspaceWidth - 48.0);
        var golden = Math.Round(workspaceWidth * GoldenWidthRatio);
        return Math.Min(maxFit, Math.Clamp(golden, MinPillWidth, MaxPillWidth));
    }

    private void ApplyGoldenProportion(double workspaceWidth)
    {
        if (workspaceWidth <= 1.0) return;
        var target = ComputeGoldenPillWidth(workspaceWidth);
        if (Math.Abs(FloatingGlassPill.Width - target) > 0.5)
        {
            FloatingGlassPill.Width = target;
        }
    }

    /// 统一切换唯一液态玻璃组件的深浅光学参数（同步适配展开式内嵌音量胶囊、微气泡与纯净磨砂进度遮罩极性）。
    public void ApplyThemeGlassTuning(bool isLight)
    {
        BarGlass.IsLightTheme = isLight;
        var spec = LiquidGlassMaterial.GetSpec(isLight);
        VolumeHudPill.Background = spec.StandaloneFaceBrush;
        VolumeHudPill.BorderBrush = isLight
            ? CreateFrozenBrush(0x20, 0x14, 0x18, 0x24)
            : CreateFrozenBrush(0x28, 0xFF, 0xFF, 0xFF);
        VolumeHudText.Foreground = spec.ForegroundInkBrush;

        // 展开态内嵌音量药丸（与 Apple Music 同款暗/亮内凹通透玻璃质感）
        VolumeExpandedPill.Background = isLight
            ? CreateFrozenBrush(0xD8, 0xEA, 0xEE, 0xF5)
            : CreateFrozenBrush(0xCC, 0x14, 0x16, 0x1F);
        VolumeExpandedPill.BorderBrush = isLight
            ? CreateFrozenBrush(0x22, 0x14, 0x18, 0x24)
            : CreateFrozenBrush(0x22, 0xFF, 0xFF, 0xFF);

        // 纯净柔和磨砂玻璃面罩（零粗雪花噪点）
        ScrubFrostTintRect.Fill = isLight
            ? CreateFrozenBrush(0x34, 0xF7, 0xF9, 0xFC)
            : CreateFrozenBrush(0x22, 0x0A, 0x0C, 0x12);
    }

    public void SyncBackdrop(FrameworkElement backdropSource) => BarGlass.SyncBackdrop(backdropSource);

    public void SetPreviewScrubVisual(bool active, double previewRatio = 0.38)
    {
        FloatingProgressBar.SetPreviewScrubVisual(active, previewRatio);
        UpdateScrubFocusVisual(active, instant: true);
    }

    public void SetPreviewVolumeExpanded(bool expanded) => SetVolumeExpanded(expanded, instant: true);

    private void SetVolumeExpanded(bool expanded, bool instant = false)
    {
        if (_isVolumeExpanded == expanded && !instant) return;
        _isVolumeExpanded = expanded;
        _volumeCollapseTimer.Stop();
        var gen = ++_volumeAnimGen;

        if (expanded)
        {
            VolumeExpandedPill.Visibility = Visibility.Visible;
            VolumeExpandedPill.IsHitTestVisible = true;
            RightIdleTools.IsHitTestVisible = false;

            if (instant)
            {
                VolumeExpandedPill.BeginAnimation(WidthProperty, null);
                VolumeExpandedPill.BeginAnimation(OpacityProperty, null);
                RightIdleTools.BeginAnimation(OpacityProperty, null);
                VolumeExpandedPill.Width = VolumeExpandedWidth;
                VolumeExpandedPill.Opacity = 1.0;
                RightIdleTools.Opacity = 0.0;
                return;
            }

            var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.22 };
            var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
            VolumeExpandedPill.BeginAnimation(WidthProperty, new DoubleAnimation(VolumeExpandedWidth, TimeSpan.FromMilliseconds(260)) { EasingFunction = spring });
            VolumeExpandedPill.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(160)) { EasingFunction = fade });
            RightIdleTools.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(140)) { EasingFunction = fade });
        }
        else
        {
            VolumeExpandedPill.IsHitTestVisible = false;
            RightIdleTools.IsHitTestVisible = true;

            if (instant)
            {
                VolumeExpandedPill.BeginAnimation(WidthProperty, null);
                VolumeExpandedPill.BeginAnimation(OpacityProperty, null);
                RightIdleTools.BeginAnimation(OpacityProperty, null);
                VolumeExpandedPill.Width = VolumeCollapsedWidth;
                VolumeExpandedPill.Opacity = 0.0;
                VolumeExpandedPill.Visibility = Visibility.Collapsed;
                RightIdleTools.Opacity = 1.0;
                return;
            }

            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            var collapseAnim = new DoubleAnimation(VolumeCollapsedWidth, TimeSpan.FromMilliseconds(210)) { EasingFunction = ease };
            collapseAnim.Completed += (_, _) =>
            {
                if (_volumeAnimGen == gen && !_isVolumeExpanded)
                {
                    VolumeExpandedPill.Visibility = Visibility.Collapsed;
                }
            };
            VolumeExpandedPill.BeginAnimation(WidthProperty, collapseAnim);
            VolumeExpandedPill.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(170)) { EasingFunction = ease });
            RightIdleTools.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(190)) { EasingFunction = ease });
        }
    }

    private void UpdateScrubFocusVisual(bool active, bool instant = false)
    {
        if (_isScrubFocusActive == active && !instant) return;
        _isScrubFocusActive = active;
        var gen = ++_scrubFocusAnimGen;
        var dur = TimeSpan.FromMilliseconds(active ? 200 : 210);
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };

        if (active)
        {
            // 悬停进度条：底部进度条在独立净空内原地自然变大（绝不盖过封面），上方封面与曲名丝滑磨砂虚化并轻轻向上微退
            if (!ReferenceEquals(TrackInfoLayer.Effect, _trackInfoBlur))
            {
                _trackInfoBlur.Radius = 0.0;
                TrackInfoLayer.Effect = _trackInfoBlur;
            }
            PositionLabelText.Visibility = Visibility.Visible;
            DurationLabelText.Visibility = Visibility.Visible;

            if (instant)
            {
                _trackInfoBlur.BeginAnimation(BlurEffect.RadiusProperty, null);
                _trackInfoBlur.Radius = 11.0;
                TrackInfoLayer.BeginAnimation(OpacityProperty, null);
                TrackInfoLayer.Opacity = 0.56;
                TrackInfoTranslate.BeginAnimation(TranslateTransform.YProperty, null);
                TrackInfoTranslate.Y = -3.0;
                TrackInfoScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
                TrackInfoScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                TrackInfoScale.ScaleX = 0.965;
                TrackInfoScale.ScaleY = 0.965;
                ScrubFrostNoiseOverlay.BeginAnimation(OpacityProperty, null);
                ScrubFrostNoiseOverlay.Opacity = 1.0;
                PositionLabelText.BeginAnimation(OpacityProperty, null);
                DurationLabelText.BeginAnimation(OpacityProperty, null);
                PositionLabelText.Opacity = 1.0;
                DurationLabelText.Opacity = 1.0;
                return;
            }

            _trackInfoBlur.BeginAnimation(BlurEffect.RadiusProperty, new DoubleAnimation(11.0, dur) { EasingFunction = ease });
            TrackInfoLayer.BeginAnimation(OpacityProperty, new DoubleAnimation(0.56, dur) { EasingFunction = ease });
            TrackInfoTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(-3.0, dur) { EasingFunction = ease });
            TrackInfoScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.965, dur) { EasingFunction = ease });
            TrackInfoScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.965, dur) { EasingFunction = ease });
            ScrubFrostNoiseOverlay.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
            PositionLabelText.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(160)) { EasingFunction = ease });
            DurationLabelText.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(160)) { EasingFunction = ease });
        }
        else
        {
            if (instant)
            {
                _trackInfoBlur.BeginAnimation(BlurEffect.RadiusProperty, null);
                _trackInfoBlur.Radius = 0.0;
                TrackInfoLayer.Effect = null;
                TrackInfoLayer.BeginAnimation(OpacityProperty, null);
                TrackInfoLayer.Opacity = 1.0;
                TrackInfoTranslate.BeginAnimation(TranslateTransform.YProperty, null);
                TrackInfoTranslate.Y = 0.0;
                TrackInfoScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
                TrackInfoScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
                TrackInfoScale.ScaleX = 1.0;
                TrackInfoScale.ScaleY = 1.0;
                ScrubFrostNoiseOverlay.BeginAnimation(OpacityProperty, null);
                ScrubFrostNoiseOverlay.Opacity = 0.0;
                PositionLabelText.BeginAnimation(OpacityProperty, null);
                DurationLabelText.BeginAnimation(OpacityProperty, null);
                PositionLabelText.Opacity = 0.0;
                DurationLabelText.Opacity = 0.0;
                PositionLabelText.Visibility = Visibility.Collapsed;
                DurationLabelText.Visibility = Visibility.Collapsed;
                return;
            }

            var blurOff = new DoubleAnimation(0.0, dur) { EasingFunction = ease };
            blurOff.Completed += (_, _) =>
            {
                if (_scrubFocusAnimGen == gen && !_isScrubFocusActive)
                {
                    TrackInfoLayer.Effect = null;
                    PositionLabelText.Visibility = Visibility.Collapsed;
                    DurationLabelText.Visibility = Visibility.Collapsed;
                }
            };
            if (ReferenceEquals(TrackInfoLayer.Effect, _trackInfoBlur))
            {
                _trackInfoBlur.BeginAnimation(BlurEffect.RadiusProperty, blurOff);
            }
            TrackInfoLayer.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
            TrackInfoTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(0.0, dur) { EasingFunction = ease });
            TrackInfoScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
            TrackInfoScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
            ScrubFrostNoiseOverlay.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, dur) { EasingFunction = ease });
            PositionLabelText.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(140)) { EasingFunction = ease });
            DurationLabelText.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(140)) { EasingFunction = ease });
        }
    }

    private void OnCoverMouseEnter(object sender, MouseEventArgs e)
    {
        if (_isScrubFocusActive) return;
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.28 };
        var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
        var scaleDur = TimeSpan.FromMilliseconds(220);
        var fadeDur = TimeSpan.FromMilliseconds(175);
        CoverHoverScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.045, scaleDur) { EasingFunction = spring });
        CoverHoverScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.045, scaleDur) { EasingFunction = spring });
        CoverExpandOverlay.BeginAnimation(OpacityProperty, new DoubleAnimation(1.0, fadeDur) { EasingFunction = fade });
        CoverExpandIconScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, scaleDur) { EasingFunction = spring });
        CoverExpandIconScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, scaleDur) { EasingFunction = spring });
    }

    private void OnCoverMouseLeave(object sender, MouseEventArgs e)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(180);
        CoverHoverScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        CoverHoverScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        CoverExpandOverlay.BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(150)) { EasingFunction = ease });
        CoverExpandIconScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.76, dur) { EasingFunction = ease });
        CoverExpandIconScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.76, dur) { EasingFunction = ease });
    }

    private void OnProgressZoneMouseEnter(object sender, MouseEventArgs e)
    {
        _isProgressHovering = true;
        UpdateScrubFocusVisual(true);
    }

    private void OnProgressZoneMouseLeave(object sender, MouseEventArgs e)
    {
        _isProgressHovering = false;
        if (!_isProgressScrubbing) UpdateScrubFocusVisual(false);
    }

    private void OnVolumeTriggerClick(object sender, RoutedEventArgs e) => SetVolumeExpanded(!_isVolumeExpanded);

    private void OnVolumeRightClickMute(object sender, MouseButtonEventArgs e)
    {
        Vm?.ToggleMute();
        ShowVolumeHudTransient();
        e.Handled = true;
    }

    private void OnVolumeExpandedMouseEnter(object sender, MouseEventArgs e) => _volumeCollapseTimer.Stop();

    private void OnVolumeExpandedMouseLeave(object sender, MouseEventArgs e)
    {
        if (_isVolumeExpanded && !_isVolumeDragging)
        {
            _volumeCollapseTimer.Stop();
            _volumeCollapseTimer.Start();
        }
    }

    private void ShowVolumeHudTransient()
    {
        SetVolumeHudVisible(true);
        _volumeHudHideTimer.Stop();
        if (!_isVolumeDragging) _volumeHudHideTimer.Start();
    }

    private void SetVolumeHudVisible(bool visible)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(visible ? 140 : 200);
        VolumeHudPill.BeginAnimation(OpacityProperty, new DoubleAnimation(visible ? 0.96 : 0.0, dur) { EasingFunction = ease });
        VolumeHudTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(visible ? 0.0 : 4.0, dur) { EasingFunction = ease });
    }

    private void OnHostSizeChanged(object sender, SizeChangedEventArgs e) =>
        ApplyGoldenProportion(e.NewSize.Width);

    private void OnPillSizeChanged(object sender, SizeChangedEventArgs e) =>
        VisualLayoutChanged?.Invoke(this, EventArgs.Empty);

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => Vm?.TogglePlayPause();
    private async void OnPrevClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayPreviousAsync(); }
    private async void OnNextClick(object sender, RoutedEventArgs e) { if (Vm is not null) await Vm.PlayNextAsync(true); }
    private void OnLikeClick(object sender, RoutedEventArgs e) => Vm?.ToggleLikeCurrent();
    private void OnToggleShuffleClick(object sender, RoutedEventArgs e) => Vm?.ToggleShuffleMode();
    private void OnCycleRepeatClick(object sender, RoutedEventArgs e) => Vm?.CycleRepeatMode();
    private void OnToggleQueueClick(object sender, RoutedEventArgs e) => QueueDrawerToggleRequested?.Invoke(this, EventArgs.Empty);
    private void OnOpenLyricsStage(object sender, RoutedEventArgs e) { if (Vm is not null) Vm.ActivePage = "lyrics"; }
    private void OnOpenLyricsStageMouseUp(object sender, MouseButtonEventArgs e) { if (Vm is not null) Vm.ActivePage = "lyrics"; }

    private void OnFloatingScrubStarted()
    {
        _isProgressScrubbing = true;
        UpdateScrubFocusVisual(true);
        Vm?.BeginScrub();
    }

    private void OnFloatingScrubPreview(double seconds) => Vm?.PreviewScrubMs((long)(seconds * 1000.0));

    private void OnFloatingScrubCommitted(double seconds)
    {
        _isProgressScrubbing = false;
        Vm?.EndScrubMs((long)(seconds * 1000.0));
        if (!_isProgressHovering) UpdateScrubFocusVisual(false);
    }

    private void OnFloatingEmptyTrackClicked() => Vm?.NotifyEmptyTrackInteraction();

    private void OnVolumeScrubStarted()
    {
        _isVolumeDragging = true;
        _volumeCollapseTimer.Stop();
        ShowVolumeHudTransient();
    }

    private void OnVolumeScrubPreview(double vol)
    {
        if (VolumeHudPill.Opacity < 0.5) SetVolumeHudVisible(true);
    }

    private void OnVolumeScrubCommitted(double vol)
    {
        _isVolumeDragging = false;
        ShowVolumeHudTransient();
        if (_isVolumeExpanded && !VolumeExpandedPill.IsMouseOver)
        {
            _volumeCollapseTimer.Stop();
            _volumeCollapseTimer.Start();
        }
    }

    private void OnVolumeMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (Vm is null || e.Delta == 0) return;
        Vm.AdjustVolumeByDelta(e.Delta > 0 ? 0.05 : -0.05);
        ShowVolumeHudTransient();
        e.Handled = true;
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }
}
