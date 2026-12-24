// 用本机模拟桥接和隐藏窗口验证平台版本、侧栏更新提醒、目录刷新与安装回执。

using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;
using CodaOmni.Windows.Views.Pages;
using CodaOmni.Windows.Views.Shell;

namespace CodaOmni.Windows.Tests;

internal static class PlatformCatalogTests
{
    public static async Task<int> RunAsync()
    {
        var passed = 0;
        void Check(bool success, string description)
        {
            if (!success) throw new InvalidOperationException("插件中心测试失败，" + description);
            passed++;
        }

        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var endpoint = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
        probe.Stop();
        using var listener = new HttpListener();
        listener.Prefixes.Add(endpoint + "/");
        listener.Start();
        Task<HttpListenerContext> Next() => listener.GetContextAsync().WaitAsync(TimeSpan.FromSeconds(4));
        static void Reply(HttpListenerContext ctx, object body, int status = 200)
        {
            ctx.Response.StatusCode = status;
            ctx.Response.ContentType = "application/json";
            ctx.Response.Close(JsonSerializer.SerializeToUtf8Bytes(body), false);
        }

        const string id = "local-plugin";
        const string nickname = "测试听友";
        var name = new string('音', 80);
        var accounts = new { platforms = new[] { new
        {
            source = new { id = "different-source", pluginId = id, name },
            auth = new
            {
                supported = true, enabled = true, loggedIn = true, hasLibrary = false,
                profile = new { id = "same-user", nickname },
            },
        } } };
        object Manifests(string version) => new { plugins = new[] { new
        {
            id, mode = "enabled", active = true, manifest = new { name, version }
        } } };
        object Directory(string version, bool stale = false) => new
        {
            configured = true, disclaimerAccepted = true, stale,
            availablePlatforms = new[] { new
            {
                id, name = "测试插件", url = "https://example.invalid/plugin", version,
                installed = true, installedVersion = "1.0.0", updateAvailable = true,
            } }
        };
        var vm = new MainViewModel { SuppressSettingsSave = true, BridgeUrl = endpoint };
        async Task LoadSnapshot(object accountData, object plugins, object catalog)
        {
            var load = Task.WhenAll(vm.RefreshPluginsAsync(), vm.RefreshPlatformAccountsAsync());
            for (var i = 0; i < 3; i++)
            {
                var ctx = await Next();
                Check(ctx.Request.HttpMethod == "GET", "加载账号、清单和插件更新只读");
                Reply(ctx, ctx.Request.Url!.AbsolutePath switch
                {
                    "/api/auth/summary" => accountData,
                    "/api/plugins" => plugins,
                    "/api/bootstrap" => catalog,
                    _ => throw new InvalidOperationException("不应自动安装"),
                });
            }
            await load;
        }
        await LoadSnapshot(accounts, Manifests("1.2.0"), new { error = "模拟离线", availablePlatforms = Array.Empty<object>() });
        var account = vm.PlatformAccounts.Single();
        Check(account.PluginVersionLabel == "v1.2.0", "无远端目录仍可查看本机清单版本");

        async Task<(HttpListenerContext Local, HttpListenerContext Remote)> ReadCheck()
        {
            var requests = new[] { await Next(), await Next() };
            var local = requests.Single(x => x.Request.Url!.PathAndQuery == "/api/plugins");
            var remote = requests.Single(x => x.Request.Url!.PathAndQuery == "/api/bootstrap?refresh=1");
            Check(requests.All(x => x.Request.HttpMethod == "GET"), "检查更新仅读取清单和远端目录");
            return (local, remote);
        }

        async Task Refresh(object catalog, int status = 200, string localVersion = "1.2.0")
        {
            var refresh = vm.RefreshCatalogDiscoveryAsync();
            Check(!vm.CanManageCatalog, "检查进行中防止重复操作");
            await vm.RefreshCatalogDiscoveryAsync();
            var (local, remote) = await ReadCheck();
            Reply(remote, catalog, status);
            Reply(local, Manifests(localVersion));
            await refresh;
            Check(vm.CanManageCatalog, "检查结束后恢复操作");
        }

        const double sidebarWidth = 240;
        var sidebar = new SidebarView { DataContext = vm };
        var page = new PlatformsPageView { DataContext = vm };
        var host = new Grid();
        host.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(sidebarWidth) });
        host.ColumnDefinitions.Add(new ColumnDefinition());
        Grid.SetColumn(page, 1);
        host.Children.Add(sidebar);
        host.Children.Add(page);
        var window = new Window { Content = host, ShowActivated = false, ShowInTaskbar = false };
        var reminder = (Button)sidebar.FindName("PluginUpdatesButton");
        var summary = (TextBlock)page.FindName("PluginUpdateSummaryText");
        var badge = (Border)summary.Parent;
        async Task Layout()
        {
            var bounds = new Size(sidebarWidth + 668, 1200);
            await Dispatcher.Yield(DispatcherPriority.Loaded);
            host.Measure(bounds);
            host.Arrange(new Rect(bounds));
            await Dispatcher.Yield(DispatcherPriority.Loaded);
            host.UpdateLayout();
        }

        // 隐藏窗口的 IsVisible 始终为假，检查控件与其实际绑定可见性的容器。
        bool NoReminder() => vm.PluginUpdateCount == 0 && string.IsNullOrEmpty(vm.PluginUpdateDetails)
            && reminder.Visibility == Visibility.Collapsed && badge.Visibility == Visibility.Collapsed;
        bool HasReminder(int count) => vm.PluginUpdateCount == count && vm.PluginUpdateSummary == $"{count} 个插件可更新"
            && reminder.Visibility == Visibility.Visible && badge.Visibility == Visibility.Visible
            && summary.Text == vm.PluginUpdateSummary && AutomationProperties.GetName(reminder) == vm.PluginUpdateSummary
            && Equals(reminder.ToolTip, vm.PluginUpdateDetails) && Equals(badge.ToolTip, vm.PluginUpdateDetails);

        await Layout();
        Check(NoReminder(), "仅有本机插件版本时不显示更新提醒");
        await Refresh(Directory("1.10.0", stale: true));
        await Layout();
        Check(NoReminder(), "过期目录即使版本更高也不产生新提醒");
        await Refresh(Directory("1.10.0"));
        var update = account.AvailableUpdate!;
        Check(update == vm.RepoFeedItems.Single() && account.PluginVersionLabel == "v1.2.0 → v1.10.0",
            "以本机版本为准并按插件 ID 关联异名声源");
        Check(vm.AvailableRepoItems.Count == 0 && vm.HasDownloadableRepoItemsVisibility == Visibility.Visible &&
            vm.CatalogBatchLabel == "全部更新" && vm.CatalogFeedback.Contains("1 个可更新"),
            "全已安装时仍可更新，避免重复展示更新卡片");

        await Layout();
        Check(HasReminder(1) && vm.PluginUpdateDetails.Contains(update.Name)
            && vm.PluginUpdateDetails.Contains("v1.2.0 → v1.10.0"), "侧栏和平台页同步展示更新数量、插件名与实际版本差异");
        var brand = Children<TextBlock>(sidebar).Single(t => t.Text == "Coda-Omni");
        var left = reminder.TranslatePoint(new Point(), sidebar).X;
        var brandRight = brand.TranslatePoint(new Point(brand.ActualWidth, 0), sidebar).X;
        Check(reminder.ActualWidth > 0 && reminder.ActualHeight > 0 && brand.ActualWidth > 0 &&
            left >= brandRight - 0.5 && left + reminder.ActualWidth <= sidebarWidth + 0.5,
            "240 宽侧栏中提醒按钮与品牌文字不重叠且未溢出");
        Check(reminder.Tag is "plugins" && reminder.IsEnabled && vm.ActivePage != "plugins", "更新提醒可直接导航到音乐平台");
        reminder.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        await Dispatcher.Yield(DispatcherPriority.Loaded);
        Check(vm.ActivePage == "plugins" && !update.IsDownloading && vm.CanManageCatalog &&
            vm.AccountPillLabel == nickname && account.LoggedIn, "点击只导航，保留登录账号且不自动下载");
        var action = Children<Button>(page).Single(b => ReferenceEquals(b.DataContext, update));
        var version = Children<TextBlock>(page).Single(t => t.Text == account.PluginVersionLabel);
        Check(action.Visibility == Visibility.Visible && action.Content?.ToString() == "更新",
            "实际平台行展示更新按钮");
        Check(version.ActualWidth > 0 && version.TranslatePoint(new Point(version.ActualWidth, 0), page).X <=
            action.TranslatePoint(new Point(), page).X, "窄窗口下长平台名不会遮挡版本或按钮");

        foreach (var error in new[] { false, true })
        {
            var install = vm.ConnectSingleCatalogPlatformAsync(update);
            var ctx = await Next();
            Check(ctx.Request.Url!.AbsolutePath == "/api/bootstrap/connect" && ctx.Request.HttpMethod == "POST",
                "用户选择后才发送安装请求");
            using var body = await JsonDocument.ParseAsync(ctx.Request.InputStream);
            var data = body.RootElement;
            Check(!data.GetProperty("force").GetBoolean() && data.GetProperty("acceptDisclaimer").GetBoolean() &&
                data.GetProperty("ids").EnumerateArray().Single().GetString() == id, "保留版本保护和同意状态");
            if (error) Reply(ctx, new { installed = new[] { id }, failed = new[] { new { id, error = "模拟失败" } } });
            else Reply(ctx, new { installed = new[] { "other" } });
            await install;
            Check(!update.IsDownloading && vm.CatalogFeedback.Contains("失败"), "失败或回执插件不符不得提示成功");
            Check(HasReminder(1) && account.AvailableUpdate == update, "更新失败后保留已确认的提醒和重试入口");
        }

        await Refresh(new { error = "模拟离线", availablePlatforms = Array.Empty<object>() });
        Check(account.AvailableUpdate == update && vm.CatalogFeedback.Contains("保留"), "错误字段不清空上次结果");
        await Refresh(new { }, 503);
        Check(account.AvailableUpdate == update && vm.CatalogFeedback.Contains("失败"), "HTTP 失败不误报刷新成功");
        Check(HasReminder(1), "目录刷新失败时保留上次已确认更新");
        await Refresh(Directory("1.1.0", stale: true));
        Check(account.AvailableUpdate is null && vm.CatalogFeedback.Contains("缓存") &&
            vm.HasDownloadableRepoItemsVisibility == Visibility.Collapsed, "旧缓存不降级且有提示");
        Check(action.Visibility == Visibility.Collapsed && version.Text == "v1.2.0", "旧版目录隐藏行内更新按钮");
        await Refresh(Directory("v1.2.0+build"));
        Check(!vm.CatalogFeedback.Contains("缓存") && vm.CatalogFeedback.Contains("没有可用更新"),
            "构建后缀不单独触发更新");

        var client = new BridgeClient(endpoint);
        var batch = client.Plugins.ConnectBootstrapPlatformsAsync([id, "second"], acceptDisclaimer: true);
        Reply(await Next(), new
        {
            installed = new[] { id, id },
            failed = new[] { new { id = "second", error = "失败" } }
        });
        Check(await batch is { Installed: 1, Requested: 2, Error: "失败" }, "部分失败按目标 ID 去重确认");

        await Refresh(Directory("1.10.0"));
        var success = vm.ConnectSingleCatalogPlatformAsync(account.AvailableUpdate!);
        Reply(await Next(), new { installed = new[] { id }, failed = Array.Empty<object>() });
        for (var i = 0; i < 4; i++)
        {
            var ctx = await Next();
            Reply(ctx, ctx.Request.Url!.AbsolutePath switch
            {
                "/api/auth/summary" => accounts,
                "/api/plugins" => Manifests("1.10.0"),
                "/api/bootstrap" => Directory("1.10.0"),
                "/api/recommend/stream" => new { tracks = Array.Empty<object>() },
                _ => throw new InvalidOperationException("更新后出现意外请求"),
            });
        }
        await success;
        Check(vm.PlatformAccounts.Single() is { PluginVersionLabel: "v1.10.0", AvailableUpdate: null } &&
            vm.CatalogFeedback.Contains("更新完成"), "成功后刷新实际清单版本并收起更新入口");
        await Layout();
        Check(NoReminder() && vm.AccountPillLabel == nickname, "更新确认后收起两处提醒，仍显示原账号");
        await Refresh(new
        {
            configured = true,
            availablePlatforms = new[] { new
            {
                id = "new-plugin", name, version = "2.0.0", url = "https://example.invalid/plugin",
            } }
        }, localVersion: "1.10.0");
        Check(vm.AvailableRepoItems.Single().VersionBadge == "v2.0.0" && vm.CatalogBatchLabel == "获取全部",
            "未安装项显示可获取版本");
        await Layout();
        Check(NoReminder(), "尚未获取的新插件不计入更新数量");
        Check(Children<TextBlock>(page).Any(t => t.Text == "v2.0.0" && t.ActualWidth > 0),
            "获取卡片已展示可下载版本");

        var shared = new { platforms = new object[] { accounts.platforms[0], new
        {
            source = new { id = "second-source", pluginId = id, name = "另一声源" },
            auth = new { supported = false, enabled = true, loggedIn = false, hasLibrary = false },
        } } };
        await LoadSnapshot(shared, Manifests("1.10.0"), Directory("1.11.0"));
        await Layout();
        Check(vm.PlatformAccounts.Count == 2 && vm.PlatformAccounts.All(p => p.AvailableUpdate?.Id == id)
            && HasReminder(1) && vm.PluginUpdateDetails.Split('\n', StringSplitOptions.RemoveEmptyEntries).Length == 1
            && vm.PluginUpdateDetails.Contains("v1.10.0 → v1.11.0"), "同一插件的多个声源共享一条提醒");
        Check(vm.AccountPillLabel == nickname && vm.ActivePage == "plugins", "重新载入同一账号时保留昵称和当前页面");
        await Refresh(Directory("1.12.0"), localVersion: "1.10.0");
        await Layout();
        Check(HasReminder(1) && vm.PluginUpdateDetails.Contains("v1.10.0 → v1.12.0"),
            "更新数量不变时两处悬浮说明仍同步到最新目标版本");

        await LoadSnapshot(shared, new
        {
            plugins = new[]
            {
                new { id, manifest = new { name, version = "1.10.0" } },
                new { id = "standalone", manifest = new { name = "独立插件", version = "2.0.0" } },
            }
        }, new
        {
            configured = true,
            availablePlatforms = new object[]
            {
                new { id, name = "测试插件", version = "1.12.0", url = "https://example.invalid/plugin" },
                new { id = "standalone", name = "独立插件", version = "2.1.0", url = "https://example.invalid/standalone" },
                new { id = "absent", name = "未确认插件", version = "3.0.0", url = "https://example.invalid/absent",
                    installed = true, installedVersion = "1.0.0", updateAvailable = true },
            }
        });
        await Layout();
        var lines = vm.PluginUpdateDetails.Split('\n', StringSplitOptions.RemoveEmptyEntries);
        Check(HasReminder(2) && lines.Length == 2 &&
            lines.Any(line => line.Contains("测试插件") && line.Contains("v1.10.0 → v1.12.0")) &&
            lines.Any(line => line.Contains("独立插件") && line.Contains("v2.0.0 → v2.1.0")),
            "包括无账号的已安装插件，每个更新独占一行，仅目录声称已安装的条目不提醒");
        var startup = vm.InitializeAsync();
        var routes = new HashSet<string>();
        for (var i = 0; i < 7; i++)
        {
            var ctx = await Next();
            var path = ctx.Request.Url!.AbsolutePath;
            Check(ctx.Request.HttpMethod == "GET" && routes.Add(path), "启动时每个只读接口仅请求一次");
            Reply(ctx, path switch
            {
                "/api/health" or "/api/network/proxy" => new { },
                "/api/search/hot" => new { keywords = Array.Empty<string>() },
                "/api/recommend/stream" => new { tracks = Array.Empty<object>() },
                "/api/auth/summary" => accounts,
                "/api/plugins" => Manifests("1.10.0"),
                "/api/bootstrap" when ctx.Request.Url.Query == "?refresh=1" => Directory("1.11.0"),
                _ => throw new InvalidOperationException("启动检查需刷新目录且不触发额外操作 " + path),
            });
        }
        await startup;
        await Layout();
        var now = DateTimeOffset.UtcNow;
        Check(HasReminder(1) && vm.PluginUpdateDetails.Contains("v1.11.0"), "启动时主动检查插件更新");
        Check(vm.CheckPluginUpdatesIfDueAsync(now.AddMinutes(29)).IsCompletedSuccessfully, "启动后不重复检查");
        var due = now.AddMinutes(30);
        vm.BridgeOnline = false;
        Check(vm.CheckPluginUpdatesIfDueAsync(due).IsCompletedSuccessfully, "本地离线模式跳过检查");
        vm.BridgeOnline = true;
        vm.RepoUrlInput = "https://draft.invalid";
        var automatic = vm.CheckPluginUpdatesIfDueAsync(due);
        var pending = await ReadCheck();
        Check(vm.CanManageCatalog && vm.CheckPluginUpdatesIfDueAsync(due).IsCompletedSuccessfully,
            "自动检查既不锁定手动操作也不重复请求");
        Reply(pending.Local, Manifests("1.10.0"));
        Reply(pending.Remote, Directory("1.12.0"));
        await automatic;
        await Layout();
        Check(HasReminder(1) && vm.PluginUpdateDetails.Contains("v1.12.0") && vm.RepoUrlInput == "https://draft.invalid",
            "定时检查展示新版本且不覆盖用户编辑中的插件源");
        foreach (var status in new[] { 503, 200 })
        {
            due = due.AddMinutes(status == 503 ? 30 : 5);
            var failed = vm.CheckPluginUpdatesIfDueAsync(due);
            var check = await ReadCheck();
            Reply(check.Local, Manifests("1.10.0"));
            Reply(check.Remote, Directory("1.13.0", stale: true), status);
            await failed;
            Check(HasReminder(1) && vm.PluginUpdateDetails.Contains("v1.12.0") &&
                vm.CheckPluginUpdatesIfDueAsync(due.AddMinutes(4)).IsCompletedSuccessfully,
                "自动检查失败或收到旧缓存时保留已确认的版本并延后重试");
        }
        var late = vm.CheckPluginUpdatesIfDueAsync(due.AddMinutes(5));
        var older = await ReadCheck();
        await Refresh(Directory("1.12.0"), localVersion: "1.12.0");
        Reply(older.Remote, Directory("1.13.0"));
        Reply(older.Local, Manifests("1.10.0"));
        await late;
        await Layout();
        Check(NoReminder() && vm.PlatformAccounts.Single().PluginVersionLabel == "v1.12.0",
            "较早发出的定时检查不能覆盖手动检查结果");
        var next = vm.CheckPluginUpdatesIfDueAsync(DateTimeOffset.UtcNow.AddMinutes(31));
        var latest = await ReadCheck();
        Reply(latest.Local, Manifests("1.12.0"));
        Reply(latest.Remote, Directory("1.13.0"));
        await next;
        await Layout();
        Check(HasReminder(1) && vm.CatalogFeedback.Contains("1 个可更新"), "自动发现更新时一并刷新旧的检查结论");
        window.Close();
        return passed;
    }

    private static IEnumerable<T> Children<T>(DependencyObject parent) where T : DependencyObject
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(parent); i++)
        {
            var child = VisualTreeHelper.GetChild(parent, i);
            if (child is T match) yield return match;
            foreach (var descendant in Children<T>(child)) yield return descendant;
        }
    }
}
