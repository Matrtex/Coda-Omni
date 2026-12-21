// Windows 原生主窗口外壳后台逻辑：托管无边框平滑圆角窗口、深浅主题字典、内置 Bridge 进程、文件拖放与对话框调度。

using System.ComponentModel;
using System.IO;
using System.Windows;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views;

public partial class MainWindow : Window
{
    private const double OuterCornerRadius = 24.0;
    private static readonly Geometry MaximizeIconGeometry = Geometry.Parse("M 1.5,1.5 H 9.5 V 9.5 H 1.5 Z");
    private static readonly Geometry RestoreIconGeometry = Geometry.Parse("M 3,1 H 9.5 V 7.5 M 1,3.5 H 7.5 V 10 H 1 Z");

    private readonly MainViewModel _vm = new();
    private readonly BridgeProcessHost _bridgeHost = new();
    private readonly SystemTrayService _tray = new();
    private DesktopLyricsWindow? _lyricsWindow;
    private TrayContextMenuWindow? _trayMenuWindow;
    private ResourceDictionary? _lightThemeDict;
    private bool _isThemeWaveRunning;
    private bool _nowPlayingShown;
    private bool _allowRealExit;

    public MainWindow()
    {
        InitializeComponent();
        DataContext = _vm;
        _vm.ToastRequested += msg => Dispatcher.Invoke(() =>
        {
            var useLight = _vm.ActivePage == "lyrics" ? _vm.IsStageBrightBackdrop : _vm.IsLightTheme;
            CenterToastHost.Show(msg, useLight);
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, SyncLiquidGlassBackdrop);
        });
        _vm.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName is nameof(MainViewModel.CurrentSong) or nameof(MainViewModel.IsPlaying))
            {
                var song = _vm.CurrentSong;
                _tray.UpdateTooltip(song is null
                    ? "Coda-Omni · 正在后台运行"
                    : $"Coda-Omni · {song.Title} - {song.ArtistText}");
            }
            if (e.PropertyName is nameof(MainViewModel.ActivePage)
                or nameof(MainViewModel.SelectedPlatformId)
                or nameof(MainViewModel.ActivePlaylist)
                or nameof(MainViewModel.EnabledPlatforms)
                or nameof(MainViewModel.IsStageBrightBackdrop))
            {
                SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.SelectedPlatformId, _vm.IsLightTheme);
                UpdateCaptionButtonsForStage();
                UpdateTopBarToolIcons();
                if (e.PropertyName == nameof(MainViewModel.ActivePage))
                {
                    SyncNowPlayingStageTransition(_vm.ActivePage == "lyrics", instant: false);
                    if (_vm.ActivePage is "collection" or "artist" or "album" or "playlist")
                    {
                        MainContentScroll.ScrollToVerticalOffset(0);
                    }
                }
                Dispatcher.BeginInvoke(DispatcherPriority.Render, SyncLiquidGlassBackdrop);
            }
        };
        ApplyThemeMode(_vm.IsLightTheme);
        SourceInitialized += (_, _) =>
        {
            DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !_vm.IsLightTheme);
            DwmGlassHelper.AttachFramelessWindowHook(this, () => WindowOuterBorder);
        };
        Loaded += async (_, _) => await OnWindowLoadedAsync();
        Closed += (_, _) =>
        {
            _tray.Dispose();
            _trayMenuWindow?.Close();
            _lyricsWindow?.Close();
            _bridgeHost.Dispose();
        };
        PreviewKeyDown += OnWindowPreviewKeyDown;
    }

    private void UpdateWindowChromeGeometry()
    {
        var maximized = WindowState == WindowState.Maximized;
        var radius = maximized ? 0.0 : OuterCornerRadius;
        WindowShadowHost.Margin = maximized ? new Thickness(0) : new Thickness(10);
        WindowShadowBackdrop.Visibility = maximized ? Visibility.Collapsed : Visibility.Visible;
        WindowShadowBackdrop.CornerRadius = radius;
        WindowOuterBorder.CornerRadius = radius;
        WindowOuterBorder.ClipContent = !maximized;
        WindowOuterStroke.CornerRadius = radius;
        WindowOuterStroke.BorderThickness = maximized ? 0.0 : 0.75;
        MaximizeGlyph.Data = maximized ? RestoreIconGeometry : MaximizeIconGeometry;
    }

    private void OnViewportSizeChanged(object sender, SizeChangedEventArgs e) => UpdateWindowChromeGeometry();

    private void OnWindowStateChanged(object? sender, EventArgs e)
    {
        UpdateWindowChromeGeometry();
        SyncLiquidGlassBackdrop();
    }

    private void ToggleMaximizeRestore() =>
        WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;

    private void OnMinimizeClick(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
    private void OnMaximizeRestoreClick(object sender, RoutedEventArgs e) => ToggleMaximizeRestore();
    private void OnCloseClick(object sender, RoutedEventArgs e) => HandleUserCloseRequest();

    private void OnWindowClosing(object? sender, CancelEventArgs e)
    {
        if (_allowRealExit) return;
        e.Cancel = true;
        HandleUserCloseRequest();
    }

    private void HandleUserCloseRequest()
    {
        switch (_vm.CloseBehavior)
        {
            case "minimize":
                MinimizeToTray();
                return;
            case "exit":
                ExitApplicationCompletely();
                return;
        }

        var dlg = new CloseBehaviorDialog("minimize") { Owner = this };
        if (dlg.ShowDialog() != true) return;
        if (dlg.RememberChoice)
        {
            _vm.CloseBehavior = dlg.SelectedAction;
        }
        if (dlg.SelectedAction == "minimize")
        {
            MinimizeToTray();
        }
        else
        {
            ExitApplicationCompletely();
        }
    }

    private void EnsureTrayAttached()
    {
        if (_tray.IsAttached) return;
        _tray.RestoreRequested += (_, _) => Dispatcher.Invoke(RestoreFromTray);
        _tray.ContextMenuRequested += (_, pt) => Dispatcher.Invoke(() => ShowTrayContextMenu(pt.ScreenX, pt.ScreenY));
        _tray.TogglePlayRequested += (_, _) => Dispatcher.Invoke(() => _vm.TogglePlayPause());
        _tray.PrevTrackRequested += (_, _) => Dispatcher.Invoke(async () => await _vm.PlayPreviousAsync());
        _tray.NextTrackRequested += (_, _) => Dispatcher.Invoke(async () => await _vm.PlayNextAsync(true));
        _tray.ExitRequested += (_, _) => Dispatcher.Invoke(ExitApplicationCompletely);
        _tray.Attach(this, () => _vm.IsPlaying);
    }

    private void ShowTrayContextMenu(int screenX, int screenY)
    {
        try { _trayMenuWindow?.Close(); } catch { }
        var menu = new TrayContextMenuWindow(
            _vm,
            isLyricsVisibleProvider: () => _lyricsWindow is { IsVisible: true },
            isLyricsLockedProvider: () => _lyricsWindow is { IsLocked: true }
        );
        menu.RestoreMainRequested += RestoreFromTray;
        menu.OpenSettingsRequested += () =>
        {
            RestoreFromTray();
            _vm.ActivePage = "settings";
        };
        menu.ToggleThemeRequested += async () => await ToggleThemeWithWaveAsync();
        menu.ToggleLyricsRequested += () => OnToggleDesktopLyricsRequested(this, EventArgs.Empty);
        menu.ToggleLyricsLockRequested += ToggleDesktopLyricsLock;
        menu.ExitAppRequested += ExitApplicationCompletely;
        menu.Closed += (_, _) =>
        {
            if (ReferenceEquals(_trayMenuWindow, menu)) _trayMenuWindow = null;
        };
        _trayMenuWindow = menu;
        menu.ShowAtScreenPoint(screenX, screenY);
    }

    private void ToggleDesktopLyricsLock()
    {
        if (_lyricsWindow is null)
        {
            _lyricsWindow = new DesktopLyricsWindow { DataContext = _vm };
            _lyricsWindow.Show();
        }
        else if (!_lyricsWindow.IsVisible)
        {
            _lyricsWindow.Show();
        }
        _lyricsWindow.SetLocked(!_lyricsWindow.IsLocked);
    }

    private void MinimizeToTray()
    {
        EnsureTrayAttached();
        Hide();
        _tray.ShowMinimizedBalloonOnce();
    }

    private void RestoreFromTray()
    {
        Show();
        if (WindowState == WindowState.Minimized)
        {
            WindowState = WindowState.Normal;
        }
        Activate();
        Topmost = true;
        Topmost = false;
        Focus();
        SyncLiquidGlassBackdrop();
    }

    private void ExitApplicationCompletely()
    {
        _allowRealExit = true;
        _tray.Dispose();
        _trayMenuWindow?.Close();
        _lyricsWindow?.Close();
        _bridgeHost.Dispose();
        Application.Current.Shutdown(0);
    }

    private void ApplyThemeMode(bool light)
    {
        _vm.IsLightTheme = light;
        var merged = Application.Current.Resources.MergedDictionaries;
        if (light)
        {
            _lightThemeDict ??= new ResourceDictionary
            {
                Source = new Uri("pack://application:,,,/Styles/CodaThemeLight.xaml", UriKind.Absolute)
            };
            if (!merged.Contains(_lightThemeDict)) merged.Add(_lightThemeDict);
        }
        else if (_lightThemeDict is not null)
        {
            merged.Remove(_lightThemeDict);
        }
        ThemeToggleIcon.Source = Application.Current.TryFindResource(light ? "CodaIconThemeDark" : "CodaIconThemeLight") as ImageSource;
        BtnThemeToggle.ToolTip = light ? "切换到深色外观" : "切换到浅色外观";
        WindowOuterDropShadow.Opacity = light ? 0.22 : 0.38;
        DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !light);
        FloatingPlayerBar.ApplyThemeGlassTuning(light);
        CenterToastHost.ApplyTheme(light);
        PlayQueueDrawerHost.ApplyTheme(light);
        SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.SelectedPlatformId, _vm.IsLightTheme);
        UpdateCaptionButtonsForStage();
        UpdateTopBarToolIcons();
        SyncLiquidGlassBackdrop();
    }

    private void UpdateTopBarToolIcons()
    {
        var neutralTone = _vm.IsLightTheme ? CodaIconTone.InactiveLight : CodaIconTone.InactiveDark;
        var activeTone = _vm.IsLightTheme ? CodaIconTone.ActiveLight : CodaIconTone.Active;
        SettingsToggleIcon.Source = CodaIconFactory.Get(
            "settings",
            _vm.ActivePage == "settings" ? activeTone : neutralTone
        );
    }

    private void UpdateCaptionButtonsForStage()
    {
        if (_vm.ActivePage == "lyrics")
        {
            var ink = _vm.IsStageBrightBackdrop
                ? new SolidColorBrush(Color.FromArgb(0xCC, 0x14, 0x16, 0x20))
                : new SolidColorBrush(Color.FromArgb(0xCC, 0xFF, 0xFF, 0xFF));
            ink.Freeze();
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

    private RenderTargetBitmap CaptureOuterBorderSnapshot()
    {
        var dpi = VisualTreeHelper.GetDpi(WindowOuterBorder);
        var pxW = Math.Max(1, (int)Math.Round(WindowOuterBorder.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(WindowOuterBorder.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(WindowOuterBorder);
        rtb.Freeze();
        return rtb;
    }

    private Point GetThemeButtonOriginInBorder()
    {
        if (BtnThemeToggle is null || WindowOuterBorder.ActualWidth <= 1)
        {
            return new Point(Math.Max(1, WindowOuterBorder.ActualWidth - 110), 18);
        }
        return BtnThemeToggle.TranslatePoint(
            new Point(BtnThemeToggle.ActualWidth / 2.0, BtnThemeToggle.ActualHeight / 2.0),
            WindowOuterBorder
        );
    }

    private async Task ToggleThemeWithWaveAsync()
    {
        if (_isThemeWaveRunning) return;
        var nextLight = !_vm.IsLightTheme;
        if (WindowOuterBorder.ActualWidth <= 1 || WindowOuterBorder.ActualHeight <= 1)
        {
            ApplyThemeMode(nextLight);
            return;
        }
        _isThemeWaveRunning = true;
        try
        {
            var width = WindowOuterBorder.ActualWidth;
            var height = WindowOuterBorder.ActualHeight;
            var radius = WindowState == WindowState.Maximized ? 0.0 : OuterCornerRadius;
            var origin = GetThemeButtonOriginInBorder();

            // 1. 立即截取含底色的完整旧帧并锁住前台覆盖层（彻底杜绝点击闪屏与提前变色）
            ThemeWaveHost.StopWave();
            var oldSnapshot = CaptureOuterBorderSnapshot();
            ThemeWaveHost.FreezeOldFrame(oldSnapshot, width, height, radius);

            // 2. 等待一帧确认锁帧已合成，再在遮罩后方静默切换主题资源与重排
            await Dispatcher.Yield(DispatcherPriority.Render);
            ApplyThemeMode(nextLight);
            await Dispatcher.Yield(DispatcherPriority.Render);
            SyncLiquidGlassBackdrop();

            // 3. 捕获同级 WindowOuterBorder 新主题纹理（前台仍被旧帧无缝锁住），随后零卡顿发射 GPU 液态玻璃折射波
            var newSnapshot = CaptureOuterBorderSnapshot();
            ThemeWaveHost.LaunchShaderWave(origin, oldSnapshot, newSnapshot, nextLight, width, height, radius);
        }
        finally
        {
            _isThemeWaveRunning = false;
        }
    }

    private async Task OnWindowLoadedAsync()
    {
        UpdateWindowChromeGeometry();
        if (await TryHandleScreenshotArgsAsync()) return;
        EnsureTrayAttached();
        await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
        await _vm.InitializeAsync();
    }

    private void SyncLiquidGlassBackdrop()
    {
        if (WorkspaceBackdropSource is null) return;
        FloatingPlayerBar?.SyncBackdrop(WorkspaceBackdropSource);
        var overlaySource = _vm.ActivePage == "lyrics" && NowPlayingStage is not null
            ? NowPlayingStage.StageBackdropElement
            : WorkspaceBackdropSource;
        if (CenterToastHost is { Visibility: Visibility.Visible })
        {
            CenterToastHost.SyncBackdrop(overlaySource);
        }
        if (PlayQueueDrawerHost is { Visibility: Visibility.Visible })
        {
            PlayQueueDrawerHost.SyncBackdrop(overlaySource);
        }
    }

    private void OnWorkspaceVisualChanged(object sender, RoutedEventArgs e)
    {
        if (e is System.Windows.Controls.ScrollChangedEventArgs sc && Math.Abs(sc.VerticalChange) > 0.5)
        {
            Views.Shell.HorizontalCarouselShelf.NotifyVerticalPageScroll();
        }
        if (TopScrollDissolveCurtain is not null && MainContentScroll is not null)
        {
            TopScrollDissolveCurtain.Opacity = Math.Clamp(MainContentScroll.VerticalOffset / 28.0, 0.0, 1.0);
        }
        SyncLiquidGlassBackdrop();
    }
    private void OnFloatingBarVisualChanged(object? sender, EventArgs e) => SyncLiquidGlassBackdrop();
    private void OnToggleQueueDrawerRequested(object? sender, EventArgs e)
    {
        PlayQueueDrawerHost.Toggle(_vm.IsLightTheme);
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, SyncLiquidGlassBackdrop);
    }
    private void OnTitleBarSettingsClick(object sender, RoutedEventArgs e) => _vm.ActivePage = _vm.ActivePage == "settings" ? "home" : "settings";
    private async void OnTitleBarThemeToggleClick(object sender, RoutedEventArgs e) => await ToggleThemeWithWaveAsync();
    private async void OnSettingsThemeToggleRequested(object? sender, EventArgs e) => await ToggleThemeWithWaveAsync();

    private void OnToggleDesktopLyricsRequested(object? sender, EventArgs e)
    {
        if (_lyricsWindow is { IsVisible: true })
        {
            _lyricsWindow.Hide();
            return;
        }
        _lyricsWindow ??= new DesktopLyricsWindow { DataContext = _vm };
        _lyricsWindow.Show();
    }

    private void OnImportAudioRequested(object? sender, EventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择本地音频文件",
            Multiselect = true,
            Filter = "音频文件|*.mp3;*.flac;*.m4a;*.wav;*.aac;*.ogg|所有文件|*.*"
        };
        if (dlg.ShowDialog() == true)
        {
            _vm.ImportFiles(dlg.FileNames);
            _vm.ActivePage = "home";
        }
    }

    private async void OnInstallPluginRequested(object? sender, EventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择音乐平台插件包 (.codaplugin / .qplug)",
            Multiselect = true,
            Filter = "音乐平台插件包|*.codaplugin;*.qplug;*.zip"
        };
        if (dlg.ShowDialog() == true)
        {
            foreach (var file in dlg.FileNames)
            {
                await _vm.InstallPluginZipAsync(file);
            }
        }
    }

    private async void OnInstallLxFileRequested(object? sender, EventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择洛雪音源脚本 (.js)",
            Filter = "洛雪脚本|*.js|所有文件|*.*"
        };
        if (dlg.ShowDialog() == true)
        {
            await _vm.InstallLxScriptFileAsync(dlg.FileName);
        }
    }

    private async void OnRefreshBridgeRequested(object? sender, EventArgs e)
    {
        await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
        await _vm.InitializeAsync();
    }

    private async void OnPlatformLoginRequested(object? sender, PlatformAccountItem platform)
    {
        var dlg = new PlatformAuthDialog(_vm.AuthClient, platform, _vm.IsLightTheme) { Owner = this };
        if (dlg.ShowDialog() == true)
        {
            await _vm.RefreshPlatformAccountsAsync();
            await _vm.RefreshRecommendAsync();
            var who = string.IsNullOrWhiteSpace(dlg.LoggedInNickname) ? string.Empty : $"（{dlg.LoggedInNickname}）";
            _vm.StatusMessage = $"已登录「{platform.Name}」{who}";
        }
    }

    private async void OnWindowPreviewKeyDown(object sender, KeyEventArgs e)
    {
        // 非文本输入框内拦截 Ctrl+A，彻底杜绝 ScrollViewer/面板触发全选或显示系统虚线焦点框
        if (e.Key == Key.A && (Keyboard.Modifiers & ModifierKeys.Control) == ModifierKeys.Control)
        {
            if (Keyboard.FocusedElement is not TextBoxBase)
            {
                e.Handled = true;
            }
            return;
        }
        switch (e.Key)
        {
            case Key.Escape:
                if (PlayQueueDrawerHost.IsOpen)
                {
                    PlayQueueDrawerHost.Close();
                    e.Handled = true;
                }
                else if (_vm.ActivePage == "lyrics")
                {
                    _vm.CloseNowPlaying();
                    e.Handled = true;
                }
                else if (_vm.ActivePage == "playlist")
                {
                    _vm.CloseActivePlaylist();
                    e.Handled = true;
                }
                else if (_vm.ActivePage is "collection" or "artist" or "album")
                {
                    await _vm.NavigateBackFromDetailAsync();
                    e.Handled = true;
                }
                break;
            case Key.Left when _vm.ActivePage == "coverflow":
                CoverFlowPage.StepSelection(-1);
                e.Handled = true;
                break;
            case Key.Right when _vm.ActivePage == "coverflow":
                CoverFlowPage.StepSelection(1);
                e.Handled = true;
                break;
            case Key.MediaPlayPause:
                _vm.TogglePlayPause();
                e.Handled = true;
                break;
            case Key.MediaNextTrack:
                await _vm.PlayNextAsync(true);
                e.Handled = true;
                break;
            case Key.MediaPreviousTrack:
                await _vm.PlayPreviousAsync();
                e.Handled = true;
                break;
        }
    }

    private async void OnWindowDrop(object sender, DragEventArgs e)
    {
        if (!e.Data.GetDataPresent(DataFormats.FileDrop) || e.Data.GetData(DataFormats.FileDrop) is not string[] files)
        {
            return;
        }

        var pluginFiles = new List<string>();
        var lxFiles = new List<string>();
        var audioFiles = new List<string>();

        foreach (var path in files)
        {
            var ext = Path.GetExtension(path).ToLowerInvariant();
            if (ext is ".codaplugin" or ".qplug" or ".zip")
            {
                pluginFiles.Add(path);
            }
            else if (ext == ".js")
            {
                lxFiles.Add(path);
            }
            else
            {
                audioFiles.Add(path);
            }
        }

        foreach (var pkg in pluginFiles)
        {
            await _vm.InstallPluginZipAsync(pkg);
        }
        foreach (var js in lxFiles)
        {
            await _vm.InstallLxScriptFileAsync(js);
        }
        if (audioFiles.Count > 0)
        {
            _vm.ImportFiles(audioFiles);
            _vm.ActivePage = "home";
        }
    }
}
