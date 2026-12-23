// Windows 主窗口离线演示与实时全功能界面截屏调度部分类（覆盖主页、综合搜索、歌手详情、专辑详情、播放页与评论）。

using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views;

public partial class MainWindow
{
    private async Task<bool> TryHandleScreenshotArgsAsync()
    {
        var args = Environment.GetCommandLineArgs();
        var demoIdx = Array.IndexOf(args, "--screenshot-demo");
        if (demoIdx >= 0 && demoIdx + 1 < args.Length)
        {
            _vm.SuppressSettingsSave = true;
            ApplyThemeMode(light: false);
            var outDir = args[demoIdx + 1];
            Directory.CreateDirectory(outDir);
            ShowcaseDemoService.Populate(_vm);
            _vm.ActivePage = "home";
            SyncNowPlayingStageTransition(open: false, instant: true);
            await Task.Delay(350);
            await CaptureVisualAsync(Path.Combine(outDir, "win-home-dark.png"));
            _vm.ActivePage = "lyrics";
            SyncNowPlayingStageTransition(open: true, instant: true);
            await Task.Delay(250);
            NowPlayingStage.ScrollLyricIntoFocusImmediate();
            await CaptureVisualAsync(Path.Combine(outDir, "win-lyrics-dark.png"));
            ApplyThemeMode(light: true);
            _vm.ActivePage = "home";
            SyncNowPlayingStageTransition(open: false, instant: true);
            await Task.Delay(250);
            await CaptureVisualAsync(Path.Combine(outDir, "win-home-light.png"));
            _allowRealExit = true;
            Application.Current.Shutdown(0);
            return true;
        }

        var readmeIdx = Array.IndexOf(args, "--screenshot-readme");
        if (readmeIdx >= 0 && readmeIdx + 1 < args.Length)
        {
            _vm.SuppressSettingsSave = true;
            ApplyThemeMode(light: false);
            var outDir = args[readmeIdx + 1];
            Directory.CreateDirectory(outDir);
            var probePort = new TcpListener(IPAddress.Loopback, 0);
            probePort.Start();
            var readmePort = ((IPEndPoint)probePort.LocalEndpoint).Port;
            probePort.Stop();
            _vm.BridgeUrl = $"http://127.0.0.1:{readmePort}";
            await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
            await _vm.InitializeAsync();
            await Task.Delay(2600);
            _vm.AnonymizeUserIdentityForScreenshot();

            // 从真实推荐曲目中挑选具备同步歌词的歌曲播放，确保主页胶囊与歌词大屏均呈现真实封面与逐字进度变色
            var candidates = _vm.RecommendTracks.ToList();
            for (var i = 0; i < Math.Min(candidates.Count, 6); i++)
            {
                await _vm.PlaySongsAsync(candidates, i);
                await Task.Delay(1800);
                if (_vm.LyricLines.Count >= 6) break;
            }
            if (_vm.LyricLines.Count > 5)
            {
                var line = _vm.LyricLines[5];
                var span = Math.Max(900, line.EndMs - line.StartMs);
                _vm.SeekToMs(line.StartMs + span * 45 / 100);
            }
            else if (_vm.DurationMs > 30_000)
            {
                _vm.SeekToMs(28_000);
            }
            await Task.Delay(450);

            _vm.ActivePage = "home";
            SyncNowPlayingStageTransition(open: false, instant: true);
            await Task.Delay(1400);
            await CaptureVisualAsync(Path.Combine(outDir, "win-home-dark.png"));

            // 采集真实沉浸式正在播放与逐字进度歌词大屏（深色）
            _vm.ActivePage = "lyrics";
            SyncNowPlayingStageTransition(open: true, instant: true);
            NowPlayingStage.SelectRightPanelMode("lyrics", animate: false);
            await Task.Delay(450);
            NowPlayingStage.ScrollLyricIntoFocusImmediate();
            await CaptureVisualAsync(Path.Combine(outDir, "win-lyrics-dark.png"));
            SyncNowPlayingStageTransition(open: false, instant: true);

            // 采集真实 Windows 3D Cover Flow 封面流（深色）与随机搜索发现页
            _vm.ActivePage = "coverflow";
            SyncNowPlayingStageTransition(open: false, instant: true);
            await Task.Delay(1600);
            await CaptureVisualAsync(Path.Combine(outDir, "win-coverflow-dark.png"));

            _vm.OpenDiscoverView();
            SyncNowPlayingStageTransition(open: false, instant: true);
            await _vm.LoadRandomSearchDiscoveryAsync(forceRefresh: true);
            for (var wait = 0; wait < 30 && _vm.SearchResults.Count == 0; wait++)
            {
                await Task.Delay(220);
            }
            await Task.Delay(800);
            SyncNowPlayingStageTransition(open: false, instant: true);
            await CaptureVisualAsync(Path.Combine(outDir, "win-search-dark.png"));

            // 额外输出歌手电影级通顶 Hero、进度条磨砂聚焦与点击展开音量胶囊验收图（不带 win- 前缀以免写入 README）
            var sampleArtist = _vm.SearchArtists.FirstOrDefault(a => !string.IsNullOrWhiteSpace(a.AvatarUrl))
                ?? _vm.SearchArtists.FirstOrDefault();
            if (sampleArtist is not null)
            {
                await _vm.OpenArtistDetailAsync(sampleArtist.SourceId, sampleArtist.Id, sampleArtist.Name);
                await Task.Delay(2000);
                ArtistDetailScroll.ScrollToVerticalOffset(0);
                await CaptureVisualAsync(Path.Combine(outDir, "preview-artist-dark.png"));
                FloatingPlayerBar.SetPreviewScrubVisual(true, 0.36);
                await CaptureVisualAsync(Path.Combine(outDir, "preview-scrub-frost-dark.png"));
                FloatingPlayerBar.SetPreviewScrubVisual(false);
                FloatingPlayerBar.SetPreviewVolumeExpanded(true);
                await CaptureVisualAsync(Path.Combine(outDir, "preview-volume-expanded-dark.png"));
                FloatingPlayerBar.SetPreviewVolumeExpanded(false);
            }

            ApplyThemeMode(light: true);
            _vm.ActivePage = "home";
            SyncNowPlayingStageTransition(open: false, instant: true);
            await Task.Delay(1200);
            await CaptureVisualAsync(Path.Combine(outDir, "win-home-light.png"));

            _vm.ActivePage = "coverflow";
            SyncNowPlayingStageTransition(open: false, instant: true);
            await Task.Delay(1000);
            await CaptureVisualAsync(Path.Combine(outDir, "win-coverflow-light.png"));

            _allowRealExit = true;
            Application.Current.Shutdown(0);
            return true;
        }

        var inspectIdx = Array.IndexOf(args, "--screenshot-live");
        if (inspectIdx < 0 || inspectIdx + 1 >= args.Length) return false;

        _vm.SuppressSettingsSave = true;
        ApplyThemeMode(light: false);
        var liveOut = args[inspectIdx + 1];
        Directory.CreateDirectory(liveOut);
        // 截图验收模式分配独立临时端口，确保始终拉起最新编译的 coda-bridge.exe 且零干扰用户正在运行的应用实例
        var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var isolatedPort = ((IPEndPoint)probe.LocalEndpoint).Port;
        probe.Stop();
        _vm.BridgeUrl = $"http://127.0.0.1:{isolatedPort}";
        await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
        await _vm.InitializeAsync();
        await Task.Delay(2600);

        // 1. 深色与浅色主页（含单行水平轮播货架、无右侧滚动条、iOS 26 晶透进度胶囊、居中 3 秒轻提示与右侧播放列表抽屉）
        _vm.ActivePage = "home";
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-home-dark.png"), includeShadow: true);
        MainContentScroll.ScrollToVerticalOffset(380);
        await Dispatcher.Yield(DispatcherPriority.Render);
        SyncLiquidGlassBackdrop();
        FloatingPlayerBar.SetPreviewScrubVisual(true, 0.38);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-home-glass-dark.png"), includeShadow: true);
        FloatingPlayerBar.SetPreviewScrubVisual(false);
        MainContentScroll.ScrollToVerticalOffset(0);
        await Dispatcher.Yield(DispatcherPriority.Render);
        SyncLiquidGlassBackdrop();

        var darkSnap = CaptureOuterBorderSnapshot();
        var waveOrigin = GetThemeButtonOriginInBorder();
        ApplyThemeMode(light: true);
        await Dispatcher.Yield(DispatcherPriority.Render);
        SyncLiquidGlassBackdrop();
        var lightSnap = CaptureOuterBorderSnapshot();
        ThemeWaveHost.RenderStaticPreviewFrame(
            waveOrigin, darkSnap, lightSnap, toLight: true,
            WindowOuterBorder.ActualWidth, WindowOuterBorder.ActualHeight, OuterCornerRadius, progress: 0.25
        );
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-theme-wave.png"), includeShadow: true);
        ThemeWaveHost.StopWave();
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-home-light.png"), includeShadow: true);

        // 浅色模式下同时展示：卡片右下角统一液态玻璃播放钮（三柱律动）、居中折射液态玻璃轻提示与底部播放胶囊 1:1 视觉同源核验
        var firstRecPl = _vm.RecommendPlaylists.FirstOrDefault();
        if (firstRecPl is not null) firstRecPl.IsNowPlaying = true;
        CenterToastHost.ShowStaticPreview("正在加载歌单「每日歌曲推荐」…", isLight: true);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-toast-light.png"), includeShadow: true);
        CenterToastHost.HideImmediate();
        if (firstRecPl is not null) firstRecPl.IsNowPlaying = false;

        // 浅色模式下切换首个未登录平台，实机验证侧栏高对比登录引导卡与按钮清晰度
        var firstGuestPlatform = _vm.PlatformAccounts.FirstOrDefault(p => !p.LoggedIn);
        if (firstGuestPlatform is not null)
        {
            await _vm.SelectPlatformFilterAsync(firstGuestPlatform.SourceId);
            await Task.Delay(900);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-guest-platform-light.png"), includeShadow: true);
            await _vm.SelectPlatformFilterAsync("aggregate");
            await Task.Delay(900);
        }

        // 浅色模式下滚动令彩色专辑封面直接经过悬浮胶囊全高度 + 激活 iOS 26 晶透进度胶囊拖拽态，1:1 验证折光与新进度条
        MainContentScroll.ScrollToVerticalOffset(380);
        await Dispatcher.Yield(DispatcherPriority.Render);
        SyncLiquidGlassBackdrop();
        FloatingPlayerBar.SetPreviewScrubVisual(true, 0.38);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-home-glass-light.png"), includeShadow: true);
        TopBarControls.SetPreviewExpanded(true);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-topbar-hover-light.png"), includeShadow: true);
        TopBarControls.SetPreviewExpanded(false);
        FloatingPlayerBar.SetPreviewScrubVisual(false);
        MainContentScroll.ScrollToVerticalOffset(760);
        await Dispatcher.Yield(DispatcherPriority.Render);
        SyncLiquidGlassBackdrop();
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-home-albums-light.png"), includeShadow: true);
        MainContentScroll.ScrollToVerticalOffset(0);
        await Dispatcher.Yield(DispatcherPriority.Render);
        SyncLiquidGlassBackdrop();

        // 打开右侧悬浮液态玻璃播放列表抽屉（填充当前推荐队列后预览）
        if (_vm.RecommendTracks.Count > 0)
        {
            foreach (var item in _vm.RecommendTracks.Take(8)) _vm.AddToPlayQueue(item);
            CenterToastHost.HideImmediate();
            PlayQueueDrawerHost.Open(isLight: true, instant: true, backdropSource: WorkspaceBackdropSource);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-queue-drawer-light.png"), includeShadow: true);
            PlayQueueDrawerHost.Close(instant: true);
        }

        // 2. 「新发现」浏览态与「搜索结果」双态（Apple Music 风格：仅左栏唯一搜索框，右侧清爽大标题，浅色 & 深色双检）
        _vm.OpenDiscoverView();
        MainContentScroll.ScrollToVerticalOffset(0);
        await _vm.LoadRandomSearchDiscoveryAsync(forceRefresh: true);
        await Task.Delay(2000);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-discover-light.png"), includeShadow: true);

        _vm.SearchKeyword = "王菲";
        await _vm.SearchAsync();
        _vm.ActivePage = "search";
        MainContentScroll.ScrollToVerticalOffset(0);
        await Task.Delay(2200);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-search-light.png"), includeShadow: true);
        ApplyThemeMode(light: false);
        TopBarControls.SetPreviewExpanded(true);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-search-dark.png"), includeShadow: true);
        TopBarControls.SetPreviewExpanded(false);

        // 3. 歌手详情页（圆形高清肖像 + 别名统计 + 3 列热门单曲 + 5 列专辑墙）
        var topArtist = _vm.SearchArtists.FirstOrDefault();
        if (topArtist is not null)
        {
            await _vm.OpenArtistDetailAsync(topArtist.SourceId, topArtist.Id, topArtist.Name);
        }
        MainContentScroll.ScrollToVerticalOffset(0);
        await Task.Delay(2200);
        ApplyThemeMode(light: true);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-artist-light.png"), includeShadow: true);
        ApplyThemeMode(light: false);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-artist-dark.png"), includeShadow: true);

        // 4. 专辑详情页（方形圆角封面 + 可点击歌手 + 编号曲目列表）
        var topAlbum = _vm.ArtistAlbums.FirstOrDefault() ?? _vm.SearchAlbums.FirstOrDefault();
        if (topAlbum is not null)
        {
            await _vm.OpenAlbumDetailAsync(topAlbum.SourceId, topAlbum.Id, topAlbum.Name, topAlbum.ArtistName);
            MainContentScroll.ScrollToVerticalOffset(0);
            await Task.Delay(2000);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-album-dark.png"), includeShadow: true);
            ApplyThemeMode(light: true);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-album-light.png"), includeShadow: true);
            ApplyThemeMode(light: false);
        }

        // 5. 设置页（深浅双检，含「网络与代理」模块与自定义/三通道连通性实测）、首次关闭确认液态玻璃弹窗与平台页
        _vm.ActivePage = "settings";
        MainContentScroll.ScrollToVerticalOffset(220);
        await _vm.LoadProxyConfigAsync();
        await _vm.TestProxyConnectivityAsync();
        await _vm.CheckForUpdatesAsync();
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-settings.png"), includeShadow: true);
        var closeDlgDark = new CloseBehaviorDialog("minimize") { Owner = this };
        closeDlgDark.Show();
        await closeDlgDark.CapturePreviewAsync(Path.Combine(liveOut, "win-live-close-dialog-dark.png"));
        closeDlgDark.Close();

        ApplyThemeMode(light: true);
        MainContentScroll.ScrollToVerticalOffset(220);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-settings-light.png"), includeShadow: true);
        _vm.ProxyMode = "custom";
        await Dispatcher.Yield(DispatcherPriority.Render);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-settings-proxy-custom-light.png"), includeShadow: true);
        _vm.ProxyMode = "system";
        MainContentScroll.ScrollToVerticalOffset(0);
        var closeDlgLight = new CloseBehaviorDialog("minimize") { Owner = this };
        closeDlgLight.Show();
        await closeDlgLight.CapturePreviewAsync(Path.Combine(liveOut, "win-live-close-dialog-light.png"));
        closeDlgLight.Close();
        ApplyThemeMode(light: false);

        // 5.1 我的歌单全屏分组页与侧栏分组展示（浅色与深色双检）
        if (_vm.UserPlaylists.Count > 0)
        {
            _vm.OpenHomeCollection("my-playlists");
            MainContentScroll.ScrollToVerticalOffset(0);
            await Task.Delay(900);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-my-playlists-dark.png"), includeShadow: true);
            ApplyThemeMode(light: true);
            await Task.Delay(500);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-my-playlists-light.png"), includeShadow: true);
            ApplyThemeMode(light: false);
        }

        _vm.ActivePage = "plugins";
        MainContentScroll.ScrollToVerticalOffset(0);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-platforms-dark.png"), includeShadow: true);
        ApplyThemeMode(light: true);
        await CaptureVisualAsync(Path.Combine(liveOut, "win-live-platforms-light.png"), includeShadow: true);

        // 5.2 已下载平台登录弹窗实机截图验收（按已安装扩展的实际能力自动覆盖扫码/短信/密码/官方页）
        var qrPlatform = _vm.PlatformAccounts.FirstOrDefault(p => p.SupportsQr);
        if (qrPlatform is not null)
        {
            var qrDlg = new PlatformAuthDialog(_vm.AuthClient, qrPlatform, lightTheme: true) { Owner = this };
            qrDlg.Show();
            await qrDlg.CapturePreviewAsync(Path.Combine(liveOut, "win-live-auth-qr-light.png"), settleMs: 1400);
            qrDlg.Close();
        }
        var smsPlatform = _vm.PlatformAccounts.FirstOrDefault(p => p.SupportsSms);
        if (smsPlatform is not null)
        {
            var smsDlg = new PlatformAuthDialog(_vm.AuthClient, smsPlatform, lightTheme: true) { Owner = this };
            smsDlg.Show();
            smsDlg.PreviewSelectTab("sms");
            await smsDlg.CapturePreviewAsync(Path.Combine(liveOut, "win-live-auth-sms-light.png"), settleMs: 450);
            if (smsPlatform.SupportsPassword)
            {
                smsDlg.PreviewSelectTab("password");
                await smsDlg.CapturePreviewAsync(Path.Combine(liveOut, "win-live-auth-pwd-light.png"), settleMs: 400);
            }
            smsDlg.Close();
        }
        var webPlatform = _vm.PlatformAccounts.FirstOrDefault(p => p.SupportsWebLogin);
        if (webPlatform is not null)
        {
            var webDlg = new PlatformAuthDialog(_vm.AuthClient, webPlatform, lightTheme: true) { Owner = this };
            webDlg.Show();
            webDlg.PreviewSelectTab("web");
            await webDlg.CapturePreviewAsync(Path.Combine(liveOut, "win-live-auth-web-light.png"), settleMs: 450);
            webDlg.Close();
        }
        ApplyThemeMode(light: false);

        // 5.5 歌单详情页（验证顶部返回收起按钮与浅色液态玻璃浮条）
        var samplePl = _vm.RecommendPlaylists.FirstOrDefault() ?? _vm.UserPlaylists.FirstOrDefault();
        if (samplePl is not null)
        {
            ApplyThemeMode(light: true);
            await _vm.OpenPlaylistAsync(samplePl);
            await Task.Delay(1200);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-playlist-light.png"), includeShadow: true);
            _vm.CloseActivePlaylist();
            ApplyThemeMode(light: false);
        }

        if (_vm.RecommendTracks.Count > 0)
        {
            await _vm.PlaySongsAsync(_vm.RecommendTracks.ToList(), 0);
            await Task.Delay(2400);
            if (_vm.LyricLines.Count > 6)
            {
                _vm.SeekToMs(_vm.LyricLines[5].StartMs + 400);
            }
            else if (_vm.DurationMs > 30_000)
            {
                _vm.SeekToMs(28_000);
            }
            _vm.ActivePage = "lyrics";
            SyncNowPlayingStageTransition(open: true, instant: true);
            NowPlayingStage.SelectRightPanelMode("lyrics", animate: false);
            await Task.Delay(350);
            NowPlayingStage.ScrollLyricIntoFocusImmediate();
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-nowplaying.png"), includeShadow: true);

            // 音质弹性切换浮层预览（同步核验评论角标与音质菜单）
            NowPlayingStage.OpenQualityPickerPreview(true);
            await Task.Delay(160);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-nowplaying-quality.png"), includeShadow: true);
            NowPlayingStage.OpenQualityPickerPreview(false);

            NowPlayingStage.SelectRightPanelMode("comments", animate: false);
            await Task.Delay(1800);
            await CaptureVisualAsync(Path.Combine(liveOut, "win-live-comments.png"), includeShadow: true);

            // 6. 托盘原生液态玻璃右键菜单（深浅双检）与无底框液态水波进度桌面歌词
            var trayDark = new TrayContextMenuWindow(_vm, () => true, () => false) { Owner = this };
            trayDark.Show();
            await trayDark.CapturePreviewAsync(Path.Combine(liveOut, "win-live-tray-menu-dark.png"));
            trayDark.Close();

            ApplyThemeMode(light: true);
            var trayLight = new TrayContextMenuWindow(_vm, () => true, () => true) { Owner = this };
            trayLight.Show();
            await trayLight.CapturePreviewAsync(Path.Combine(liveOut, "win-live-tray-menu-light.png"));
            trayLight.Close();
            ApplyThemeMode(light: false);

            var deskLyrics = new DesktopLyricsWindow { DataContext = _vm };
            deskLyrics.Show();
            await deskLyrics.CapturePreviewAsync(Path.Combine(liveOut, "win-live-desktop-lyrics.png"), previewProgress: 0.56, showHoverToolbar: false);
            deskLyrics.Close();
        }

        _allowRealExit = true;
        Application.Current.Shutdown(0);
        return true;
    }

    private async Task CaptureVisualAsync(string outPath, bool includeShadow = false)
    {
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        UpdateWindowChromeGeometry();
        WindowCaptureRoot.UpdateLayout();
        SyncLiquidGlassBackdrop();
        WindowCaptureRoot.UpdateLayout();
        await Task.Delay(180);
        WindowCaptureRoot.UpdateLayout();
        SyncLiquidGlassBackdrop();
        WindowCaptureRoot.UpdateLayout();
        FrameworkElement targetVisual = includeShadow ? WindowCaptureRoot : WindowOuterBorder;
        var dpi = VisualTreeHelper.GetDpi(targetVisual);
        var pxW = Math.Max(1, (int)Math.Round(targetVisual.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(targetVisual.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(targetVisual);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(rtb));
        using var fs = File.Create(outPath);
        encoder.Save(fs);
    }
}
