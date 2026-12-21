// Windows 原生无背景透明悬浮桌面歌词后台逻辑：60fps 液态玻璃水波逐字进度覆盖、悬停极简控条与 Win32 鼠标穿透锁定。

using System.ComponentModel;
using System.Diagnostics;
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

    private static readonly Geometry PlayGeometry = Geometry.Parse("M 3,1.5 L 12.5,7 L 3,12.5 Z");
    private static readonly Geometry PauseGeometry = Geometry.Parse("M 2.6,1.8 H 5.6 V 12.2 H 2.6 Z M 8.4,1.8 H 11.4 V 12.2 H 8.4 Z");

    private readonly Stopwatch _frameClock = new();
    private MainViewModel? _boundVm;
    private string _lastLineText = string.Empty;
    private double _visualProgress;
    private double _targetProgress;
    private bool _renderHooked;
    private bool _isLocked;
    private bool _previewFrozen;

    public event Action<bool>? LockStateChanged;

    public bool IsLocked => _isLocked;

    public DesktopLyricsWindow()
    {
        InitializeComponent();
        ApplyToolbarGlassTheme(false);
        var area = SystemParameters.WorkArea;
        Left = (area.Width - Width) / 2;
        Top = area.Height - Height - 34;

        DataContextChanged += OnDataContextChanged;
        IsVisibleChanged += (_, _) => SyncRenderLoop();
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
                _visualProgress = Math.Min(_targetProgress, 0.04);
                Dispatcher.BeginInvoke(() => ApplyWaveProgress(_visualProgress));
            }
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
        var dt = Math.Clamp(_frameClock.Elapsed.TotalSeconds, 0.001, 0.06);
        _frameClock.Restart();

        // 若目标大幅回退（手动拖进度条或换句），立即跟随；否则使用液态惯性插值呈现 60fps 丝滑流动水波
        var delta = _targetProgress - _visualProgress;
        if (delta < -0.15)
        {
            _visualProgress = _targetProgress;
        }
        else
        {
            var step = 1.0 - Math.Exp(-dt * 12.5);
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

        // 将覆盖波前扩展到 [-0.04, 1.08]，保证首尾起止自然进出不生硬截断
        var front = -0.02 + p * 1.06;
        WaveFillLyricText.Opacity = 1.0;
        FillStopBodyStart.Offset = 0.0;
        FillStopBodyMid.Offset = Math.Clamp(front - 0.09, 0.0, 1.0);
        FillStopPreCrest.Offset = Math.Clamp(front - 0.036, 0.0, 1.0);
        FillStopCrestPeak.Offset = Math.Clamp(front, 0.0, 1.0);
        FillStopPostCrest.Offset = Math.Clamp(front + 0.028, 0.0, 1.0);
        FillStopFadeOut.Offset = Math.Clamp(front + 0.056, 0.0, 1.0);

        // 仅在句中行进段亮起折射光脊微辉，接近 100% 唱完时柔和收束归于纯粹晶白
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
            return;
        }
        HoverToolbar.BeginAnimation(
            OpacityProperty,
            new DoubleAnimation(target, TimeSpan.FromMilliseconds(visible ? 180 : 220))
            {
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            });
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
        try { DragMove(); } catch { }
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

    /// 供自动化验收在模拟双背景（左暗右亮桌面壁纸）下核验无底框透明度与液态水波进度覆色。
    public async Task CapturePreviewAsync(string outPath, double previewProgress = 0.54, bool showHoverToolbar = false)
    {
        _previewFrozen = true;
        DetachRenderLoop();
        ApplyWaveProgress(previewProgress);
        SetToolbarVisibility(visible: showHoverToolbar, instant: true);
        UpdateToolbarPlayGlyph();

        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        UpdateLayout();
        await Task.Delay(100);

        var dpi = VisualTreeHelper.GetDpi(CaptureRoot);
        var pxW = Math.Max(1, (int)Math.Round(CaptureRoot.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(CaptureRoot.ActualHeight * dpi.DpiScaleY));

        // 先渲染透明歌词本身，再将其合成至「暗色壁纸 / 亮色壁纸」双分屏校验底板上，直观验证完全无底框且深浅桌面皆高可读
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
