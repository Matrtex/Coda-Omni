// 模拟快慢平台、跨平台取消、旧版推荐和多尺寸封面请求，验证渐进刷新不会清空内容。

using System.Collections.Specialized;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Tests;

internal static class StreamingExperienceTests
{
    public static async Task<int> RunAsync(string repoRoot)
    {
        var count = 0;
        void Check(bool condition, string message)
        {
            if (!condition) throw new Exception(message);
            count++;
        }

        using var socket = new TcpListener(IPAddress.Loopback, 0);
        socket.Start();
        var origin = $"http://127.0.0.1:{((IPEndPoint)socket.LocalEndpoint).Port}";
        socket.Stop();
        using var listener = new HttpListener();
        listener.Prefixes.Add(origin + "/");
        listener.Start();
        var previous = ArtworkImageHelper.BridgeBaseUrl;
        using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(15));
        Task<HttpListenerContext> Next() => listener.GetContextAsync().WaitAsync(deadline.Token);

        static byte[] Row(string source) => Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new
        {
            sourceId = source,
            tracks = new[] { new { sourceId = source, id = source, title = source } },
            playlists = Array.Empty<object>(),
            albums = Array.Empty<object>()
        }) + "\n");

        static byte[] EmptyRow(string source, bool failed) => Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new
        {
            sourceId = source,
            failed,
            tracks = Array.Empty<object>(),
            playlists = Array.Empty<object>(),
            albums = Array.Empty<object>()
        }) + "\n");

        try
        {
            var vm = new MainViewModel { SuppressSettingsSave = true, BridgeUrl = origin, SelectedPlatformId = "aggregate" };
            var seen = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            var resets = 0;
            vm.RecommendTracks.CollectionChanged += (_, e) =>
            {
                if (e.Action == NotifyCollectionChangedAction.Reset) resets++;
                if (vm.RecommendTracks.Count == 1) seen.TrySetResult();
            };
            var refresh = vm.RefreshRecommendAsync();
            var stream = await Next();
            Check(stream.Request.Url!.AbsolutePath == "/api/recommend/stream", "未使用推荐流");
            stream.Response.ContentType = "application/x-ndjson";
            stream.Response.SendChunked = true;
            await stream.Response.OutputStream.WriteAsync(Row("fast"));
            await stream.Response.OutputStream.FlushAsync();
            await seen.Task.WaitAsync(deadline.Token);
            Check(!refresh.IsCompleted && vm.FeaturedTracks.First().Id == "fast", "快源应先显示");
            var first = vm.RecommendTracks[0];
            await stream.Response.OutputStream.WriteAsync(Encoding.UTF8.GetBytes("invalid\n"));
            await stream.Response.OutputStream.WriteAsync(Row("slow"));
            stream.Response.Close();
            await refresh.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Count == 2 && first == vm.RecommendTracks[0], "慢源追加时复用快源首行");
            Check(!vm.IsLoadingHome && resets == 0, "渐进刷新不应整页重置");

            var retained = vm.RecommendTracks[1];
            var partial = vm.RefreshRecommendAsync();
            var partialStream = await Next();
            partialStream.Response.Close([.. Row("fast"), .. EmptyRow("slow", failed: true)], false);
            await partial.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Count == 2 && vm.RecommendTracks[1] == retained, "仅保留失败源的旧卡片");
            var timedOut = vm.RefreshRecommendAsync();
            var timeoutStream = await Next();
            timeoutStream.Response.Close([.. EmptyRow("fast", true), .. EmptyRow("slow", true)], false);
            await timedOut.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Count == 2 && !vm.IsLoadingHome, "全部平台超时也不能清空同源内容");

            var mixed = vm.RefreshRecommendAsync();
            (await Next()).Response.Close([.. EmptyRow("fast", false), .. EmptyRow("slow", true)], false);
            await mixed.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Single() == retained, "有效空结果应仅移除对应平台，保留其他超时平台");

            var stale = vm.RefreshRecommendAsync();
            var stalled = await Next();
            Check(vm.RecommendTracks.Single() == retained, "同源刷新前保留旧数据");
            var current = vm.SelectPlatformFilterAsync("single");
            var single = await Next();
            Check(single.Request.QueryString["pluginId"] == "single", "切源请求必须隔离");
            single.Response.Close(Row("single"), false);
            await Task.WhenAll(stale, current).WaitAsync(deadline.Token);
            stalled.Response.Abort();
            Check(vm.RecommendTracks.Single().Id == "single", "旧请求不得覆盖当前平台");

            var fallback = vm.RefreshRecommendAsync();
            var missing = await Next();
            missing.Response.StatusCode = 404;
            missing.Response.Close();
            var legacy = await Next();
            Check(legacy.Request.Url!.AbsolutePath == "/api/recommend", "旧内核应回退到原推荐接口");
            legacy.Response.Close(Row("legacy"), false);
            await fallback.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Single().Id == "legacy", "旧内核推荐未显示");

            var prior = vm.RecommendTracks.Single();
            var failedRefresh = vm.RefreshRecommendAsync();
            (await Next()).Response.Close(EmptyRow("single", failed: true), false);
            await failedRefresh.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Single() == prior && !vm.IsLoadingHome, "同源超时应保留原卡片并结束加载");
            var validEmpty = vm.RefreshRecommendAsync();
            (await Next()).Response.Close(EmptyRow("single", failed: false), false);
            await validEmpty.WaitAsync(deadline.Token);
            Check(vm.RecommendTracks.Count == 0 && !vm.IsLoadingHome, "平台明确返回空列表时应清空内容");

            var cover = $"https://example.invalid/{Guid.NewGuid():N}.png";
            var images = new[] { 64, 96, 128, 640 }.Select(size => ArtworkImageHelper.LoadBitmapAsync(cover, size)).ToArray();
            var image = await Next();
            Check(image.Request.QueryString["url"] == cover, "封面应经本机桥接且只编码一次");
            var icon = Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Assets", "logo-dark.png");
            image.Response.Close(await File.ReadAllBytesAsync(icon), false);
            var bitmaps = await Task.WhenAll(images).WaitAsync(deadline.Token);
            Check(bitmaps.All(b => b is { IsFrozen: true }) && bitmaps[0]!.PixelWidth == 64, "多个尺寸应共享原图并独立解码");
            var duplicate = listener.GetContextAsync();
            await Task.Delay(80);
            Check(!duplicate.IsCompleted, "同一张原图不应重复下载");

            // 验证 NDJSON 流式搜索按到达顺序稳定追加，后到高权重源不重排已渲染槽位。
            var searchVm = new MainViewModel { SuppressSettingsSave = true, BridgeUrl = origin, BridgeOnline = true, SearchPlatformId = "aggregate", SearchKeyword = "王菲" };
            searchVm.PlatformAccounts.Add(new CodaOmni.Windows.Models.PlatformAccountItem { SourceId = "apple", Name = "Apple", Order = 1 });
            searchVm.PlatformAccounts.Add(new CodaOmni.Windows.Models.PlatformAccountItem { SourceId = "netease", Name = "网易云", Order = 10 });
            var firstSearchSeen = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            searchVm.SearchResults.CollectionChanged += (_, _) =>
            {
                if (searchVm.SearchResults.Count == 2) firstSearchSeen.TrySetResult();
            };
            var searchTask = searchVm.SearchAsync();
            var searchReq = await duplicate.WaitAsync(deadline.Token);
            Check(searchReq.Request.Url!.AbsolutePath == "/api/aggregate/search/stream", "搜索应走 NDJSON 流式接口");
            searchReq.Response.ContentType = "application/x-ndjson";
            searchReq.Response.SendChunked = true;
            var neteaseChunk = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new
            {
                sourceId = "netease",
                sourceName = "网易云",
                songs = new[]
                {
                    new { id = "n1", sourceId = "netease", title = "红豆" },
                    new { id = "n2", sourceId = "netease", title = "人间" }
                },
                artists = new[] { new { id = "a1", sourceId = "netease", name = "王菲" } },
                albums = new[] { new { id = "al1", sourceId = "netease", name = "唱游" } }
            }) + "\n");
            await searchReq.Response.OutputStream.WriteAsync(neteaseChunk);
            await searchReq.Response.OutputStream.FlushAsync();
            await firstSearchSeen.Task.WaitAsync(deadline.Token);
            var lockedSong0 = searchVm.SearchResults[0];
            var lockedSong1 = searchVm.SearchResults[1];
            var lockedArtist0 = searchVm.SearchArtists[0];
            var lockedAlbum0 = searchVm.SearchAlbums[0];
            Check(searchVm.SearchStreamingBannerVisibility == System.Windows.Visibility.Visible, "流式搜索进行中应显示补全提示");
            var appleChunk = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(new
            {
                sourceId = "apple",
                sourceName = "Apple",
                songs = new[] { new { id = "ap1", sourceId = "apple", title = "季候风" } },
                artists = new[] { new { id = "apa1", sourceId = "apple", name = "王菲" } },
                albums = new[] { new { id = "apal1", sourceId = "apple", name = "精选" } }
            }) + "\n");
            await searchReq.Response.OutputStream.WriteAsync(appleChunk);
            searchReq.Response.Close();
            await searchTask.WaitAsync(deadline.Token);
            Check(searchVm.SearchResults.Count == 3
                && ReferenceEquals(searchVm.SearchResults[0], lockedSong0)
                && ReferenceEquals(searchVm.SearchResults[1], lockedSong1)
                && searchVm.SearchResults[2].SourceId == "apple"
                && ReferenceEquals(searchVm.SearchArtists[0], lockedArtist0)
                && searchVm.SearchArtists[1].SourceId == "apple"
                && ReferenceEquals(searchVm.SearchAlbums[0], lockedAlbum0)
                && searchVm.SearchAlbums[1].SourceId == "apple",
                "慢源到达后必须锁死先到槽位并仅在尾部追加");
            Check(searchVm.SearchStreamingBannerVisibility == System.Windows.Visibility.Collapsed, "流式搜索结束后应隐藏补全提示");

            // 验证含空 APP1 Exif\0\0 存根的合法 JPEG 在 Windows WIC 剥离重试后可正常解码。
            var jpegEncoder = new System.Windows.Media.Imaging.JpegBitmapEncoder();
            jpegEncoder.Frames.Add(System.Windows.Media.Imaging.BitmapFrame.Create(
                System.Windows.Media.Imaging.BitmapSource.Create(8, 8, 96, 96,
                    System.Windows.Media.PixelFormats.Bgr32, null, new byte[8 * 8 * 4], 8 * 4)));
            using var jpegMs = new MemoryStream();
            jpegEncoder.Save(jpegMs);
            var cleanJpeg = jpegMs.ToArray();
            byte[] badApp1 = [0xFF, 0xE1, 0x00, 0x08, (byte)'E', (byte)'x', (byte)'i', (byte)'f', 0x00, 0x00];
            var badJpeg = new byte[cleanJpeg.Length + badApp1.Length];
            Buffer.BlockCopy(cleanJpeg, 0, badJpeg, 0, 2);
            Buffer.BlockCopy(badApp1, 0, badJpeg, 2, badApp1.Length);
            Buffer.BlockCopy(cleanJpeg, 2, badJpeg, 2 + badApp1.Length, cleanJpeg.Length - 2);
            var badCoverUrl = $"https://example.invalid/{Guid.NewGuid():N}.jpg";
            var badCoverTask = ArtworkImageHelper.LoadBitmapAsync(badCoverUrl, 64);
            var badCoverReq = await Next();
            badCoverReq.Response.ContentType = "image/jpeg";
            badCoverReq.Response.Close(badJpeg, false);
            var decodedBadJpeg = await badCoverTask.WaitAsync(deadline.Token);
            Check(decodedBadJpeg is { IsFrozen: true, PixelWidth: > 0 }, "含空 APP1 Exif 存根的 JPEG 应自动剥离后成功解码");
            listener.Stop();
        }
        finally
        {
            ArtworkImageHelper.BridgeBaseUrl = previous;
        }
        return count;
    }
}
