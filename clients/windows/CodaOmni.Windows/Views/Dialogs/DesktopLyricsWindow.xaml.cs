// Windows 原生无背景透明悬浮桌面歌词后台逻辑：位置记忆持久化、紧贴歌词自适应窗口尺寸、60fps 水波逐字进度与 Win32 鼠标穿透锁定。

using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views;

public partial class DesktopLyricsWindow : Window
{
    private const int GwlExStyle = -20;
    private const int WsExTransparent = 0x00000020;
    private const double MinWindowWidth = 232.0;
    private const double MaxWindowWidth = 820.0;
    private const double SingleLineWindowHeight = 98.0;
    private const double DualLineWindowHeight = 124.0;

    private static readonly Geometry PlayGeometry = Geometry.Parse("M 3,1.5 L 12.5,7 L 3,12.5 Z");
    private static readonly Geometry PauseGeometry = Geometry.Parse("M 2.6,1.8 H 5.6 V 12.2 H 2.6 Z M 8.4,1.8 H 11.4 V 12.2 H 8.4 Z");

    private readonly Stopwatch _frameClock = new();
    private MainViewModel? _boundVm;
    private string _lastLineText = string.Empty;
    private double _visualProgress;
    private double _targetProgress;
    private double _anchorCenterX;
    private double _anchorTop;
    private bool _hasAnchor;
    private bool _renderHooked;
    private bool _isLocked;
    private bool _previewFrozen;

    public event Action<bool>? LockStateChanged;

    public bool IsLocked => _isLocked;

