// 验证千首喜欢列表增量窗口加载、歌手无截断详情与分页子页、全页面加载态不闪空以及主题波纹期间专辑墙冻结。

using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;
using CodaOmni.Windows.Views.Shell;

namespace CodaOmni.Windows.Tests;

internal static class PaginationAndLoadingTests
{
    public static async Task<int> RunAsync()
    {
        var count = 0;
        void Check(bool ok, string label)
        {
            if (!ok) throw new InvalidOperationException($"分页与加载测试失败：{label}");
            count++;
        }

        // 1. 验证 ThemeWaveOverlay.StopWave(notifyStopped: false) 不误触发解冻通知。
        var stoppedCount = 0;
        var wave = new ThemeWaveOverlay();
        wave.WaveStopped += () => stoppedCount++;
        var bmp = CoverFlowTextureBuilder.BuildFallbackCoverBrush(0, isLight: false);
        Check(bmp is not null, "深色中性占位材质可用");
        var lightBrush = CoverFlowTextureBuilder.BuildFallbackCoverBrush(0, isLight: true);
        Check(lightBrush is not null, "浅色中性占位材质可用");
        var rt = new System.Windows.Media.Imaging.RenderTargetBitmap(4, 4, 96, 96, System.Windows.Media.PixelFormats.Pbgra32);
        rt.Freeze();
        wave.FreezeOldFrame(rt, 100, 100, 12);
        Check(wave.IsActive, "锁帧后波纹标记为活跃");
        wave.StopWave(notifyStopped: false);
        Check(stoppedCount == 0 && !wave.IsActive, "静默停止波纹不提前触发 WaveStopped");
        wave.FreezeOldFrame(rt, 100, 100, 12);
        wave.StopWave(notifyStopped: true);
        Check(stoppedCount == 1, "正式结束波纹触发一次 WaveStopped 恢复专辑墙");

        // 2. 验证 1284 首本地喜欢的音乐打开时仅挂载首屏 50 条，并随增量滚动扩容。
        var tempDir = Directory.CreateTempSubdirectory("coda-pagination-");
        try
        {
            var store = new LocalLibraryService(tempDir.FullName);
            var many = Enumerable.Range(0, 1284)
                .Select(i => new SongItem { SourceId = "local", Id = $"t-{i}", Title = $"曲目 {i}" })
                .ToList();
            store.SaveLikedSongs(many);
            var vm = new MainViewModel(store, _ => { });
            Check(vm.IsLoadingCatalog && vm.CatalogLoadingVisibility == Visibility.Visible && vm.NoRepoFeedVisibility == Visibility.Collapsed,
                "冷启动插件目录不闪现无目录空态");
            Check(vm.SearchBrowseLoadingVisibility == Visibility.Visible && vm.SearchBrowseEmptyVisibility == Visibility.Collapsed,
                "冷启动搜索专辑墙不闪现空态");
            Check(vm.PlaylistEmptyVisibility == Visibility.Collapsed, "冷启动喜欢页不闪现空态");

            vm.OpenLikedView();
            Check(vm.LikedSongs.Count == 1284 && vm.DisplayedLibraryTracks.Count == 50,
                "打开 1284 首喜欢列表时首屏仅挂载 50 条");
            Check(vm.HasMoreLibraryTracks && vm.LikedCountBadgeText == "1284", "徽标显示真实总数且仍有更多待展示");
            await vm.LoadMoreLibraryTracksAsync();
            Check(vm.DisplayedLibraryTracks.Count == 100, "首次滚动触发增量追加至 100 条");

            // 3. 验证歌手详情不截断且子页按对应来源平台增量分页。
            using var probe = new TcpListener(IPAddress.Loopback, 0);
            probe.Start();
            var url = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
            probe.Stop();
            using var listener = new HttpListener { IgnoreWriteExceptions = true };
            listener.Prefixes.Add(url + "/");
            listener.Start();
            vm.BridgeUrl = url;

            async Task Respond(Func<string, string, object> handler)
            {
                var ctx = await listener.GetContextAsync().WaitAsync(TimeSpan.FromSeconds(4));
                using var reader = new StreamReader(ctx.Request.InputStream);
                var body = await reader.ReadToEndAsync();
                var payload = handler(ctx.Request.RawUrl ?? "", body);
                ctx.Response.StatusCode = 200;
                ctx.Response.ContentType = "application/json";
                ctx.Response.Close(JsonSerializer.SerializeToUtf8Bytes(payload), false);
            }

            var artistTask = vm.OpenArtistDetailAsync("kugou", "123", "周笔畅");
            await Respond((path, _) =>
            {
                Check(path == "/api/detail", "歌手详情请求 /api/detail");
                return new
                {
                    detail = new
                    {
                        id = "123",
                        sourceId = "kugou",
                        sourceName = "酷狗音乐",
                        name = "周笔畅",
                        musicSize = 120,
                        albumSize = 60,
                        hotSongs = Enumerable.Range(0, 36).Select(i => new { id = $"s-{i}", title = $"热歌 {i}" }),
                        albums = Enumerable.Range(0, 28).Select(i => new { id = $"a-{i}", name = $"专辑 {i}" }),
                    }
                };
            });
            await artistTask;
            Check(vm.ArtistHotSongs.Count == 36 && vm.ArtistAlbums.Count == 28,
                "歌手详情不再被硬截断到 24 条");
            Check(vm.ArtistSongsMoreLabel == "全部 120 首" && vm.ArtistAlbumsMoreLabel == "全部 60 张专辑",
                "歌手页显示完整曲目与专辑总数提示");
            Check(vm.ArtistAlbumsPreview.Count() <= 16, "歌手首屏专辑仅展示预览行");

            vm.OpenHomeCollection("artist-songs");
            Check(vm.CollectionTracks.Count == 36 && vm.DisplayedCollectionTracks.Count == 36 && vm.HasMoreCollectionItems,
                "歌手全部歌曲子页承接首批数据并保留远端分页");
            var moreSongsTask = vm.LoadMoreCollectionItemsAsync();
            await Respond((path, body) =>
            {
                Check(path == "/api/detail/page" && body.Contains("\"sourceId\":\"kugou\"") && body.Contains("\"offset\":36"),
                    "歌手歌曲增量加载严格路由至酷狗与正确偏移");
                return new
                {
                    sourceId = "kugou",
                    items = Enumerable.Range(36, 50).Select(i => new { id = $"s-{i}", title = $"热歌 {i}" }),
                    total = 120,
                    nextOffset = 86,
                    hasMore = true,
                };
            });
            await moreSongsTask;
            Check(vm.CollectionTracks.Count == 86 && vm.DisplayedCollectionTracks.Count == 86,
                "歌手全部歌曲滚动追加至 86 首");

            vm.OpenHomeCollection("artist-albums");
            Check(vm.CollectionAlbums.Count == 28 && vm.HasMoreCollectionItems, "歌手全部专辑子页承接首批专辑并保留分页");
            var moreAlbumsTask = vm.LoadMoreCollectionItemsAsync();
            await Respond((path, body) =>
            {
                Check(path == "/api/detail/page" && body.Contains("\"kind\":\"artist_albums\"") && body.Contains("\"offset\":28"),
                    "歌手专辑增量加载严格路由至 artist_albums 与正确偏移");
                return new
                {
                    sourceId = "kugou",
                    items = Enumerable.Range(28, 30).Select(i => new { id = $"a-{i}", name = $"专辑 {i}" }),
                    total = 60,
                    nextOffset = 58,
                    hasMore = true,
                };
            });
            await moreAlbumsTask;
            Check(vm.CollectionAlbums.Count == 58 && vm.DisplayedCollectionAlbums.Count == 58,
                "歌手全部专辑增量追加至 58 张");
        }
        finally
        {
            tempDir.Delete(true);
        }

        return count;
    }
}
