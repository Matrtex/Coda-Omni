// 在临时资料库和回环桥接中验证云红心的授权边界、请求竞态与旧版手动恢复。

using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Tests;

internal static class AccountLikesTests
{
    public static async Task<int> RunAsync()
    {
        var directory = Directory.CreateTempSubdirectory("coda-account-likes-");
        try { return await VerifyAsync(directory.FullName); }
        finally { directory.Delete(true); }
    }

    private static async Task<int> VerifyAsync(string root)
    {
        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var url = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
        probe.Stop();
        using var listener = new HttpListener { IgnoreWriteExceptions = true };
        listener.Prefixes.Add(url + "/");
        listener.Start();
        var count = 0;
        var timeout = TimeSpan.FromSeconds(4);
        void Check(bool ok, string label)
        {
            if (!ok) throw new InvalidOperationException($"云收藏测试失败 {label}");
            count++;
        }

        MainViewModel Create() => new(new LocalLibraryService(root), _ => throw new InvalidOperationException("禁止播放"))
        {
            BridgeUrl = url,
            SelectedPlatformId = "mock"
        };
        static SongItem Song(string id, string source = "mock") => new() { SourceId = source, Id = id, Title = id };
        static object Account(int user = 1, int session = 1, bool enabled = true, bool library = true, bool logged = true) =>
            new
            {
                source = new { id = "mock", name = "模拟平台" },
                auth = new
                {
                    loggedIn = logged, enabled, hasLibrary = library, updatedAt = session,
                    profile = new { id = user, nickname = "相同昵称" }
                }
            };
        async Task<HttpListenerContext> Next(string? path = null)
        {
            var ctx = await listener.GetContextAsync().WaitAsync(timeout);
            if (path is not null) Check(ctx.Request.RawUrl == path, $"期望 {path}，实际 {ctx.Request.RawUrl}");
            return ctx;
        }
        static void Reply(HttpListenerContext ctx, object data, int status = 200)
        {
            ctx.Response.StatusCode = status;
            ctx.Response.ContentType = "application/json";
            ctx.Response.Close(JsonSerializer.SerializeToUtf8Bytes(data), false);
        }
        async Task Snapshot(object? account, bool failed = false)
        {
            var requests = new[] { await Next(), await Next() };
            Reply(requests.Single(r => r.Request.RawUrl == "/api/bootstrap"), new { configured = true });
            var auth = requests.Single(r => r.Request.RawUrl == "/api/auth/summary");
            if (failed) Reply(auth, new { error = "暂时失败" }, 503);
            else Reply(auth, new { platforms = account is null ? Array.Empty<object>() : new[] { account } });
        }
        const string path = "/api/sources/mock/library";
        const string likedPath = "/api/sources/mock/liked-songs?offset=0&limit=50";
        const string likedRefreshPath = "/api/sources/mock/liked-songs?offset=0&limit=50&refresh=true";
        async Task Summary()
        {
            Reply(await Next(path + "?summary=true"), new
            {
                playlists = new[] { new { id = "list", name = "云歌单", trackCount = 1 } }
            });
        }
        static object LikesPage(params string[] ids) => new
        {
            items = ids.Select(id => new { id, title = id }),
            total = ids.Length,
            nextOffset = ids.Length,
            hasMore = false
        };

        var legacy = Path.Combine(root, "liked.json");
        var original = JsonSerializer.Serialize(new[] { Song("file", "local"), Song("old"), Song("other", "extra") });
        File.WriteAllText(legacy, original);
        var vm = Create();
        Check(vm.LikedSongs.Single().Id == "file" && vm.CanRestoreLegacyLikes, "未授权前旧版只显示本地收藏");
        Check(vm.RestoreLegacyLikes() == 1 && !vm.CanRestoreLegacyLikes && vm.LikedSongs.Count == 2,
            "仅恢复所选来源，保留其他来源供单独确认");
        await vm.PlaySongsAsync([Song("old")], 0);
        vm.ToggleLikeCurrent();
        vm = Create();
        Check(!vm.CanRestoreLegacyLikes && vm.LikedSongs.Single().Id == "file", "取消后重启不再提示已处理旧收藏");
        vm.SelectedPlatformId = "extra";
        Check(vm.CanRestoreLegacyLikes, "未确认的其他平台仍可单独恢复");
        vm.SelectedPlatformId = "mock";
        await vm.PlaySongsAsync([Song("manual")], 0);
        vm.ToggleLikeCurrent();
        bool OnlyLocal() => vm.LikedSongs.Select(s => s.Id).SequenceEqual(["manual", "file"])
            && vm.LikedCountBadgeText == "2" && vm.IsCurrentSongLiked;

        async Task LoadAccount(object account, params string[] songs)
        {
            var refresh = vm.RefreshPlatformAccountsAsync();
            await Snapshot(account);
            await Summary();
            Reply(await Next(likedPath), LikesPage(songs));
            await refresh.WaitAsync(timeout);
        }
        await LoadAccount(Account(), "cloud", "manual", "cloud");
        Check(vm.LikedSongs.Count == 3 && vm.LikedSongs.First().Id == "cloud" && vm.IsCurrentSongLiked,
            "登录自动拉取，云端同曲与手动喜欢去重");
        Check(Create().LikedSongs.Count == 2, "重启未确认账号前不显示云端喜欢");

        var unchanged = vm.RefreshPlatformAccountsAsync();
        await Snapshot(Account());
        await Summary();
        await unchanged.WaitAsync(timeout);
        Check(vm.LikedSongs.Count == 3, "相同授权重复刷新不重新拉取整份红心");
        var manual = vm.SyncLikedSongsAsync();
        var pending = await Next(likedRefreshPath);
        var shared = vm.SyncPlatformLibraryAsync(vm.PlatformAccounts.Single());
        await Summary();
        Reply(pending, new { items = Array.Empty<object>(), total = 0, nextOffset = 0, hasMore = false });
        await Task.WhenAll(manual, shared).WaitAsync(timeout);
        Check(vm.LikedSongs.Count == 2 && vm.CanSyncLiked, "合并并行同步，合法空页清理旧云红心并保留本地红心");
        var update = vm.SyncLikedSongsAsync();
        Reply(await Next(likedRefreshPath), LikesPage("changed"));
        await update.WaitAsync(timeout);
        Check(vm.LikedSongs.First().Id == "changed" && vm.LikedSongs.All(s => s.Id != "cloud"),
            "同步按云端最新快照移除已取消的喜欢");
        var open = vm.OpenPlaylistAsync(vm.UserPlaylists.Single());
        Reply(await Next("/api/detail/page"), new
        {
            sourceId = "mock",
            items = new[] { new { id = "detail", title = "旧歌单" } },
            total = 1,
            nextOffset = 1,
            hasMore = false
        });
        await open.WaitAsync(timeout);
        Check(vm.ActivePlaylistTracks.Count == 1, "打开原账号歌单");
        var stale = vm.SyncLikedSongsAsync();
        var staleRequest = await Next(likedRefreshPath);
        var switching = vm.RefreshPlatformAccountsAsync();
        await Snapshot(Account(user: 2));
        await Summary();
        Check(OnlyLocal() && vm.ActivePlaylist is null && vm.ActivePlaylistTracks.Count == 0,
            "同名账号切换后立即清空旧云端喜欢、计数与歌单详情");
        Reply(await Next(likedPath), new { error = "失败" }, 502);
        await Task.WhenAll(stale, switching).WaitAsync(timeout);
        staleRequest.Response.Abort();
        Check(OnlyLocal(), "较早请求取消且新账号读取失败时不回填旧账号");

        await LoadAccount(Account(user: 2), "new");
        await LoadAccount(Account(user: 2, session: 2), "renewed");
        Check(vm.LikedSongs.First().Id == "renewed" && vm.LikedSongs.Count == 3, "同一用户重新授权刷新红心");
        var signedIn = vm.RefreshPlatformAccountsAsync("mock");
        Check(OnlyLocal(), "登录成功后不等待账号摘要即可清除旧资料");
        await Snapshot(Account(user: 2, session: 2));
        await Summary();
        Reply(await Next(likedPath), LikesPage("signed-in"));
        await signedIn.WaitAsync(timeout);
        var logout = vm.LogoutPlatformAsync(vm.PlatformAccounts.Single());
        Reply(await Next("/api/sources/mock/auth/logout"), new { ok = true, loggedIn = false });
        await Snapshot(null, failed: true);
        await logout.WaitAsync(timeout);
        Check(OnlyLocal() && vm.HasCloudLibraryLoginVisibility == Visibility.Collapsed,
            "已确认退出时账号刷新失败也不可保留旧云端数据");

        foreach (var unavailable in new object?[]
        {
            Account(enabled: false), Account(library: false), Account(logged: false), null
        })
        {
            await LoadAccount(Account(), "active");
            var revoke = vm.RefreshPlatformAccountsAsync();
            await Snapshot(unavailable);
            await revoke.WaitAsync(timeout);
            Check(OnlyLocal() && vm.UserPlaylists.Count == 0 && vm.HasCloudLibraryLoginVisibility == Visibility.Collapsed,
                "停用、撤销资料库权限、退出或卸载均收回云收藏");
        }
        await LoadAccount(Account(), "before");
        var empty = vm.SyncLikedSongsAsync();
        Reply(await Next(likedRefreshPath), LikesPage());
        await empty.WaitAsync(timeout);
        Check(OnlyLocal(), "合法空列表清除云喜欢且保留真实本地红心");
        // 验证旧版 Bridge 404 时回退完整 /library 接口。
        var legacyFallback = vm.SyncLikedSongsAsync();
        Reply(await Next(likedRefreshPath), new { error = "not found" }, 404);
        Reply(await Next(path), new { likedSongs = new[] { new { id = "legacy-fb", title = "回退曲目" } } });
        await legacyFallback.WaitAsync(timeout);
        Check(vm.LikedSongs.Any(s => s.Id == "legacy-fb"), "旧版 Bridge 404 回退至 /library");
        Check(File.ReadAllText(legacy) == original, "旧版混合文件原样保留");

        using var parsedDoc = JsonDocument.Parse("{\"id\":\"h1\",\"title\":\"曲目\",\"albumId\":80801225,\"data\":{\"albumAudioId\":\"574622983\"}}");
        var parsedSong = BridgeHttpTransport.ParseSongElement(parsedDoc.RootElement, "mock");
        Check(parsedSong.AlbumId == "80801225" && parsedSong.ExtraData is { ValueKind: JsonValueKind.Object }, "解析数字专辑标识与扩展数据");
        var store = new LocalLibraryService(root);
        store.SaveLikedSongs([parsedSong]);
        var reloaded = store.LoadLikedSongs().Single();
        Check(reloaded.AlbumId == "80801225" && reloaded.ExtraData is { } extra
            && extra.GetProperty("albumAudioId").GetString() == "574622983", "重启持久化保留专辑标识与扩展播放数据");
        return count;
    }
}
