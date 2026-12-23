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
                or nameof(MainViewModel.IsStageBrightBackdrop)
                or nameof(MainViewModel.IsShowingSearchResults))
            {
                SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.SelectedPlatformId, _vm.IsLightTheme);
                UpdateCaptionButtonsForStage();
                UpdateTopBarToolIcons();
                if (e.PropertyName == nameof(MainViewModel.ActivePage))
                {
                    SyncLazySecondaryPages(_vm.ActivePage);
                    SyncNowPlayingStageTransition(_vm.ActivePage == "lyrics", instant: false);
                    if (_vm.ActivePage is "collection" or "album" or "playlist" or "search" or "discover")
                    {
                        MainContentScroll.ScrollToVerticalOffset(0);
                    }
                    else if (_vm.ActivePage == "artist")
                    {
                        ArtistDetailScroll.ScrollToVerticalOffset(0);
                        TopScrollDissolveCurtain.Opacity = 0.0;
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
        PreviewMouseDown += OnWindowPreviewMouseDown;
    }

    private void OnWindowPreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (SidebarControl is { IsSourcePopoverOpen: true } && e.OriginalSource is DependencyObject dep)
        {
            DependencyObject? cur = dep;
            while (cur is not null)
            {
                if (ReferenceEquals(cur, SidebarControl)) return;
                cur = VisualTreeHelper.GetParent(cur);
            }
            SidebarControl.CloseSourcePopover();
        }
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
        TopBarControls.Margin = maximized ? new Thickness(0, 6, 10, 0) : new Thickness(0, 9, 10, 0);
        TopBarControls.UpdateWindowStateIcon(maximized);
    }

    private void OnViewportSizeChanged(object sender, SizeChangedEventArgs e) => UpdateWindowChromeGeometry();

    private void OnWindowStateChanged(object? sender, EventArgs e)
    {
        UpdateWindowChromeGeometry();
        HandleWindowVisibilityOrStateForMemory(WindowState == WindowState.Minimized || !IsVisible);
        SyncLiquidGlassBackdrop();
    }

    private void ToggleMaximizeRestore() =>
        WindowState = WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;

    private void OnMinimizeClick(object? sender, EventArgs e) => WindowState = WindowState.Minimized;
    private void OnMaximizeRestoreClick(object? sender, EventArgs e) => ToggleMaximizeRestore();
    private void OnCloseClick(object? sender, EventArgs e) => HandleUserCloseRequest();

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
        HandleWindowVisibilityOrStateForMemory(isBackground: true);
        _tray.ShowMinimizedBalloonOnce();
    }

    private void RestoreFromTray()
    {
        HandleWindowVisibilityOrStateForMemory(isBackground: false);
        Show();
        if (WindowState == WindowState.Minimized) WindowState = WindowState.Normal;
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
        WindowOuterDropShadow.Opacity = light ? 0.22 : 0.38;
        DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !light);
        FloatingPlayerBar.ApplyThemeGlassTuning(light);
        CenterToastHost.ApplyTheme(light);
        PlayQueueDrawerHost.ApplyTheme(light);
        SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.SelectedPlatformId, _vm.IsLightTheme);
        FilmGrainHelper.ApplyPosterCanvas(WorkspacePosterGrainLayer, light);
        UpdateCaptionButtonsForStage();
        UpdateTopBarToolIcons();
        SyncLiquidGlassBackdrop();
    }

    private void UpdateTopBarToolIcons() => SyncTopBarControlsAppearance();

    private void UpdateCaptionButtonsForStage() => SyncTopBarControlsAppearance();

    private void SyncTopBarControlsAppearance() =>
        TopBarControls.ApplyAppearance(
            isLightTheme: _vm.IsLightTheme,
            isLyricsStage: _vm.ActivePage == "lyrics",
            isStageBrightBackdrop: _vm.IsStageBrightBackdrop,
            isSettingsActive: _vm.ActivePage == "settings");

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

    private Point GetThemeButtonOriginInBorder() =>
        TopBarControls.GetThemeOriginIn(WindowOuterBorder);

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
        _ = _vm.InitializeLocalLibraryAsync();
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
        TopBarControls?.SyncBackdrop(overlaySource);
        SidebarControl?.SyncLiquidGlassBackdrops();
    }

    private void OnWorkspaceVisualChanged(object sender, RoutedEventArgs e)
    {
        if (e is System.Windows.Controls.ScrollChangedEventArgs sc && Math.Abs(sc.VerticalChange) > 0.5)
        {
            Views.Shell.HorizontalCarouselShelf.NotifyVerticalPageScroll();
        }
        if (TopScrollDissolveCurtain is not null)
        {
            if (_vm.ActivePage == "artist" && ArtistDetailScroll is not null)
            {
                TopScrollDissolveCurtain.Opacity = Math.Clamp((ArtistDetailScroll.VerticalOffset - 220.0) / 80.0, 0.0, 1.0);
            }
            else if (MainContentScroll is not null)
            {
                TopScrollDissolveCurtain.Opacity = Math.Clamp(MainContentScroll.VerticalOffset / 28.0, 0.0, 1.0);
            }
        }
        SyncLiquidGlassBackdrop();
    }
    private void OnFloatingBarVisualChanged(object? sender, EventArgs e) => SyncLiquidGlassBackdrop();
    private void OnSearchNavRequested(object? sender, EventArgs e) => SearchHubPage.FocusSearchInput();
    private void OnToggleQueueDrawerRequested(object? sender, EventArgs e)
    {
        var overlaySource = _vm.ActivePage == "lyrics" && NowPlayingStage is not null
            ? NowPlayingStage.StageBackdropElement
            : WorkspaceBackdropSource;
        PlayQueueDrawerHost.Toggle(_vm.IsLightTheme, overlaySource);
    }
    private void OnTitleBarSettingsClick(object? sender, EventArgs e) => _vm.ActivePage = _vm.ActivePage == "settings" ? "home" : "settings";
    private async void OnTitleBarThemeToggleClick(object? sender, EventArgs e) => await ToggleThemeWithWaveAsync();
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

    private async void OnImportAudioRequested(object? sender, EventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择本地音频文件",
            Multiselect = true,
            Filter = "音频文件|*.mp3;*.flac;*.m4a;*.wav;*.aac;*.ogg;*.wma|所有文件|*.*"
        };
        if (dlg.ShowDialog() == true)
        {
            _vm.ActivePage = "home";
            await _vm.ImportFilesAsync(dlg.FileNames);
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
        // Ctrl+K 全局直达 Apple Music 风格搜索页并聚焦右侧居中胶囊搜索栏
        if (e.Key == Key.K && (Keyboard.Modifiers & ModifierKeys.Control) == ModifierKeys.Control)
        {
            if (_vm.ActivePage == "lyrics") _vm.CloseNowPlaying();
            _vm.OpenSearchHubView();
            SearchHubPage.FocusSearchInput();
            e.Handled = true;
            return;
        }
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
                if (SidebarControl is { IsSourcePopoverOpen: true })
                {
                    SidebarControl.CloseSourcePopover();
                    e.Handled = true;
                }
                else if (PlayQueueDrawerHost.IsOpen)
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
            _vm.ActivePage = "home";
            await _vm.ImportFilesAsync(audioFiles);
        }
    }
}
