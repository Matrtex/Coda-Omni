// 模拟冷启动和快速切换平台，验证旧热词与旧搜索流不会覆盖当前结果。

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Windows;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Tests;

internal static class DiscoveryTests
{
    public static async Task<int> RunAsync()
    {
        var count = 0;
        void Check(bool value, string message)
        {
            if (!value) throw new InvalidOperationException(message);
            count++;
        }

        using var socket = new TcpListener(IPAddress.Loopback, 0);
        socket.Start();
        var origin = $"http://127.0.0.1:{((IPEndPoint)socket.LocalEndpoint).Port}";
        socket.Stop();
        using var listener = new HttpListener();
        listener.Prefixes.Add(origin + "/");
        listener.Start();
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(12));
        Task<HttpListenerContext> Next() => listener.GetContextAsync().WaitAsync(deadline.Token);
        var previous = ArtworkImageHelper.BridgeBaseUrl;
        try
        {
            var vm = new MainViewModel { SuppressSettingsSave = true, BridgeUrl = origin };
            Check(vm.IsLoadingHome && vm.EmptyHomeNeedPluginsVisibility == Visibility.Collapsed,
                "冷启动时未查询平台前不显示空提示");
            var notified = new HashSet<string?>();
            vm.PropertyChanged += (_, args) => notified.Add(args.PropertyName);
            var load = vm.InitializeAsync();
            var health = await Next();
            health.Response.StatusCode = 503;
            health.Response.Close();
            await load.WaitAsync(deadline.Token);
            Check(!vm.IsLoadingHome && notified.Contains(nameof(vm.EmptyHomeNeedPluginsVisibility))
                && notified.Contains(nameof(vm.EmptyHomeOfflineVisibility)), "离线后应通知首页退出加载");

            vm.BridgeOnline = true;
            vm.SearchPlatformId = "slow";
            var slow = vm.LoadRandomSearchDiscoveryAsync();
            var lateKeywords = await Next();
            vm.SearchPlatformId = "next";
            var next = vm.LoadRandomSearchDiscoveryAsync(true);
            var words = await Next();
            Check(words.Request.QueryString["sourceId"] == "next", "切源应立即重新获取热词");
            words.Response.Close(Encoding.UTF8.GetBytes("""{"keywords":["新主题"]}"""), false);
            var lateSongs = await Next();
            await slow.WaitAsync(deadline.Token);
            lateKeywords.Response.Abort();
            Check(vm.HotSearchKeywords.Single() == "新主题", "已取消的请求不能覆盖新热词");
            vm.SearchPlatformId = "fast";
            var fast = vm.LoadRandomSearchDiscoveryAsync(true);
            var fresh = await Next();
            fresh.Response.Close(Encoding.UTF8.GetBytes("""{"keywords":["当前主题"]}"""), false);
            var songs = await Next();
            Check(songs.Request.Url?.AbsolutePath == "/api/aggregate/search/stream", "新发现应使用流式搜索");
            songs.Response.Close(Encoding.UTF8.GetBytes("""{"sourceId":"fast","songs":[{"id":"current","title":"当前曲目"}]}"""), false);
            await Task.WhenAll(next, fast).WaitAsync(deadline.Token);
            lateSongs.Response.Abort();
            Check(vm.SearchDiscoveryTopic == "当前主题" && vm.SearchResults.Single().Id == "current",
                "取消旧搜索流后应只展示当前平台的曲目");
            var reload = vm.LoadRandomSearchDiscoveryAsync(true);
            var waiting = await Next();
            Check(vm.SearchResults.Single().Id == "current", "换一批时保留已有探索结果");
            waiting.Response.Close(Encoding.UTF8.GetBytes("""{"sourceId":"fast","songs":[]}"""), false);
            await reload.WaitAsync(deadline.Token);
            Check(vm.SearchResults.Single().Id == "current", "空批次不清空已有探索结果");
            return count;
        }
        finally
        {
            ArtworkImageHelper.BridgeBaseUrl = previous;
        }
    }
}
