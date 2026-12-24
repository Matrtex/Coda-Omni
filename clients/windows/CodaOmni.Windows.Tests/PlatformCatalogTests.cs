// 用本机模拟桥接验证平台页的版本展示、目录刷新、更新确认与失败回执。

using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;
using CodaOmni.Windows.Views.Pages;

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
        var name = new string('音', 80);
        var accounts = new { platforms = new[] { new
        {
            source = new { id = "different-source", pluginId = id, name },
            auth = new { supported = true, enabled = true, loggedIn = true, hasLibrary = false },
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
        var initial = Task.WhenAll(vm.RefreshPluginsAsync(), vm.RefreshPlatformAccountsAsync());
        for (var i = 0; i < 3; i++)
        {
            var ctx = await Next();
            Reply(ctx, ctx.Request.Url!.AbsolutePath switch
            {
                "/api/auth/summary" => accounts,
                "/api/plugins" => Manifests("1.2.0"),
                "/api/bootstrap" => new { error = "模拟离线", availablePlatforms = Array.Empty<object>() },
                _ => throw new InvalidOperationException("不应自动安装"),
            });
        }
        await initial;
        var account = vm.PlatformAccounts.Single();
        Check(account.PluginVersionLabel == "v1.2.0", "无远端目录仍可查看本机清单版本");

        async Task Refresh(object catalog, int status = 200)
        {
            var refresh = vm.RefreshCatalogDiscoveryAsync();
            Check(!vm.CanManageCatalog, "检查进行中防止重复操作");
            await vm.RefreshCatalogDiscoveryAsync();
            var requests = new[] { await Next(), await Next() };
            var local = requests.Single(x => x.Request.Url!.AbsolutePath == "/api/plugins");
            var remote = requests.Single(x => x.Request.Url!.PathAndQuery == "/api/bootstrap?refresh=1");
            Check(requests.All(x => x.Request.HttpMethod == "GET"), "检查更新仅读取清单和远端目录");
            Reply(remote, catalog, status);
            Reply(local, Manifests("1.2.0"));
            await refresh;
            Check(vm.CanManageCatalog, "检查结束后恢复操作");
        }

        await Refresh(Directory("1.10.0"));
        var update = account.AvailableUpdate!;
        Check(update == vm.RepoFeedItems.Single() && account.PluginVersionLabel == "v1.2.0 → v1.10.0",
            "以本机版本为准并按插件 ID 关联异名声源");
        Check(vm.AvailableRepoItems.Count == 0 && vm.HasDownloadableRepoItemsVisibility == Visibility.Visible &&
            vm.CatalogBatchLabel == "全部更新" && vm.CatalogFeedback.Contains("1 个可更新"),
            "全已安装时仍可更新，避免重复展示更新卡片");

        var page = new PlatformsPageView { DataContext = vm };
        var window = new Window { Content = page, ShowActivated = false, ShowInTaskbar = false };
        var bounds = new Size(668, 1200);
        await Dispatcher.Yield(DispatcherPriority.Loaded);
        page.Measure(bounds);
        page.Arrange(new Rect(bounds));
        await Dispatcher.Yield(DispatcherPriority.Loaded);
        page.UpdateLayout();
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
        }

        await Refresh(new { error = "模拟离线", availablePlatforms = Array.Empty<object>() });
        Check(account.AvailableUpdate == update && vm.CatalogFeedback.Contains("保留"), "错误字段不清空上次结果");
        await Refresh(new { }, 503);
        Check(account.AvailableUpdate == update && vm.CatalogFeedback.Contains("失败"), "HTTP 失败不误报刷新成功");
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
        await Refresh(new
        {
            configured = true,
            availablePlatforms = new[] { new
            {
                id = "new-plugin", name, version = "2.0.0", url = "https://example.invalid/plugin",
            } }
        });
        Check(vm.AvailableRepoItems.Single().VersionBadge == "v2.0.0" && vm.CatalogBatchLabel == "获取全部",
            "未安装项显示可获取版本");
        await Dispatcher.Yield(DispatcherPriority.Loaded);
        page.Measure(bounds);
        page.Arrange(new Rect(bounds));
        await Dispatcher.Yield(DispatcherPriority.Loaded);
        Check(Children<TextBlock>(page).Any(t => t.Text == "v2.0.0" && t.ActualWidth > 0),
            "获取卡片已展示可下载版本");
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