    public DesktopLyricsWindow()
    {
        InitializeComponent();
        ApplyToolbarGlassTheme(false);
        InitializeDefaultAnchor();
        ApplyAnchoredBounds(Width, Height);

        DataContextChanged += OnDataContextChanged;
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible) UpdateCompactWindowBounds();
            SyncRenderLoop();
        };
        SourceInitialized += (_, _) => ApplyClickThroughWindowStyle();
        Closed += (_, _) =>
        {
            DetachRenderLoop();
            if (_boundVm is not null) _boundVm.PropertyChanged -= OnVmPropertyChanged;
        };
        ApplyWaveProgress(0.0);
    }

    /// 切换桌面歌词锁定状态：锁定后启用 Win32 WS_EX_TRANSPARENT 鼠标完全穿透，仅通过托盘右键解锁。
    public void SetLocked(bool locked)
    {
        if (_isLocked == locked) return;
        _isLocked = locked;
        ApplyClickThroughWindowStyle();
        if (locked)
        {
            SetToolbarVisibility(visible: false, instant: true);
        }
        LockStateChanged?.Invoke(locked);
    }

    /// 供测试与视图调用，按当前主歌词与译文实测渲染宽度计算紧凑贴合窗口尺寸，杜绝冗余大黑框。
    public static (double Width, double Height) ComputeCompactSize(
        double primaryTextWidth,
        double translationTextWidth,
        bool hasTranslation,
        double maxWorkAreaWidth)
    {
        var contentMax = Math.Max(primaryTextWidth, hasTranslation ? translationTextWidth : 0.0);
        var upper = Math.Max(MinWindowWidth, Math.Min(MaxWindowWidth, maxWorkAreaWidth - 64.0));
        var width = Math.Clamp(Math.Ceiling(contentMax + 52.0), MinWindowWidth, upper);
        var height = hasTranslation ? DualLineWindowHeight : SingleLineWindowHeight;
        return (width, height);
    }

    /// 供测试与视图调用，将用户锚定的水平中心坐标安全钳制到多屏虚拟桌面可视区域内。
    public static (double Left, double Top) ClampPositionToVirtualScreen(
        double centerX,
        double top,
        double width,
        double height,
        Rect virtualBounds)
    {
        var minLeft = virtualBounds.Left + 8.0;
        var maxLeft = Math.Max(minLeft, virtualBounds.Right - width - 8.0);
        var minTop = virtualBounds.Top + 8.0;
        var maxTop = Math.Max(minTop, virtualBounds.Bottom - height - 8.0);
        var clampedLeft = Math.Clamp(centerX - width * 0.5, minLeft, maxLeft);
        var clampedTop = Math.Clamp(top, minTop, maxTop);
        return (Math.Round(clampedLeft, 1), Math.Round(clampedTop, 1));
    }

    private void InitializeDefaultAnchor()
    {
        var area = SystemParameters.WorkArea;
        _anchorCenterX = area.Left + area.Width * 0.5;
        _anchorTop = area.Bottom - SingleLineWindowHeight - 34.0;
        _hasAnchor = true;
    }

    private void RestoreSavedAnchorOrDefault()
    {
        if (_boundVm is not null)
        {
            var (savedCenterX, savedTop) = _boundVm.GetDesktopLyricsPosition();
            if (savedCenterX.HasValue && savedTop.HasValue
                && double.IsFinite(savedCenterX.Value) && double.IsFinite(savedTop.Value))
            {
                _anchorCenterX = savedCenterX.Value;
                _anchorTop = savedTop.Value;
                _hasAnchor = true;
                return;
            }
        }
        if (!_hasAnchor) InitializeDefaultAnchor();
    }

    private void UpdateCompactWindowBounds()
    {
        var lineText = _boundVm?.CurrentLyricLine ?? BaseLyricText.Text ?? string.Empty;
        var transText = _boundVm?.CurrentLyricTranslation ?? TranslationLyricText.Text ?? string.Empty;
        var hasTranslation = !string.IsNullOrWhiteSpace(transText);
        TranslationLyricText.Visibility = hasTranslation ? Visibility.Visible : Visibility.Collapsed;

        var dpi = VisualTreeHelper.GetDpi(this);
        var ppd = dpi.PixelsPerDip > 0 ? dpi.PixelsPerDip : 1.0;
        var primaryWidth = MeasureTextWidth(lineText, BaseLyricText.FontFamily, BaseLyricText.FontSize, BaseLyricText.FontWeight, ppd);
        var transWidth = hasTranslation
            ? MeasureTextWidth(transText, TranslationLyricText.FontFamily, TranslationLyricText.FontSize, TranslationLyricText.FontWeight, ppd)
            : 0.0;

        var (targetW, targetH) = ComputeCompactSize(primaryWidth, transWidth, hasTranslation, SystemParameters.WorkArea.Width);
        ApplyAnchoredBounds(targetW, targetH);
    }

    private void ApplyAnchoredBounds(double targetW, double targetH)
    {
        var virtualBounds = new Rect(
            SystemParameters.VirtualScreenLeft,
            SystemParameters.VirtualScreenTop,
            Math.Max(640.0, SystemParameters.VirtualScreenWidth),
            Math.Max(480.0, SystemParameters.VirtualScreenHeight));
        var (left, top) = ClampPositionToVirtualScreen(_anchorCenterX, _anchorTop, targetW, targetH, virtualBounds);

        if (Math.Abs(Width - targetW) > 1.0) Width = targetW;
        if (Math.Abs(Height - targetH) > 1.0) Height = targetH;
        if (Math.Abs(Left - left) > 0.5) Left = left;
        if (Math.Abs(Top - top) > 0.5) Top = top;
    }

    private static double MeasureTextWidth(string text, FontFamily fontFamily, double fontSize, FontWeight weight, double pixelsPerDip)
    {
        if (string.IsNullOrWhiteSpace(text)) return 0.0;
        var ft = new FormattedText(
            text,
            CultureInfo.CurrentUICulture,
            FlowDirection.LeftToRight,
            new Typeface(fontFamily, FontStyles.Normal, weight, FontStretches.Normal),
            fontSize,
            Brushes.White,
            pixelsPerDip);
        return ft.WidthIncludingTrailingWhitespace;
    }

    private void ApplyClickThroughWindowStyle()
    {
        var hwnd = new WindowInteropHelper(this).Handle;
        if (hwnd == nint.Zero) return;
        var style = GetWindowLong(hwnd, GwlExStyle);
        var next = _isLocked ? (style | WsExTransparent) : (style & ~WsExTransparent);
        if (next != style) SetWindowLong(hwnd, GwlExStyle, next);
    }

    private void OnDataContextChanged(object sender, DependencyPropertyChangedEventArgs e)
    {
        if (_boundVm is not null) _boundVm.PropertyChanged -= OnVmPropertyChanged;
        _boundVm = DataContext as MainViewModel;
        if (_boundVm is not null)
        {
            _boundVm.PropertyChanged += OnVmPropertyChanged;
            _lastLineText = _boundVm.CurrentLyricLine ?? string.Empty;
            _targetProgress = _boundVm.CurrentLyricLineProgress;
            _visualProgress = _targetProgress;
            RestoreSavedAnchorOrDefault();
            UpdateCompactWindowBounds();
            ApplyWaveProgress(_visualProgress);
            ApplyToolbarGlassTheme(_boundVm.IsLightTheme);
            UpdateToolbarPlayGlyph();
            SyncRenderLoop();
        }
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (_boundVm is null || _previewFrozen) return;
        if (e.PropertyName == nameof(MainViewModel.CurrentLyricLine))
        {
            var nextText = _boundVm.CurrentLyricLine ?? string.Empty;
            if (!string.Equals(nextText, _lastLineText, StringComparison.Ordinal))
            {
                _lastLineText = nextText;
                _targetProgress = _boundVm.CurrentLyricLineProgress;
                _visualProgress = Math.Min(_targetProgress, 0.03);
                Dispatcher.BeginInvoke(() =>
                {
                    UpdateCompactWindowBounds();
                    ApplyWaveProgress(_visualProgress);
                });
            }
        }
        else if (e.PropertyName == nameof(MainViewModel.CurrentLyricTranslation))
        {
            Dispatcher.BeginInvoke(UpdateCompactWindowBounds);
        }
        else if (e.PropertyName == nameof(MainViewModel.CurrentLyricLineProgress))
        {
            _targetProgress = _boundVm.CurrentLyricLineProgress;
            if (!_renderHooked)
            {
                _visualProgress = _targetProgress;
                Dispatcher.BeginInvoke(() => ApplyWaveProgress(_visualProgress));
            }
        }
        else if (e.PropertyName == nameof(MainViewModel.IsLightTheme))
        {
            Dispatcher.BeginInvoke(() => ApplyToolbarGlassTheme(_boundVm.IsLightTheme));
        }
        else if (e.PropertyName == nameof(MainViewModel.IsPlaying))
        {
            Dispatcher.BeginInvoke(() =>
            {
                UpdateToolbarPlayGlyph();
                SyncRenderLoop();
            });
        }
    }

    private void SyncRenderLoop()
    {
        var shouldRun = IsVisible && !_previewFrozen && _boundVm is { IsPlaying: true };
        if (shouldRun && !_renderHooked)
        {
            _renderHooked = true;
            _frameClock.Restart();
            CompositionTarget.Rendering += OnRenderFrame;
        }
        else if (!shouldRun && _renderHooked)
        {
            DetachRenderLoop();
        }
    }

    private void DetachRenderLoop()
    {
        if (_renderHooked)
        {
            CompositionTarget.Rendering -= OnRenderFrame;
            _renderHooked = false;
            _frameClock.Stop();
        }
    }

    private void OnRenderFrame(object? sender, EventArgs e)
    {
        if (_previewFrozen || _boundVm is null) return;
        var dt = Math.Clamp(_frameClock.Elapsed.TotalSeconds, 0.001, 0.05);
        _frameClock.Restart();

        // 目标进度由真实逐字时钟 60fps 驱动；大跨度回退（Seek/换句）立即归位，日常推进采用紧跟高响应指数滤波
        var delta = _targetProgress - _visualProgress;
        if (delta < -0.10 || Math.Abs(delta) > 0.35)
        {
            _visualProgress = _targetProgress;
        }
        else
        {
            var step = 1.0 - Math.Exp(-dt * 24.0);
            _visualProgress = Math.Clamp(_visualProgress + delta * step, 0.0, 1.0);
        }
        ApplyWaveProgress(_visualProgress);
    }

    /// 精确驱动液态玻璃水波覆盖画刷与光学折射波前脊线（p ∈ [0, 1]）。
    public void ApplyWaveProgress(double progress)
    {
        var p = Math.Clamp(progress, 0.0, 1.0);
        if (p <= 0.002)
        {
            WaveFillLyricText.Opacity = 0.0;
            WaveCrestGlowText.Opacity = 0.0;
            return;
        }

        var front = -0.02 + p * 1.06;
        WaveFillLyricText.Opacity = 1.0;
        FillStopBodyStart.Offset = 0.0;
        FillStopBodyMid.Offset = Math.Clamp(front - 0.09, 0.0, 1.0);
        FillStopPreCrest.Offset = Math.Clamp(front - 0.036, 0.0, 1.0);
        FillStopCrestPeak.Offset = Math.Clamp(front, 0.0, 1.0);
        FillStopPostCrest.Offset = Math.Clamp(front + 0.028, 0.0, 1.0);
        FillStopFadeOut.Offset = Math.Clamp(front + 0.056, 0.0, 1.0);

        var crestIntensity = Math.Sin(Math.Clamp(p, 0.0, 1.0) * Math.PI);
        WaveCrestGlowText.Opacity = 0.25 + 0.75 * crestIntensity;
        CrestStopLead.Offset = Math.Clamp(front - 0.055, 0.0, 1.0);
        CrestStopCenter.Offset = Math.Clamp(front, 0.0, 1.0);
        CrestStopTrail.Offset = Math.Clamp(front + 0.055, 0.0, 1.0);
    }

    private void ApplyToolbarGlassTheme(bool isLight)
    {
        ToolbarGlass.IsLightTheme = isLight;
        var ink = LiquidGlassMaterial.GetSpec(isLight).ForegroundInkBrush;
        ToolbarPrevGlyph.Fill = ink;
        ToolbarPrevGlyph.Stroke = ink;
        ToolbarPlayGlyph.Fill = ink;
        ToolbarNextGlyph.Fill = ink;
        ToolbarNextGlyph.Stroke = ink;
        ToolbarLockGlyph.Stroke = ink;
        ToolbarCloseGlyph.Stroke = ink;
        HoverOutlineBackdrop.Background = new SolidColorBrush(isLight
            ? Color.FromArgb(0x28, 0xF5, 0xF8, 0xFF)
            : Color.FromArgb(0x36, 0x0E, 0x13, 0x20));
        HoverOutlineBackdrop.BorderBrush = new SolidColorBrush(isLight
            ? Color.FromArgb(0x42, 0x16, 0x1B, 0x28)
            : Color.FromArgb(0x36, 0xFF, 0xFF, 0xFF));
    }

    private void UpdateToolbarPlayGlyph()
    {
        ToolbarPlayGlyph.Data = _boundVm is { IsPlaying: true } ? PauseGeometry : PlayGeometry;
    }

    private void SetToolbarVisibility(bool visible, bool instant)
    {
        HoverToolbar.IsHitTestVisible = visible;
        var target = visible ? 1.0 : 0.0;
        if (instant)
        {
            HoverToolbar.BeginAnimation(OpacityProperty, null);
            HoverToolbar.Opacity = target;
            HoverOutlineBackdrop.BeginAnimation(OpacityProperty, null);
            HoverOutlineBackdrop.Opacity = target;
            return;
        }
        var anim = new DoubleAnimation(target, TimeSpan.FromMilliseconds(visible ? 160 : 210))
        {
            EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
        };
        HoverToolbar.BeginAnimation(OpacityProperty, anim);
        HoverOutlineBackdrop.BeginAnimation(OpacityProperty, anim);
    }

    private void OnWindowMouseEnter(object sender, MouseEventArgs e)
    {
        if (!_isLocked) SetToolbarVisibility(visible: true, instant: false);
    }

    private void OnWindowMouseLeave(object sender, MouseEventArgs e)
    {
        SetToolbarVisibility(visible: false, instant: false);
    }

    private void OnDragMove(object sender, MouseButtonEventArgs e)
    {
        if (_isLocked || e.LeftButton != MouseButtonState.Pressed) return;
        try
        {
            DragMove();
            // 拖动结束后立即更新锚点并持久化写入 settings.json，确保下次打开/重启保持用户自定义位置
            _anchorCenterX = Left + Width * 0.5;
            _anchorTop = Top;
            _hasAnchor = true;
            _boundVm?.SaveDesktopLyricsPosition(_anchorCenterX, _anchorTop);
        }
        catch
        {
            // 忽略拖动被系统中断的异常
        }
    }

    private void OnTogglePlayClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        _boundVm?.TogglePlayPause();
    }

    private async void OnPrevClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (_boundVm is not null) await _boundVm.PlayPreviousAsync();
    }

    private async void OnNextClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (_boundVm is not null) await _boundVm.PlayNextAsync(true);
    }

    private void OnLockClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        SetLocked(true);
        _boundVm?.ShowToast("桌面歌词已锁定穿透，可在右下角托盘菜单解锁");
    }

    private void OnCloseClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        Hide();
    }

    /// 供自动化验收在模拟双背景（左暗右亮桌面壁纸）下核验紧凑无底框透明度与液态水波进度覆色。
    public async Task CapturePreviewAsync(string outPath, double previewProgress = 0.54, bool showHoverToolbar = false)
    {
        _previewFrozen = true;
        DetachRenderLoop();
        UpdateCompactWindowBounds();
        ApplyWaveProgress(previewProgress);
        SetToolbarVisibility(visible: showHoverToolbar, instant: true);
        UpdateToolbarPlayGlyph();

        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        UpdateLayout();
        await Task.Delay(100);

        var dpi = VisualTreeHelper.GetDpi(CaptureRoot);
        var pxW = Math.Max(1, (int)Math.Round(CaptureRoot.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(CaptureRoot.ActualHeight * dpi.DpiScaleY));

        var lyricRtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        lyricRtb.Render(CaptureRoot);

        var dv = new DrawingVisual();
        using (var dc = dv.RenderOpen())
        {
            var w = CaptureRoot.ActualWidth;
            var h = CaptureRoot.ActualHeight;
            var bg = new LinearGradientBrush(
                new GradientStopCollection
                {
                    new(Color.FromRgb(0x16, 0x1B, 0x28), 0.0),
                    new(Color.FromRgb(0x28, 0x37, 0x4E), 0.44),
                    new(Color.FromRgb(0xB8, 0xC6, 0xD8), 0.56),
                    new(Color.FromRgb(0xEB, 0xF0, 0xF7), 1.0),
                },
                new Point(0, 0),
                new Point(1, 0));
            dc.DrawRectangle(bg, null, new Rect(0, 0, w, h));
            dc.DrawImage(lyricRtb, new Rect(0, 0, w, h));
        }
        var composite = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        composite.Render(dv);

        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(composite));
        using var fs = File.Create(outPath);
        encoder.Save(fs);
        _previewFrozen = false;
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern int GetWindowLong(nint hWnd, int nIndex);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern int SetWindowLong(nint hWnd, int nIndex, int dwNewLong);
}
