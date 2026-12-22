// Windows 系统托盘原生液态玻璃右键菜单后台逻辑：对标网易云 / QQ 音乐的播控、音量、循环、桌面歌词开关与锁屏穿透控制。

using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views;

public partial class TrayContextMenuWindow : Window
{
    private static readonly Brush HeartLikedBrush = CreateFrozenBrush(0xFF, 0xFA, 0x2D, 0x48);
    private static readonly Brush ActivePillBgBrush = CreateFrozenBrush(0x28, 0xFA, 0x2D, 0x48);

    private readonly MainViewModel _vm;
    private readonly Func<bool> _isLyricsVisibleProvider;
    private readonly Func<bool> _isLyricsLockedProvider;
    private double _lastNonZeroVolume = 0.8;
    private bool _suppressAutoClose;
    private bool _isClosing;

    public event Action? RestoreMainRequested;
    public event Action? OpenSettingsRequested;
    public event Action? ToggleThemeRequested;
    public event Action? ToggleLyricsRequested;
    public event Action? ToggleLyricsLockRequested;
    public event Action? ExitAppRequested;

    public TrayContextMenuWindow(
        MainViewModel vm,
        Func<bool> isLyricsVisibleProvider,
        Func<bool> isLyricsLockedProvider)
    {
        InitializeComponent();
        _vm = vm;
        _isLyricsVisibleProvider = isLyricsVisibleProvider;
        _isLyricsLockedProvider = isLyricsLockedProvider;
        DataContext = _vm;

        _vm.PropertyChanged += OnVmPropertyChanged;
        Deactivated += (_, _) =>
        {
            if (!_suppressAutoClose) CloseSafely();
        };
        PreviewKeyDown += (_, e) =>
        {
            if (e.Key == Key.Escape)
            {
                CloseSafely();
                e.Handled = true;
            }
        };
        Closed += (_, _) => _vm.PropertyChanged -= OnVmPropertyChanged;
        RefreshVisualState();
    }

    /// 在任务栏鼠标点击坐标上方弹出液态玻璃菜单，自动适配 DPI 与工作区防越界并播放 iOS 弹性入场动效。
    public void ShowAtScreenPoint(int screenX, int screenY)
    {
        RefreshVisualState();
        Opacity = 0;
        Show();
        UpdateLayout();

        var source = PresentationSource.FromVisual(this);
        var scaleX = source?.CompositionTarget?.TransformToDevice.M11 ?? 1.0;
        var scaleY = source?.CompositionTarget?.TransformToDevice.M22 ?? 1.0;
        var cursorDipX = screenX / Math.Max(0.5, scaleX);
        var cursorDipY = screenY / Math.Max(0.5, scaleY);

        var work = SystemParameters.WorkArea;
        var w = ActualWidth > 1 ? ActualWidth : Width;
        var h = ActualHeight > 1 ? ActualHeight : 380;

        // 优先向右下方任务栏左上方展开，贴合 Windows 原生托盘弹窗肌肉记忆
        var left = cursorDipX - w + 28;
        var top = cursorDipY - h + 6;
        if (left < work.Left + 6) left = Math.Min(cursorDipX - 18, work.Right - w - 6);
        if (left + w > work.Right - 6) left = work.Right - w - 6;
        if (top < work.Top + 6) top = Math.Min(cursorDipY + 8, work.Bottom - h - 6);
        if (top + h > work.Bottom - 6) top = work.Bottom - h - 6;

        Left = Math.Max(work.Left + 4, left);
        Top = Math.Max(work.Top + 4, top);
        var hwnd = new WindowInteropHelper(this).Handle;
        if (hwnd != nint.Zero) SetForegroundWindow(hwnd);
        Activate();
        PlayEntranceAnimation();
    }

    public void RefreshVisualState()
    {
        MenuGlass.IsLightTheme = _vm.IsLightTheme;
        var song = _vm.CurrentSong;
        TrackTitleText.Text = song?.Title ?? "Coda-Omni";
        TrackSubtitleText.Text = song is not null
            ? $"{song.ArtistText} · {_vm.QualityLabel}"
            : "选一首音乐开始聆听";

        PlayPauseGlyph.Icon = _vm.IsPlaying ? "pause" : "play";

        if (_vm.IsCurrentSongLiked)
        {
            HeartGlyph.Tint = HeartLikedBrush;
        }
        else
        {
            HeartGlyph.SetResourceReference(Views.Shell.CodaGlyphIcon.TintProperty, "TextTertiaryBrush");
        }

        VolumeGlyph.Icon = _vm.Volume <= 0.001 ? "volumeMute" : "volumeHigh";

        var lyricsOn = _isLyricsVisibleProvider();
        LyricsStatusText.Text = lyricsOn ? "已开启" : "已关闭";
        if (lyricsOn)
        {
            LyricsStatusPill.Background = ActivePillBgBrush;
            LyricsStatusText.Foreground = HeartLikedBrush;
        }
        else
        {
            LyricsStatusPill.SetResourceReference(System.Windows.Controls.Border.BackgroundProperty, "BadgeBgBrush");
            LyricsStatusText.SetResourceReference(System.Windows.Controls.TextBlock.ForegroundProperty, "TextSecondaryBrush");
        }

        var locked = _isLyricsLockedProvider();
        LyricsLockText.Text = locked ? "已锁定" : "未锁定";
        if (locked)
        {
            LyricsLockPill.Background = ActivePillBgBrush;
            LyricsLockText.Foreground = HeartLikedBrush;
        }
        else
        {
            LyricsLockPill.SetResourceReference(System.Windows.Controls.Border.BackgroundProperty, "BadgeBgBrush");
            LyricsLockText.SetResourceReference(System.Windows.Controls.TextBlock.ForegroundProperty, "TextSecondaryBrush");
        }

        ThemeModeLabel.Text = _vm.IsLightTheme ? "切换深色外观" : "切换浅色外观";
        ThemeModePillText.Text = _vm.IsLightTheme ? "浅色" : "深色";
        ThemeModeGlyph.Icon = _vm.IsLightTheme ? "themeDark" : "themeLight";
    }

