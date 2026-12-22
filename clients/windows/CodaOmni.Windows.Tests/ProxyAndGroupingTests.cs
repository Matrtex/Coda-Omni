// Windows 端网络代理配置、多平台原生鉴权与歌单分组（侧边栏 + 我的歌单大屏）专项回归测试。

using System.IO;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Tests;

internal static class ProxyAndGroupingTests
{
    public static int RunAll(string? repoRoot)
    {
        var count = 0;

        void AssertTrue(bool cond, string label)
        {
            if (!cond) throw new InvalidOperationException($"断言失败：{label}");
            count++;
        }

        void AssertEqual<T>(T actual, T expected, string label)
        {
            if (!EqualityComparer<T>.Default.Equals(actual, expected))
                throw new InvalidOperationException($"断言失败：{label}，期望={expected}，实际={actual}");
            count++;
        }

        // 1. 代理设置持久化读写回归
        var tmpDir = Path.Combine(Path.GetTempPath(), $"coda-proxy-test-{Guid.NewGuid():N}");
        Directory.CreateDirectory(tmpDir);
        try
        {
            var svc = new LocalLibraryService(tmpDir);
            svc.SaveSettings(new WindowsAppSettings
            {
                IsLightTheme = true,
                ProxyMode = "custom",
                ProxyProtocol = "socks5",
                ProxyHost = "127.0.0.1",
                ProxyPort = 10808,
                ProxyScope = "overseas",
            });
            var loaded = svc.LoadSettings();
            AssertEqual(loaded.ProxyMode, "custom", "代理模式持久化");
            AssertEqual(loaded.ProxyProtocol, "socks5", "代理协议持久化");
            AssertEqual(loaded.ProxyHost, "127.0.0.1", "代理主机持久化");
            AssertEqual(loaded.ProxyPort, 10808, "代理端口持久化");
            AssertEqual(loaded.ProxyScope, "overseas", "智能分流范围持久化");
        }
        finally
        {
            try { Directory.Delete(tmpDir, true); } catch { }
        }

        // 2. 本机桌面 QQ / 微信状态检测器安全返回非空摘要
        var desktop = DesktopAuthDetector.DetectRunningApps();
        AssertTrue(!string.IsNullOrWhiteSpace(desktop.SummaryText), "本机桌面端检测器安全返回状态文案");

        // 3. 平台原生鉴权能力徽标与文案回归（纯插件元数据驱动，零商业平台硬编码）
        var demoPhoneAcc = new PlatformAccountItem
        {
            SourceId = "demo-cloud",
            Name = "演示云乐平台",
            SupportsQr = true,
            SupportsSms = true,
            SupportsPassword = true,
            SupportsCookie = true,
            CustomLoginButtonLabel = "扫码 / 手机登录",
        };
        AssertTrue(demoPhoneAcc.AuthMethodsSummary.Contains("手机验证码") && demoPhoneAcc.AuthMethodsSummary.Contains("密码登录"), "插件鉴权摘要包含手机验证码与密码登录");
        AssertEqual(demoPhoneAcc.LoginButtonLabel, "扫码 / 手机登录", "插件自定义登录按钮文案透传准确");

        var demoMultiQrAcc = new PlatformAccountItem
        {
            SourceId = "demo-multi",
            Name = "演示多通道平台",
            SupportsQr = true,
            SupportsLocalQuick = true,
            SupportsWebLogin = true,
            WebLoginUrl = "https://example.invalid/login",
            WebLoginTitle = "官方网页登录",
            QrChannels = new() { new QrChannelItem { Id = "ch1", Label = "通道 A" }, new QrChannelItem { Id = "ch2", Label = "通道 B" } },
        };
        AssertTrue(demoMultiQrAcc.AuthMethodsSummary.Contains("本机快捷") && demoMultiQrAcc.AuthMethodsSummary.Contains("通道 A / 通道 B"), "多通道插件鉴权摘要动态拼装准确");
        AssertEqual(demoMultiQrAcc.LoginButtonLabel, "扫码 / 快捷登录", "多通道插件默认登录按钮文案准确");

        // 4. 我的歌单按平台与创建/收藏分组（侧边栏 + 大屏分组页筛选）回归
        var vm = new MainViewModel { SuppressSettingsSave = true };
        vm.SelectedPlatformId = "aggregate";
        var demoCreated = new UserPlaylistItem
        {
            Id = "101",
            SourceId = "demo-cloud",
            SourceName = "演示云乐",
            Name = "我喜欢的音乐",
            IsCloud = true,
            GroupId = "demo-cloud:created",
            GroupName = "创建的歌单",
            GroupOrder = 10,
            IsSubscribed = false,
            TrackCount = 88,
        };
        var demoSub = new UserPlaylistItem
        {
            Id = "102",
            SourceId = "demo-cloud",
            SourceName = "演示云乐",
            Name = "深夜爵士精选",
            IsCloud = true,
            GroupId = "demo-cloud:subscribed",
            GroupName = "收藏的歌单",
            GroupOrder = 20,
            IsSubscribed = true,
            TrackCount = 42,
        };
        AssertEqual(demoCreated.ResolvedGroupId, "demo-cloud:created", "云端自建歌单分组 ID");
        AssertEqual(demoSub.ResolvedGroupName, "收藏的歌单", "云端收藏歌单分组名称");
        AssertTrue(demoCreated.SubtitleLine.Contains("演示云乐 · 创建的歌单"), "歌单副标题包含平台与分组信息");

        vm.CreateLocalPlaylist("本地试音碟");
        AssertTrue(vm.GroupedUserPlaylists.Any(g => g.SourceId == "local"), "侧边栏歌单分组包含本地歌单分组");
        vm.OpenHomeCollection("my-playlists");
        AssertEqual(vm.CollectionGroupedPlaylistsVisibility, Visibility.Visible, "打开我的歌单进入分组大屏模式");
        AssertTrue(vm.CollectionGroupFilters.Count >= 2, "我的歌单大屏生成顶部分组筛选胶囊");
        vm.SelectCollectionGroupFilter("local:created");
        AssertEqual(vm.CollectionPlaylistGroups.Count, 1, "点击分组筛选胶囊后精准过滤大屏分组");
        AssertEqual(vm.CollectionPlaylistGroups[0].SourceId, "local", "筛选后分组归属精确");

        // 5. XAML 关键契约回归（代理区、密码登录面板、本机 QQ 检测横幅、侧栏与大屏分组视图）
        if (!string.IsNullOrWhiteSpace(repoRoot))
        {
            var settingsXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "SettingsPageView.xaml"));
            AssertTrue(settingsXaml.Contains("网络与代理") && settingsXaml.Contains("BtnProxyCustom") && settingsXaml.Contains("OnTestProxyClick"), "设置页包含完整的网络与代理功能区");

            var authXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Dialogs", "PlatformAuthDialog.xaml"));
            AssertTrue(authXaml.Contains("PanelPassword") && authXaml.Contains("DesktopClientBanner") && authXaml.Contains("BtnCopyQrImage"), "登录弹窗包含密码面板、本机 QQ/微信状态条与二维码复制按钮");

            var sidebarXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "SidebarView.xaml"));
            AssertTrue(sidebarXaml.Contains("SidebarPlaylistGroupsList") && sidebarXaml.Contains("OnPlaylistGroupHeaderClick"), "侧边栏升级为可折叠平台歌单分组视图");

            var collectionXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "CollectionPageView.xaml"));
            AssertTrue(collectionXaml.Contains("CollectionPlaylistGroups") && collectionXaml.Contains("CollectionGroupFilters"), "我的歌单大屏支持分组筛选胶囊与按平台分组卡片墙");
        }

        return count;
    }
}
