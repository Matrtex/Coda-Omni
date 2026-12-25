// 使用本机模拟桥接验证歌单摘要、分平台渐进刷新、错误保留与旧引擎兼容。

using System.Collections.Specialized;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Tests;

public static class LibrarySummaryTests
{
    public static Task<int> RunAsync()
    {
        var completion = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        var thread = new Thread(() =>
        {
            var dispatcher = Dispatcher.CurrentDispatcher;
            dispatcher.InvokeAsync(async () =>
            {
                var directory = Directory.CreateTempSubdirectory("coda-library-summary-");
                try
                {
                    var count = await VerifyAsync(new LocalLibraryService(directory.FullName));
                    count += await AccountLikesTests.RunAsync();
                    completion.TrySetResult(count + await PaginationAndLoadingTests.RunAsync());
                }
                catch (Exception ex) { completion.TrySetException(ex); }
                finally
                {
                    directory.Delete(true);
                    dispatcher.InvokeShutdown();
                }
            });
            Dispatcher.Run();
        }) { IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return completion.Task.WaitAsync(TimeSpan.FromSeconds(25));
    }

    private static async Task<int> VerifyAsync(LocalLibraryService library)
    {
        var count = 0;
        void Check(bool success, string label)
        {
            if (!success) throw new Exception("歌单摘要测试失败 " + label);
            count++;
        }

        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var url = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
        probe.Stop();
        using var listener = new HttpListener();
        listener.Prefixes.Add(url + "/");
        listener.Start();
        library.SaveLikedSongs(new[] { "src1", "src2" }.SelectMany(source =>
            Enumerable.Range(1, 100).Select(i => new SongItem
            {
                SourceId = source, Id = i.ToString(), Title = $"手动收藏{i}"
            })).Append(new SongItem { SourceId = "local", Id = "7", Title = "本地喜欢" }));
        var vm = new MainViewModel(library) { SuppressSettingsSave = true, SelectedPlatformId = "aggregate", BridgeUrl = url };
        vm.LocalTracks.Add(new SongItem { Id = "local-demo", Title = "本地测试" });
        var reset = false;
        vm.UserPlaylists.CollectionChanged += (_, e) => reset |= e.Action == NotifyCollectionChangedAction.Reset;
        vm.PlatformAccounts.CollectionChanged += (_, e) => reset |= e.Action == NotifyCollectionChangedAction.Reset;

        async Task<HttpListenerContext> NextAsync() =>
            await listener.GetContextAsync().WaitAsync(TimeSpan.FromSeconds(4));

        static void Reply(HttpListenerContext ctx, object data, int status = 200)
        {
            ctx.Response.StatusCode = status;
            ctx.Response.ContentType = "application/json";
            ctx.Response.Close(Encoding.UTF8.GetBytes(JsonSerializer.Serialize(data)), false);
        }

        static string Source(HttpListenerContext ctx) => ctx.Request.Url!.Segments[3].TrimEnd('/');
        static void SendPlaylist(HttpListenerContext ctx) => Reply(ctx, new
        {
            playlists = new[] { new { id = "one", name = Source(ctx), groupId = Source(ctx), groupOrder = 10 } },
            likedSongs = new[] { new { id = "liked", title = "喜爱歌曲" } },
        });

        var first = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        vm.UserPlaylists.CollectionChanged += (_, _) =>
        {
            if (vm.UserPlaylists.Any(row => row.IsCloud)) first.TrySetResult();
        };
        var refresh = vm.RefreshPlatformAccountsAsync();
        Check(vm.FeaturedTracks.Any(row => row.Id == "local-demo"), "网络请求未完成时显示本地曲目");
        var requests = new[] { await NextAsync(), await NextAsync() };
        var auth = requests.Single(ctx => ctx.Request.Url!.AbsolutePath == "/api/auth/summary");
        var directory = requests.Single(ctx => ctx.Request.Url!.AbsolutePath == "/api/bootstrap");
        Reply(auth, new
        {
            platforms = Enumerable.Range(1, 4).Select(i => new
            {
                source = new { id = $"src{i}", name = $"测试源{i}", order = i },
                auth = new { loggedIn = true, enabled = true, hasLibrary = true, profile = new { id = i, nickname = "听友" } },
            }),
        });
        var pending = new[] { await NextAsync(), await NextAsync(), await NextAsync() };
        Check(vm.PlatformAccounts.Count == 4, "账号回显不等待目录");
        Check(pending.All(ctx => ctx.Request.Url!.Query == "?summary=true"), "优先获取歌单摘要");
        var fourth = NextAsync();
        await Task.Delay(80);
        Check(!fourth.IsCompleted, "最多三个并发歌单请求");
        SendPlaylist(pending[1]);
        await first.Task.WaitAsync(TimeSpan.FromSeconds(4));
        Check(!refresh.IsCompleted && vm.UserPlaylists.Count(p => p.IsCloud) == 1, "首个歌单不等待慢平台");
        SendPlaylist(await fourth);
        SendPlaylist(pending[0]);
        SendPlaylist(pending[2]);
        Reply(directory, new { configured = true, availablePlatforms = Array.Empty<object>() });
        var likedSources = new HashSet<string>();
        for (var i = 0; i < 4; i++)
        {
            var ctx = await NextAsync();
            Check(ctx.Request.Url!.AbsolutePath.EndsWith("/liked-songs", StringComparison.Ordinal)
                && ctx.Request.Url!.Query == "?offset=0&limit=50"
                && likedSources.Add(Source(ctx)), "启动时每个平台自动分页读取首屏喜欢");
            Reply(ctx, new { items = Array.Empty<object>(), total = 0, nextOffset = 0, hasMore = false });
        }
        await refresh;
        var rows = vm.UserPlaylists.Where(row => row.IsCloud).ToArray();
        Check(rows.Select(p => p.SourceId).SequenceEqual(["src1", "src2", "src3", "src4"]), "顺序独立于返回时间");
        var retry = vm.RefreshCloudPlaylistsAsync();
        for (var i = 0; i < 8; i++)
        {
            var ctx = await NextAsync();
            if (ctx.Request.Url!.AbsolutePath.EndsWith("/liked-songs", StringComparison.Ordinal))
                Reply(ctx, new { items = Array.Empty<object>(), total = 0, nextOffset = 0, hasMore = false });
            else if (Source(ctx) == "src1") Reply(ctx, new { error = "模拟失败" }, 502);
            else if (Source(ctx) == "src2") Reply(ctx, new { });
            else SendPlaylist(ctx);
        }
        await retry;
        Check(rows.SequenceEqual(vm.UserPlaylists.Where(row => row.IsCloud)), "失败或无变化时保留旧记录");
        Check(!reset, "刷新不清空视图");
        var summary = vm.AuthClient.FetchLibraryAsync("src1", summary: true);
        SendPlaylist(await NextAsync());
        Check((await summary).LikedSongs.Count == 0, "旧引擎返回完整资料库时忽略喜爱歌曲");
        var full = vm.AuthClient.FetchLibraryAsync("src1");
        var fullRequest = await NextAsync();
        Check(fullRequest.Request.Url!.Query == "", "旧接口调用仍保持完整资料库路径");
        SendPlaylist(fullRequest);
        Check((await full).LikedSongs.Single().Id == "liked", "完整同步仍有喜爱歌曲");

        vm.SelectedPlatformId = "src1";
        vm.OpenLikedView();
        var songs = Enumerable.Range(1, 506).Select(i => new { id = i.ToString(), title = $"曲目{i}" }).ToArray();
        var sync = vm.SyncLikedSongsAsync();
        Check(!vm.CanSyncLiked, "同步中不重复发起请求");
        await vm.SyncLikedSongsAsync();
        var request = await NextAsync();
        Check(Source(request) == "src1" && request.Request.Url!.AbsolutePath.EndsWith("/liked-songs", StringComparison.Ordinal)
            && request.Request.Url!.Query == "?offset=0&limit=50&refresh=true", "按选择的平台分页刷新首屏红心");
        Reply(request, new { items = songs.Take(50), total = 506, nextOffset = 50, hasMore = true });
        await sync;
        Check(vm.CanSyncLiked && vm.DisplayedLibraryTracks.Count == 50 && vm.TotalLikedCount >= 506,
            "首屏仅挂载 50 首并立即显示真实总数");
        Check(vm.HasMoreLibraryTracks && vm.LibraryHeaderSubtitle.Contains("已展示 50 首"),
            "标题准确展示总数与当前已展示数量");
        var failedSync = vm.SyncLikedSongsAsync();
        Reply(await NextAsync(), new { error = "模拟失败" }, 502);
        await failedSync;
        Check(vm.CanSyncLiked && vm.DisplayedLibraryTracks.Count == 50 && vm.StatusMessage.Contains("失败"),
            "网络失败可重试，保留已加载收藏");

        var playlist = new UserPlaylistItem { SourceId = "src1", Id = "long", TrackCount = 506, IsCloud = true };
        var open = vm.OpenPlaylistAsync(playlist);
        var plReq1 = await NextAsync();
        Check(plReq1.Request.Url!.AbsolutePath == "/api/detail/page", "打开长歌单走分页接口");
        Reply(plReq1, new { sourceId = "src1", items = songs.Take(50), total = 506, nextOffset = 50, hasMore = true });
        await open;
        Check(!playlist.HasCompleteTracks && vm.DisplayedLibraryTracks.Count == 50
            && vm.LibraryHeaderSubtitle.Contains("已加载 50 首"), "长歌单首屏仅加载 50 首并标记待续拉");
        var more = vm.LoadMoreLibraryTracksAsync();
        var plReq2 = await NextAsync();
        Check(plReq2.Request.Url!.AbsolutePath == "/api/detail/page", "滚动触发长歌单下一页分页");
        Reply(plReq2, new { sourceId = "src1", items = songs.Skip(50).Take(456), total = 506, nextOffset = 506, hasMore = false });
        await more;
        Check(playlist.HasCompleteTracks && vm.ActivePlaylistTracks.Count == 506
            && vm.ActivePlaylistTracks.Last().Id == "506", "增量加载补齐至完整 506 首");
        await vm.OpenPlaylistAsync(playlist).WaitAsync(TimeSpan.FromSeconds(1));
        Check(!vm.IsLoadingPlaylist && vm.ActivePlaylistTracks.Count == 506 && vm.DisplayedLibraryTracks.Count == 50,
            "完整缓存可直接复用且重新打开首屏仍只渲染 50 条");
        vm.OpenLikedView();
        vm.SelectedPlatformId = "aggregate";

        var switched = vm.RefreshPlatformAccountsAsync();
        foreach (var ctx in new[] { await NextAsync(), await NextAsync() })
        {
            if (ctx.Request.Url!.AbsolutePath == "/api/bootstrap") Reply(ctx, new { configured = true });
            else Reply(ctx, new
            {
                platforms = new[] { new
                {
                    source = new { id = "src1", name = "测试源1" },
                    auth = new { loggedIn = true, enabled = true, hasLibrary = true, profile = new { id = 9, nickname = "听友" } },
                } },
            });
        }
        var replacement = await NextAsync();
        Check(!vm.UserPlaylists.Any(row => row.IsCloud), "切换同名账号后立即移除原账号缓存");
        Reply(replacement, new { error = "模拟失败" }, 502);
        Reply(await NextAsync(), new { error = "模拟失败" }, 502);
        await switched;
        Check(!vm.UserPlaylists.Any(row => row.IsCloud), "新账号请求失败也不会恢复旧歌单");
        return count;
    }
}