    private void PlayEntranceAnimation()
    {
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.28 };
        var fade = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(220);
        BeginAnimation(OpacityProperty, new DoubleAnimation(0.0, 1.0, TimeSpan.FromMilliseconds(150)) { EasingFunction = fade });
        CardScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.92, 1.0, dur) { EasingFunction = spring });
        CardScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.92, 1.0, dur) { EasingFunction = spring });
        CardTranslate.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(10.0, 0.0, dur) { EasingFunction = spring });
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MainViewModel.CurrentSong)
            or nameof(MainViewModel.IsPlaying)
            or nameof(MainViewModel.IsCurrentSongLiked)
            or nameof(MainViewModel.Volume)
            or nameof(MainViewModel.QualityLabel)
            or nameof(MainViewModel.IsLightTheme))
        {
            Dispatcher.BeginInvoke(RefreshVisualState);
        }
    }

    private void CloseSafely()
    {
        if (_isClosing) return;
        _isClosing = true;
        try { Close(); } catch { }
    }

    private void OnNowPlayingHeaderClick(object sender, MouseButtonEventArgs e)
    {
        CloseSafely();
        RestoreMainRequested?.Invoke();
    }

    private void OnLikeClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        _vm.ToggleLikeCurrent();
        RefreshVisualState();
    }

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => _vm.TogglePlayPause();
    private async void OnPrevClick(object sender, RoutedEventArgs e) => await _vm.PlayPreviousAsync();
    private async void OnNextClick(object sender, RoutedEventArgs e) => await _vm.PlayNextAsync(true);

    private void OnToggleMuteClick(object sender, RoutedEventArgs e)
    {
        if (_vm.Volume > 0.01)
        {
            _lastNonZeroVolume = _vm.Volume;
            _vm.Volume = 0;
        }
        else
        {
            _vm.Volume = _lastNonZeroVolume > 0.05 ? _lastNonZeroVolume : 0.8;
        }
        RefreshVisualState();
    }

    private void OnTrayVolumeMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (e.Delta == 0) return;
        _vm.AdjustVolumeByDelta(e.Delta > 0 ? 0.05 : -0.05);
        RefreshVisualState();
        e.Handled = true;
    }

    private void OnCycleLoopClick(object sender, RoutedEventArgs e) => _vm.CycleLoopMode();

    private void OnToggleLyricsClick(object sender, RoutedEventArgs e)
    {
        ToggleLyricsRequested?.Invoke();
        RefreshVisualState();
    }

    private void OnToggleLyricsLockClick(object sender, RoutedEventArgs e)
    {
        ToggleLyricsLockRequested?.Invoke();
        RefreshVisualState();
    }

    private void OnRestoreClick(object sender, RoutedEventArgs e)
    {
        CloseSafely();
        RestoreMainRequested?.Invoke();
    }

    private void OnToggleThemeClick(object sender, RoutedEventArgs e)
    {
        ToggleThemeRequested?.Invoke();
        Dispatcher.BeginInvoke(DispatcherPriority.ApplicationIdle, RefreshVisualState);
    }

    private void OnOpenSettingsClick(object sender, RoutedEventArgs e)
    {
        CloseSafely();
        OpenSettingsRequested?.Invoke();
    }

    private void OnExitClick(object sender, RoutedEventArgs e)
    {
        CloseSafely();
        ExitAppRequested?.Invoke();
    }

    /// 供自动化视觉验收输出托盘液态玻璃右键菜单高分辨率截图。
    public async Task CapturePreviewAsync(string outPath)
    {
        _suppressAutoClose = true;
        RefreshVisualState();
        if (!string.IsNullOrWhiteSpace(_vm.CurrentSong?.CoverUrl))
        {
            for (var i = 0; i < 16 && TrackCoverImage.Source is null; i++)
            {
                await Task.Delay(60);
            }
        }
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        UpdateLayout();
        await Task.Delay(120);
        var dpi = VisualTreeHelper.GetDpi(CaptureRoot);
        var pxW = Math.Max(1, (int)Math.Round(CaptureRoot.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(CaptureRoot.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(CaptureRoot);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(rtb));
        using var fs = File.Create(outPath);
        encoder.Save(fs);
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetForegroundWindow(nint hWnd);
}
