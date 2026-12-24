// Windows 主窗口启动、前台插件更新检查、次级页面懒加载与后台内存裁剪。

using System.Diagnostics;
using System.Runtime;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Threading;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.Views.Pages;

namespace CodaOmni.Windows.Views;

public partial class MainWindow
{
    private DispatcherTimer? _backgroundTrimTimer;

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetProcessWorkingSetSize(IntPtr hProcess, nint dwMinimumWorkingSetSize, nint dwMaximumWorkingSetSize);

    private async void OnWindowLoaded(object sender, RoutedEventArgs e)
    {
        Loaded -= OnWindowLoaded;
        UpdateWindowChromeGeometry();
        if (await TryHandleScreenshotArgsAsync()) return;
        EnsureTrayAttached();
        _ = _vm.InitializeLocalLibraryAsync();
        await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
        await _vm.InitializeAsync();
        if (IsLoaded) StartPluginUpdateChecks();
    }

    private void StartPluginUpdateChecks()
    {
        var timer = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMinutes(5) };
        void CheckIfDue() => _ = _vm.CheckPluginUpdatesIfDueAsync(DateTimeOffset.UtcNow);
        void SyncTimer()
        {
            var visible = IsVisible && WindowState != WindowState.Minimized;
            if (timer.IsEnabled == visible) return;
            timer.IsEnabled = visible;
            if (visible) CheckIfDue();
        }

        timer.Tick += (_, _) => CheckIfDue();
        IsVisibleChanged += (_, _) => SyncTimer();
        StateChanged += (_, _) => SyncTimer();
        Closed += (_, _) => timer.Stop();
        SyncTimer();
    }

    /// 按当前活动页懒挂载对应次级页面并卸载离屏次级页面；进入正在播放大屏时保留底层页以免下滑露出空白。
    private void SyncLazySecondaryPages(string activePage)
    {
        if (activePage == "lyrics") return;

        if (activePage == "discover")
        {
            DiscoverPageHost.Content ??= new SearchPageView();
        }
        else if (DiscoverPageHost.Content is not null)
        {
            DiscoverPageHost.Content = null;
        }

        if (activePage == "album")
        {
            AlbumDetailPageHost.Content ??= new AlbumDetailPageView();
        }
        else if (AlbumDetailPageHost.Content is not null)
        {
            AlbumDetailPageHost.Content = null;
        }

        if (activePage == "collection")
        {
            CollectionPageHost.Content ??= new CollectionPageView();
        }
        else if (CollectionPageHost.Content is not null)
        {
            CollectionPageHost.Content = null;
        }

        if (activePage is "liked" or "playlist")
        {
            LibraryPageHost.Content ??= new LibraryPageView();
        }
        else if (LibraryPageHost.Content is not null)
        {
            LibraryPageHost.Content = null;
        }

        if (activePage == "report")
        {
            ReportPageHost.Content ??= new ReportPageView();
        }
        else if (ReportPageHost.Content is not null)
        {
            ReportPageHost.Content = null;
        }

        if (activePage == "plugins")
        {
            if (PlatformsPageHost.Content is null)
            {
                var view = new PlatformsPageView();
                view.PlatformLoginRequested += OnPlatformLoginRequested;
                view.ImportAudioRequested += OnImportAudioRequested;
                view.RefreshBridgeRequested += OnRefreshBridgeRequested;
                view.InstallPluginRequested += OnInstallPluginRequested;
                view.InstallLxFileRequested += OnInstallLxFileRequested;
                PlatformsPageHost.Content = view;
            }
        }
        else if (PlatformsPageHost.Content is PlatformsPageView oldPlatforms)
        {
            oldPlatforms.PlatformLoginRequested -= OnPlatformLoginRequested;
            oldPlatforms.ImportAudioRequested -= OnImportAudioRequested;
            oldPlatforms.RefreshBridgeRequested -= OnRefreshBridgeRequested;
            oldPlatforms.InstallPluginRequested -= OnInstallPluginRequested;
            oldPlatforms.InstallLxFileRequested -= OnInstallLxFileRequested;
            PlatformsPageHost.Content = null;
        }

        if (activePage == "settings")
        {
            if (SettingsPageHost.Content is null)
            {
                var view = new SettingsPageView();
                view.ToggleThemeRequested += OnSettingsThemeToggleRequested;
                view.ToggleDesktopLyricsRequested += OnToggleDesktopLyricsRequested;
                SettingsPageHost.Content = view;
            }
        }
        else if (SettingsPageHost.Content is SettingsPageView oldSettings)
        {
            oldSettings.ToggleThemeRequested -= OnSettingsThemeToggleRequested;
            oldSettings.ToggleDesktopLyricsRequested -= OnToggleDesktopLyricsRequested;
            SettingsPageHost.Content = null;
        }

        if (activePage == "artist")
        {
            ArtistDetailPageHost.Content ??= new ArtistDetailPageView();
        }
        else if (ArtistDetailPageHost.Content is not null)
        {
            ArtistDetailPageHost.Content = null;
        }
    }

    private void HandleWindowVisibilityOrStateForMemory(bool isBackground)
    {
        if (!isBackground)
        {
            _backgroundTrimTimer?.Stop();
            SyncLazySecondaryPages(_vm.ActivePage);
            return;
        }

        if (_backgroundTrimTimer is null)
        {
            _backgroundTrimTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(3.5) };
            _backgroundTrimTimer.Tick += (_, _) =>
            {
                _backgroundTrimTimer.Stop();
                if (!IsVisible || WindowState == WindowState.Minimized)
                {
                    PerformBackgroundMemoryTrim();
                }
            };
        }
        _backgroundTrimTimer.Stop();
        _backgroundTrimTimer.Start();
    }

    private void PerformBackgroundMemoryTrim()
    {
        if (_vm.ActivePage != "coverflow")
        {
            CoverFlowPage.ReleaseOffscreenMaterials();
        }
        ArtworkImageHelper.TrimCache(maxKeepEntries: 16);
        GCSettings.LargeObjectHeapCompactionMode = GCLargeObjectHeapCompactionMode.CompactOnce;
        GC.Collect(2, GCCollectionMode.Aggressive, blocking: true, compacting: true);
        GC.WaitForPendingFinalizers();
        GC.Collect(2, GCCollectionMode.Aggressive, blocking: true, compacting: true);
        try
        {
            using var proc = Process.GetCurrentProcess();
            SetProcessWorkingSetSize(proc.Handle, -1, -1);
        }
        catch
        {
            // 忽略工作集裁剪权限不足异常
        }
    }
}
