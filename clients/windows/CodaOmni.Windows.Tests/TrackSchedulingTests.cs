// 使用回环模拟桥接和播放回调验证切歌调度，不打开任何音频流。

using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Tests;

internal static class TrackSchedulingTests
{
    private const string Resolve = "/api/playback/resolve";
    private const string Lyrics = "/api/lyrics/resolve";
    private const string Qualities = "/api/playback/qualities";
    private static readonly TimeSpan Timeout = TimeSpan.FromSeconds(4);

    public static async Task<int> RunAsync()
    {
        using var probe = new TcpListener(IPAddress.Loopback, 0);
        probe.Start();
        var origin = $"http://127.0.0.1:{((IPEndPoint)probe.LocalEndpoint).Port}";
        probe.Stop();
        using var listener = new HttpListener { IgnoreWriteExceptions = true };
        listener.Prefixes.Add(origin + "/");
        listener.Start();
        var directory = Directory.CreateTempSubdirectory("coda-scheduler-");
        var handedOff = new List<string>();
        var vm = new MainViewModel(new LocalLibraryService(directory.FullName), uri => handedOff.Add(uri.AbsolutePath))
        {
            SuppressSettingsSave = true,
            BridgeUrl = origin,
            BridgeOnline = true,
            PreferredQuality = "Studio"
        };
        var count = 0;
        void Check(bool passed, string message)
        {
            if (!passed) throw new InvalidOperationException(message);
            count++;
        }

        async Task<HttpListenerContext> Next(string? path = null, string? id = null)
        {
            var ctx = await listener.GetContextAsync().WaitAsync(Timeout);
            var actual = ctx.Request.Url!.AbsolutePath;
            if (path is not null) Check(actual == path, $"期望请求 {path}，收到 {actual}");
            if (id is not null)
            {
                using var doc = await JsonDocument.ParseAsync(ctx.Request.InputStream);
                var songId = doc.RootElement.GetProperty("song").GetProperty("id").GetString();
                Check(songId == id, $"期望歌曲 {id}，收到 {songId}");
            }
            return ctx;
        }

        static void Reply(HttpListenerContext ctx, object body, int status = 200)
        {
            ctx.Response.StatusCode = status;
            ctx.Response.ContentType = "application/json";
            ctx.Response.Close(JsonSerializer.SerializeToUtf8Bytes(body), false);
        }

        var tracks = Enumerable.Range(0, 5000).Select(i => new SongItem
        {
            Id = i.ToString(), SourceId = "mock", Title = $"测试 {i}"
        }).ToList();
        var dynamicOptions = new
        {
            supportsQualitySwitch = true,
            qualities = new[] { new { id = "Studio", label = "原声" }, new { id = "Mix-X", label = "录音室" } }
        };
        var initialOptions = new[] { new { id = "Static", label = "静态" } };
        var queueChanges = 0;
        var lyricReady = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var menuReady = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        vm.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(vm.PlayQueue)) queueChanges++;
            if (vm.CurrentSong?.Id != "3") return;
            if (vm.CurrentLyricLine == "当前行") lyricReady.TrySetResult();
            if (vm.CurrentTrackQualities.Count == 2) menuReady.TrySetResult();
        };
        try
        {
            // 保持首个解析请求未完成，模拟用户连续点两次下一首。
            var first = vm.PlaySongsAsync(tracks, 0);
            var old = await Next(Resolve, "0");
            var earlyMenu = vm.RefreshTrackQualitiesAsync();
            var earlyComments = vm.LoadCommentsForCurrentSongAsync();
            var middle = vm.PlayNextAsync();
            var latest = vm.PlayNextAsync();
            Reply(await Next(Resolve, "2"), new
            {
                audio = new { proxiedUrl = "/stub/2", quality = "Studio" },
                availableQualities = initialOptions
            });
            await Task.WhenAll(first, middle, latest, earlyMenu, earlyComments).WaitAsync(Timeout);
            old.Response.Abort();
            Check(vm.PlatformAccounts.Count == 0 && handedOff.SequenceEqual(["/stub/2"]), "未登录时连点只应交付最后一首");
            Check(vm.PlayQueue.Count == tracks.Count && queueChanges == 1, "切换队列索引时不应重建大队列");
            Check(!vm.IsLoadingComments && vm.CurrentAudioQualityId == "Studio", "旧评论已取消，保留实际音质");

            // 歌词保持挂起，播放和音质菜单仍应独立完成。
            var oldLyrics = await Next(Lyrics, "2");
            var menu = vm.RefreshTrackQualitiesAsync();
            var duplicate = vm.RefreshTrackQualitiesAsync();
            Check(!duplicate.IsCompleted, "相同请求的调用方应等待同一份音质结果");
            Reply(await Next(Qualities, "2"), dynamicOptions);
            await Task.WhenAll(menu, duplicate).WaitAsync(Timeout);
            await vm.RefreshTrackQualitiesAsync().WaitAsync(Timeout);
            Check(vm.CurrentTrackQualities.Select(q => q.Id).SequenceEqual(["Studio", "Mix-X"]), "保留动态档位及大小写");

            var manual = vm.SwitchPlaybackQualityAsync("Mix-X");
            Reply(await Next(Resolve, "2"), new { audio = new { proxiedUrl = "/stub/lower", quality = "Studio" } });
            await manual.WaitAsync(Timeout);
            Check(handedOff.Count == 1 && vm.CurrentAudioQualityId == "Studio" && vm.PreferredQuality == "Studio",
                "手动选档不应接受自动降档或覆盖原流");

            var pluginRefresh = vm.RefreshPluginsAsync();
            Reply(await Next("/api/plugins"), new { plugins = Array.Empty<object>() });
            await pluginRefresh.WaitAsync(Timeout);
            var afterPlugin = vm.RefreshTrackQualitiesAsync();
            Reply(await Next(Qualities, "2"), new { qualities = Array.Empty<object>() });
            await afterPlugin.WaitAsync(Timeout);
            Check(!vm.HasQualityMenu, "更新后插件撤回档位时应只读");

            var accountRefresh = vm.RefreshPlatformAccountsAsync();
            for (var i = 0; i < 2; i++)
            {
                var ctx = await Next();
                Check(ctx.Request.Url!.AbsolutePath is "/api/auth/summary" or "/api/bootstrap", "只应请求账号与目录");
                Reply(ctx, new { platforms = Array.Empty<object>(), availablePlatforms = Array.Empty<object>() });
            }
            await accountRefresh.WaitAsync(Timeout);
            var afterAccount = vm.RefreshTrackQualitiesAsync();
            Reply(await Next(Qualities, "2"), dynamicOptions);
            await afterAccount.WaitAsync(Timeout);
            Check(vm.HasQualityMenu, "刷新账号后应重新查询音质");

            vm.ActivePage = "lyrics";
            var automatic = vm.PlayNextAsync(manual: false);
            Reply(await Next(Resolve, "3"), new
            {
                status = "trial_only", message = "仅试听",
                audio = new { proxiedUrl = "/stub/3", quality = "Studio" }
            });
            await automatic.WaitAsync(Timeout);
            oldLyrics.Response.Abort();
            Check(vm.StatusMessage == "仅试听" && handedOff.Count == 2, "自动切歌应保留试听提示");
            for (var i = 0; i < 2; i++)
            {
                var ctx = await Next(id: "3");
                if (ctx.Request.Url!.AbsolutePath == Lyrics) Reply(ctx, new { lyrics = new { lrc = "[00:00.00]当前行" } });
                else
                {
                    Check(ctx.Request.Url.AbsolutePath == Qualities, "播放页应自动查询当前歌曲音质");
                    Reply(ctx, dynamicOptions);
                }
            }
            await Task.WhenAll(lyricReady.Task, menuReady.Task).WaitAsync(Timeout);
            Check(vm.CurrentLyricLine == "当前行" && vm.HasQualityMenu, "自动切换后仅展示当前曲目信息");

            var jumping = vm.JumpToQueueSongAsync(tracks[4998]);
            var removed = await Next(Resolve, "4998");
            Check(queueChanges == 1 && vm.CurrentSong == tracks[4998], "跳转大队列末尾时只更新索引");
            var replacing = vm.RemoveFromPlayQueueAsync(tracks[4998]);
            Reply(await Next(Resolve, "4999"), new { audio = new { proxiedUrl = "/stub/4999", quality = "Studio" } });
            await Task.WhenAll(jumping, replacing).WaitAsync(Timeout);
            removed.Response.Abort();
            Check(handedOff.Last() == "/stub/4999" && vm.CurrentSong == tracks[4999], "删除解析中的歌曲后应自动交付下一首");
            var waiting = vm.LoadCommentsForCurrentSongAsync();
            var opening = vm.RefreshTrackQualitiesAsync();
            vm.ClearPlayQueue();
            await Task.WhenAll(waiting, opening).WaitAsync(Timeout);
            Check(vm.CurrentSong is null && !vm.HasQualityMenu && !vm.IsLoadingComments, "清空队列应取消所有待发请求");

            vm.ActivePage = "home";
            var unavailable = vm.PlaySongsAsync([tracks[0]], 0);
            Reply(await Next(Resolve, "0"), new
            {
                status = "unavailable", message = "测试不可播", availableQualities = initialOptions
            });
            await unavailable.WaitAsync(Timeout);
            var fallback = vm.RefreshTrackQualitiesAsync();
            Reply(await Next(Qualities, "0"), new { }, 503);
            await fallback.WaitAsync(Timeout);
            Check(vm.CurrentTrackQualities.Single().Id == "Static", "查询失败时使用解析返回的目录");
            Check(vm.StatusMessage == "测试不可播" && vm.CurrentLyricLine == vm.StatusMessage && handedOff.Count == 3,
                "不可播原因不应被歌词覆盖");

            var retry = vm.PlaySongsAsync([tracks[0]], 0);
            var resolving = await Next(Resolve, "0");
            var comments = vm.LoadCommentsForCurrentSongAsync();
            vm.ClearPlayQueue();
            await Task.WhenAll(retry, comments).WaitAsync(Timeout);
            resolving.Response.Abort();
            Check(vm.CurrentSong is null && handedOff.Count == 3 && !vm.IsLoadingComments,
                "再次解析同一首时清空队列应终止解析并释放评论等待");
            return count;
        }
        finally
        {
            vm.ClearPlayQueue();
            directory.Delete(true);
        }
    }
}
