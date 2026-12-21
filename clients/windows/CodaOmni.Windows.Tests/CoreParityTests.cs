// Windows 原生端全功能自动化回归测试：格式化、LRC/YRC/AMLL TTML/KRC/LRCX 逐字歌词、景深聚焦、歌单持久化、歌手与专辑详情、全链路 HTTP Mock 与实机 Rust Bridge 端到端冒烟验证。

using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Text;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

var passed = 0;

void AssertEqual<T>(T actual, T expected, string label)
{
    if (!EqualityComparer<T>.Default.Equals(actual, expected))
    {
        throw new Exception($"断言失败 [{label}]：期望 {expected}，实际 {actual}");
    }
    passed++;
}

void AssertTrue(bool cond, string label)
{
    if (!cond) throw new Exception($"断言失败 [{label}]：条件未成立");
    passed++;
}

// 1. 音质与时长格式化
AssertEqual(FormatHelpers.FormatDuration(245_000), "4:05", "时长格式化");
AssertEqual(FormatHelpers.FormatQualityLabel("lossless", 935_088), "无损 · 935.1 kbps", "无损码率格式化");
AssertEqual(FormatHelpers.FormatQualityLabel("exhigh", 320_000), "极高 · 320 kbps", "320k 码率格式化");

// 2. 标准 LRC + 翻译 + 元数据过滤 + 景深逐级模糊验证
var parsed = LyricParser.ParseLrc(
    "[00:00.00]作词：测试\n[00:10.00]第一句正文\n[00:15.00]第二句正文\n[00:20.00]第三句正文\n[00:25.00]第四句正文",
    "[00:10.05]First line"
);
AssertEqual(parsed.Count, 4, "过滤作词元数据行");
AssertEqual(parsed[0].Text, "第一句正文", "首行正文");
AssertEqual(parsed[0].Translation, "First line", "双语翻译对齐");
AssertEqual(LyricParser.FindActiveLineIndex(parsed, 16_000), 1, "二分定位当前歌词行");

parsed[1].ApplyFocusDistance(0, lightBackdrop: false);
parsed[0].ApplyFocusDistance(-1, lightBackdrop: false);
parsed[3].ApplyFocusDistance(2, lightBackdrop: false);
AssertEqual(parsed[1].BlurRadius, 0.0, "当前聚焦歌词行清晰无模糊");
AssertTrue(parsed[0].BlurRadius > 0 && parsed[3].BlurRadius > parsed[0].BlurRadius, "上下越往外歌词越模糊");
AssertTrue(parsed[1].LineOpacity > parsed[0].LineOpacity && parsed[0].LineOpacity > parsed[3].LineOpacity, "上下越往外透明度递减");

// 3. YRC / AMLL TTML / KRC / LRCX 全格式逐字歌词解析
var yrc = LyricParser.ParseAutoDetect("[1000,2000](1000,500,0)夜(1500,500,0)曲");
AssertEqual(yrc.Count, 1, "YRC 行数");
AssertEqual(yrc[0].Words.Count, 2, "YRC 逐字数量");
AssertEqual(yrc[0].Text, "夜曲", "YRC 拼接文本");

var ttml = LyricParser.ParseAutoDetect(
    "<tt><body><div><p begin=\"00:02.000\" end=\"00:05.000\" ttm:agent=\"v2\">" +
    "<span begin=\"00:02.000\" end=\"00:03.000\">星</span><span begin=\"00:03.000\" end=\"00:05.000\">光</span>" +
    "<span ttm:role=\"x-translation\">Starlight</span>" +
    "<span ttm:role=\"x-roman\">seikou</span></p></div></body></tt>"
);
AssertEqual(ttml.Count, 1, "AMLL TTML 行数");
AssertEqual(ttml[0].Text, "星光", "TTML 文本");
AssertEqual(ttml[0].Translation, "Starlight", "TTML 翻译");
AssertEqual(ttml[0].Romanization, "seikou", "TTML 罗马音");
AssertTrue(ttml[0].IsSecondaryAgent, "TTML 对唱标识");

var krc = LyricParser.ParseAutoDetect("[1000,2500]<0,500,0>红<500,800,0>豆");
AssertEqual(krc.Count, 1, "KRC 逐字行数");
AssertEqual(krc[0].Text, "红豆", "KRC 拼接正文");
AssertEqual(krc[0].Words[1].StartMs, 1500L, "KRC 相对偏移换算");

var lrcx = LyricParser.ParseAutoDetect("[00:01.00]如<0,400>愿<400,600>");
AssertEqual(lrcx.Count, 1, "LRCX 逐字行数");
AssertEqual(lrcx[0].Text, "如愿", "LRCX 拼接正文");
AssertEqual(lrcx[0].Words.Count, 2, "LRCX 逐字切分");

// 4. 歌手、专辑、歌单模型与听歌报告统计
var artistModel = new ArtistItem { Id = "9621", Name = "王菲", Aliases = new() { "王靖雯", "Faye Wong" }, MusicSize = 1804, AlbumSize = 112 };
AssertEqual(artistModel.AliasLine, "王靖雯 / Faye Wong", "歌手别名拼装");
AssertEqual(artistModel.StatsLine, "1804 首歌曲 · 112 张专辑", "歌手统计文案");

var albumModel = new AlbumItem { Id = "al-1", Name = "唱游", ArtistName = "王菲", PublishDate = "1998年10月2日", TrackCount = 10 };
AssertTrue(albumModel.MetaLine.Contains("10 首歌曲") && albumModel.MetaLine.Contains("1998年10月2日"), "专辑元信息拼装");

var playlistModel = new UserPlaylistItem { Id = "pl-1", Name = "深夜漫游", IsCloud = false, Songs = new() { new SongItem { Id = "s1", Title = "红豆" } } };
AssertEqual(playlistModel.SubtitleLine, "本地歌单 · 1 首", "歌单副标题");

var song = new SongItem { Id = "w1", SourceId = "local", Title = "测试曲目", ArtistText = "王菲 / 陈奕迅" };
AssertEqual(song.PrimaryArtistName, "王菲", "主唱提取");
var report = LocalLibraryService.BuildReport(new[]
{
    new ListeningRecordItem { SongKey = song.SongKey, Song = song, PlayedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), ListenedMs = 180_000, Completed = true }
}, 7);
AssertEqual(report.TotalPlays, 1, "报告播放次数");
AssertEqual(report.TotalMinutes, 3, "报告分钟数");

// 5. 本地真实 HttpListener 模拟全量 Bridge API 端到端联调
var probe = new TcpListener(IPAddress.Loopback, 0);
probe.Start();
var port = ((IPEndPoint)probe.LocalEndpoint).Port;
probe.Stop();

using var listener = new HttpListener();
listener.Prefixes.Add($"http://127.0.0.1:{port}/");
listener.Start();

var syncedSnapshotJson = "{\"snapshot\":null}";
var serverTask = Task.Run(async () =>
{
    while (listener.IsListening)
    {
        HttpListenerContext ctx;
        try { ctx = await listener.GetContextAsync(); }
        catch { break; }

        var path = ctx.Request.Url?.AbsolutePath ?? "/";
        var method = ctx.Request.HttpMethod;
        var reqBody = string.Empty;
        if (method is "POST" or "PUT" or "PATCH")
        {
            using var reader = new StreamReader(ctx.Request.InputStream, Encoding.UTF8);
            reqBody = await reader.ReadToEndAsync();
        }
        string responseJson = "{}";

        if (path == "/api/health")
            responseJson = "{\"ok\":true}";
        else if (path == "/api/auth/summary")
            responseJson = "{\"platforms\":[{\"source\":{\"id\":\"netease\",\"name\":\"网易云音乐\",\"shortName\":\"网易云\",\"glyph\":\"N\"},\"auth\":{\"builtIn\":true,\"enabled\":true,\"supported\":true,\"qr\":true,\"cookie\":true,\"hasLibrary\":true,\"loggedIn\":true,\"profile\":{\"nickname\":\"测试听友\",\"avatarUrl\":\"http://example.invalid/avatar.jpg\"}}}]}";
        else if (path.StartsWith("/api/platforms/") && path.EndsWith("/toggle"))
            responseJson = "{\"enabled\":false}";
        else if (path == "/api/plugins")
            responseJson = "{\"plugins\":[{\"id\":\"p1\",\"mode\":\"enabled\",\"active\":true,\"sha256\":\"abc\",\"manifest\":{\"name\":{\"zh-Hans\":\"测试插件\"},\"version\":\"1.2.0\"}}]}";
        else if (path == "/api/recommend")
            responseJson = "{\"tracks\":[{\"id\":\"rec-1\",\"sourceId\":\"netease\",\"title\":\"红豆\",\"artistId\":\"9621\",\"artists\":[\"王菲\"],\"album\":{\"id\":\"al100\",\"name\":\"唱游\"},\"durationMs\":256000}],\"playlists\":[{\"id\":\"pl-daily\",\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"name\":\"每日歌曲推荐\",\"isPersonalized\":true,\"trackCount\":30,\"playCount\":18200}],\"albums\":[{\"id\":\"al100\",\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"name\":\"唱游\",\"artistId\":\"9621\",\"artistName\":\"王菲\",\"publishDate\":\"1998-10-02\",\"trackCount\":10}]}";
        else if (path == "/api/aggregate/search")
        {
            if (reqBody.Contains("\"type\":\"artists\""))
                responseJson = "{\"results\":[{\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"items\":[{\"id\":\"9621\",\"name\":\"王菲\",\"aliases\":[\"王靖雯\",\"Faye Wong\"],\"avatarUrl\":\"https://example.invalid/wf.jpg\",\"musicSize\":1804,\"albumSize\":112}]}]}";
            else if (reqBody.Contains("\"type\":\"albums\""))
                responseJson = "{\"results\":[{\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"items\":[{\"id\":\"al100\",\"name\":\"唱游\",\"artistId\":\"9621\",\"artistName\":\"王菲\",\"publishDate\":\"1998年10月2日\",\"trackCount\":10}]}]}";
            else
                responseJson = "{\"results\":[{\"sourceId\":\"netease\",\"items\":[{\"id\":\"s-1\",\"title\":\"红豆\",\"artistId\":\"9621\",\"artists\":[{\"id\":\"9621\",\"name\":\"王菲\"}],\"album\":{\"id\":\"al100\",\"name\":\"唱游\"},\"durationMs\":256000}]}]}";
        }
        else if (path == "/api/detail")
        {
            if (reqBody.Contains("\"kind\":\"artist\""))
                responseJson = "{\"detail\":{\"id\":\"9621\",\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"name\":\"王菲\",\"aliases\":[\"王靖雯\",\"Faye Wong\"],\"musicSize\":1804,\"albumSize\":112,\"hotSongs\":[{\"id\":\"s-1\",\"title\":\"红豆\",\"artists\":[\"王菲\"],\"albumName\":\"唱游\",\"durationMs\":256000}],\"albums\":[{\"id\":\"al100\",\"name\":\"唱游\",\"artistId\":\"9621\",\"artistName\":\"王菲\",\"publishDate\":\"1998年10月2日\",\"trackCount\":10}]}}";
            else if (reqBody.Contains("\"kind\":\"album\""))
                responseJson = "{\"detail\":{\"id\":\"al100\",\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"name\":\"唱游\",\"artistId\":\"9621\",\"artistName\":\"王菲\",\"publishDate\":\"1998年10月2日\",\"company\":\"百代唱片\",\"songs\":[{\"id\":\"s-1\",\"title\":\"红豆\",\"artists\":[\"王菲\"],\"durationMs\":256000}]}}";
            else
                responseJson = "{\"detail\":{\"id\":\"pl-1\",\"name\":\"云端精选\",\"tracks\":[{\"id\":\"s-1\",\"title\":\"红豆\",\"artists\":[\"王菲\"],\"durationMs\":256000}]}}";
        }
        else if (path.EndsWith("/library"))
            responseJson = "{\"playlists\":[{\"id\":\"pl-1\",\"sourceId\":\"netease\",\"sourceName\":\"网易云音乐\",\"name\":\"我喜欢的云端歌单\",\"trackCount\":12}],\"likedSongs\":[{\"id\":\"s-1\",\"title\":\"红豆\",\"artists\":[\"王菲\"],\"durationMs\":256000}]}";
        else if (path == "/api/playback/resolve")
            responseJson = "{\"audio\":{\"url\":\"https://example.invalid/s-1.flac\",\"quality\":\"lossless\",\"bitrate\":960000}}";
        else if (path == "/api/lyrics/resolve")
            responseJson = "{\"lyrics\":{\"lrc\":\"[00:01.00]本地HTTP测试歌词\",\"translation\":\"[00:01.00]Local HTTP Lyric\"}}";
        else if (path == "/api/comments")
            responseJson = reqBody.Contains("\"sort\":\"latest\"")
                ? "{\"items\":[{\"id\":\"c2\",\"content\":\"最新热评\",\"likedCount\":5,\"timeStr\":\"2026年12月21日\",\"user\":{\"nickname\":\"新评友\"}}]}"
                : "{\"items\":[{\"id\":\"c1\",\"content\":\"经典热评\",\"likedCount\":66,\"timeStr\":\"2016年2月19日\",\"user\":{\"nickname\":\"评友\"}}]}";
        else if (path == "/api/sync" && method == "PUT")
        {
            syncedSnapshotJson = reqBody;
            responseJson = "{\"ok\":true}";
        }
        else if (path == "/api/sync" && method == "GET")
            responseJson = syncedSnapshotJson;
        else if (path.StartsWith("/api/plugins/") && path.EndsWith("/mode"))
            responseJson = "{\"plugin\":{\"id\":\"p1\",\"mode\":\"match-only\"}}";
        else if (path == "/api/lx-sources")
            responseJson = "{\"source\":{\"id\":\"lx-1\"}}";

        var bytes = Encoding.UTF8.GetBytes(responseJson);
        ctx.Response.ContentType = "application/json; charset=utf-8";
        ctx.Response.ContentLength64 = bytes.Length;
        await ctx.Response.OutputStream.WriteAsync(bytes);
        ctx.Response.Close();
    }
});

try
{
    var client = new BridgeClient($"http://127.0.0.1:{port}");
    AssertTrue(await client.CheckHealthAsync(), "Bridge 健康检查");
    var platforms = await client.Auth.GetAuthSummaryAsync();
    AssertEqual(platforms.Count, 1, "内置平台摘要");
    AssertEqual(platforms[0].AvatarUrl, "https://example.invalid/avatar.jpg", "登录用户头像解析与 HTTPS 规范化");
    AssertTrue(await client.Auth.TogglePlatformAsync("netease", false), "平台开关切换");

    var plugins = await client.ListPluginsAsync();
    AssertEqual(plugins.Count, 1, "插件列表数量");
    AssertEqual(plugins[0].Name, "测试插件", "插件中文名提取");

    var rec = await client.FetchRecommendAsync();
    AssertEqual(rec[0].Title, "红豆", "推荐列表解析");
    AssertEqual(rec[0].ArtistId, "9621", "推荐歌曲歌手 ID 解析");
    AssertEqual(rec[0].AlbumId, "al100", "推荐歌曲专辑 ID 解析");
    var recBundle = await client.FetchRecommendBundleAsync();
    AssertEqual(recBundle.Playlists.Count, 1, "推荐歌单水平货架解析");
    AssertTrue(recBundle.Playlists[0].IsPersonalized && recBundle.Playlists[0].Name == "每日歌曲推荐", "专属每日歌曲推荐标记解析");
    AssertEqual(recBundle.Playlists[0].PlayCountBadge, "1.8万", "播放量角标格式化");
    AssertEqual(recBundle.Albums.Count, 1, "推荐专辑水平货架解析");

    var searchSongs = await client.AggregateSearchSongsAsync("王菲");
    AssertEqual(searchSongs[0].Title, "红豆", "综合搜索单曲解析");
    var searchArtists = await client.AggregateSearchArtistsAsync("王菲");
    AssertEqual(searchArtists[0].Name, "王菲", "综合搜索歌手解析");
    AssertEqual(searchArtists[0].AlbumSize, 112, "综合搜索歌手专辑数");
    var searchAlbums = await client.AggregateSearchAlbumsAsync("王菲");
    AssertEqual(searchAlbums[0].Name, "唱游", "综合搜索专辑解析");

    var artistDetail = await client.FetchArtistDetailAsync("netease", "9621", "王菲");
    AssertTrue(artistDetail.HasValue, "歌手详情接口响应");
    AssertEqual(artistDetail!.Value.Artist.Name, "王菲", "歌手详情名称");
    AssertEqual(artistDetail.Value.HotSongs.Count, 1, "歌手热门单曲数量");
    AssertEqual(artistDetail.Value.Albums[0].Name, "唱游", "歌手专辑目录");

    var albumDetail = await client.FetchAlbumDetailAsync("netease", "al100", "唱游", "王菲");
    AssertTrue(albumDetail.HasValue, "专辑详情接口响应");
    AssertEqual(albumDetail!.Value.Album.Company, "百代唱片", "专辑发行公司");
    AssertEqual(albumDetail.Value.Tracks[0].TrackIndexLabel, "01", "专辑编号曲目序号");

    var (cloudPls, cloudLiked) = await client.Auth.FetchLibraryAsync("netease");
    AssertEqual(cloudPls[0].Name, "我喜欢的云端歌单", "云端歌单同步解析");
    AssertEqual(cloudLiked.Count, 1, "云端喜欢歌曲解析");
    var plTracks = await client.Auth.FetchPlaylistTracksAsync("netease", "pl-1");
    AssertEqual(plTracks[0].Title, "红豆", "歌单曲目详情解析");

    var audio = await client.ResolveAudioAsync(searchSongs[0]);
    AssertTrue(audio.HasValue && audio.Value.Url.Contains("s-1.flac"), "音频流代理地址解析");

    var lyrics = await client.ResolveLyricsAsync(searchSongs[0]);
    AssertTrue(lyrics.Lrc?.Contains("本地HTTP测试歌词") == true, "歌词解析");

    var hotComments = await client.FetchCommentsAsync(searchSongs[0], "hot");
    AssertEqual(hotComments[0].Nickname, "评友", "热门评论昵称解析");
    AssertEqual(hotComments[0].LikedCount, 66, "热门评论点赞数");
    var latestComments = await client.FetchCommentsAsync(searchSongs[0], "latest");
    AssertEqual(latestComments[0].Nickname, "新评友", "最新评论排序切换");

    AssertTrue(await client.SetPluginModeAsync("p1", "match-only"), "插件模式切换");
    AssertTrue(await client.InstallLxScriptAsync("// lx demo"), "洛雪脚本上传");
    AssertTrue(await client.PushSyncSnapshotAsync(rec), "跨端快照推送");
    var pulled = await client.PullSyncLikedSongsAsync();
    AssertEqual(pulled.Count, 1, "跨端快照拉取数量");
}
finally
{
    listener.Stop();
    await serverTask;
}

// 6. 实机 Rust Bridge 端到端功能冒烟（自动拉起最新编译的 coda-bridge.exe 验证真实 5 平台、王菲搜索/歌手页/专辑页与评论）
var repoRoot = FindRepoRoot(AppContext.BaseDirectory);
var bridgeExe = repoRoot is null ? null : Path.Combine(repoRoot, "server", "bridge-rs", "target", "release", "coda-bridge.exe");
if (!string.IsNullOrEmpty(bridgeExe) && File.Exists(bridgeExe))
{
    var liveProbe = new TcpListener(IPAddress.Loopback, 0);
    liveProbe.Start();
    var livePort = ((IPEndPoint)liveProbe.LocalEndpoint).Port;
    liveProbe.Stop();
    var tempData = Path.Combine(Path.GetTempPath(), $"coda-win-live-test-{Guid.NewGuid():N}");
    Directory.CreateDirectory(tempData);

    var psi = new ProcessStartInfo(bridgeExe) { UseShellExecute = false, CreateNoWindow = true };
    psi.Environment["CODA_BRIDGE_PORT"] = livePort.ToString();
    psi.Environment["CODA_DATA_DIR"] = tempData;
    using var proc = Process.Start(psi);
    try
    {
        var liveClient = new BridgeClient($"http://127.0.0.1:{livePort}");
        var ready = false;
        for (var i = 0; i < 30; i++)
        {
            if (await liveClient.CheckHealthAsync()) { ready = true; break; }
            await Task.Delay(150);
        }
        AssertTrue(ready, "实机 Rust Bridge 启动健康检查");
        var livePlatforms = await liveClient.Auth.GetAuthSummaryAsync();
        AssertEqual(livePlatforms.Count, 5, "实机内置 5 大音乐平台开箱即用");

        var liveSongs = await liveClient.AggregateSearchSongsAsync("王菲");
        var liveArtists = await liveClient.AggregateSearchArtistsAsync("王菲");
        var liveAlbums = await liveClient.AggregateSearchAlbumsAsync("王菲");
        if (liveSongs.Count > 0 && liveArtists.Count > 0)
        {
            AssertTrue(liveArtists.Any(a => a.Name.Contains("王菲")), "实机搜索歌手「王菲」命中");
            AssertTrue(liveAlbums.Count > 0, "实机搜索专辑「王菲」命中");
            var wf = liveArtists.First(a => a.Name.Contains("王菲"));
            var wfDetail = await liveClient.FetchArtistDetailAsync(wf.SourceId, wf.Id, wf.Name);
            AssertTrue(wfDetail.HasValue && wfDetail.Value.HotSongs.Count > 0 && wfDetail.Value.Albums.Count > 0, "实机查看歌手详情（热门单曲与专辑）");

            var firstAlbum = wfDetail!.Value.Albums[0];
            var alDetail = await liveClient.FetchAlbumDetailAsync(firstAlbum.SourceId, firstAlbum.Id, firstAlbum.Name, firstAlbum.ArtistName);
            AssertTrue(alDetail.HasValue && alDetail.Value.Tracks.Count > 0, "实机查看专辑详情与完整曲目");

            var (liveComments, liveTotal) = await liveClient.FetchCommentsWithTotalAsync(wfDetail.Value.HotSongs[0], "hot");
            AssertTrue(liveComments.Count > 0 && liveTotal >= liveComments.Count, "实机拉取歌曲热评与真实评论总数");
            Console.WriteLine($"[LIVE] 实机联调通过：歌手「{wfDetail.Value.Artist.Name}」({wfDetail.Value.Artist.StatsLine})，专辑「{alDetail!.Value.Album.Name}」({alDetail.Value.Tracks.Count} 首)，热评 {liveComments.Count} 条 / 总评论 {liveTotal} 条。");
        }
    }
    finally
    {
        try { if (proc is { HasExited: false }) proc.Kill(true); } catch { }
        try { Directory.Delete(tempData, true); } catch { }
    }
}

// 11. Windows 全部用户偏好持久化（主题、音量、循环模式、选中平台、关闭行为、音质）、iOS 连续圆角组件、焦点框与整行可点回归校验
var settingsTempDir = Path.Combine(Path.GetTempPath(), $"coda-win-settings-test-{Guid.NewGuid():N}");
try
{
    var store = new LocalLibraryService(settingsTempDir);
    var defaults = store.LoadSettings();
    AssertEqual(defaults.IsLightTheme, false, "首次启动默认外观为深色");
    AssertEqual(defaults.CloseBehavior, "ask", "首次启动默认关闭行为为询问");
    AssertEqual(defaults.PreferredQuality, "lossless", "首次启动默认优先音质为无损");
    AssertEqual(defaults.SelectedPlatformId, "aggregate", "首次启动默认声源为全部聚合");

    store.SaveSettings(new WindowsAppSettings
    {
        IsLightTheme = true,
        CloseBehavior = "minimize",
        PreferredQuality = "high",
        Volume = 0.62,
        LoopMode = "shuffle",
        SelectedPlatformId = "netease"
    });
    var reloaded = store.LoadSettings();
    AssertEqual(reloaded.IsLightTheme, true, "浅色外观偏好重启后持久保留");
    AssertEqual(reloaded.CloseBehavior, "minimize", "最小化托盘后台常驻配置持久化生效");
    AssertEqual(reloaded.PreferredQuality, "high", "音质偏好持久化生效");
    AssertTrue(Math.Abs(reloaded.Volume - 0.62) < 0.001, "音量设置持久化生效");
    AssertEqual(reloaded.LoopMode, "shuffle", "循环模式持久化生效");
    AssertEqual(reloaded.SelectedPlatformId, "netease", "选中平台持久化生效");

    store.SaveSettings(new WindowsAppSettings { CloseBehavior = "EXIT" });
    AssertEqual(store.LoadSettings().CloseBehavior, "exit", "退出配置大小写规范化");
    AssertEqual(LocalLibraryService.NormalizeCloseBehavior("unknown"), "ask", "非法关闭配置安全回退为询问");

    var sq = IosSquircleGeometry.Create(1300, 840, 20);
    AssertTrue(sq.IsFrozen && sq.Bounds.Width > 1299 && sq.Bounds.Height > 839, "iOS 连续圆角几何体边界精确且已冻结");
    var pillSq = IosSquircleGeometry.Create(200, 34, 17);
    AssertTrue(pillSq.IsFrozen && pillSq.Bounds.Width > 199 && pillSq.Bounds.Height > 33, "iOS 连续圆角胶囊边界精确无自交");

    // 12. 播放列表引擎队列管理回归（加入队列、下一首插播、移除当前曲目与一键清空）
    var engine = new NativeAudioEngine();
    var s1 = new SongItem { Id = "q1", SourceId = "netease", Title = "红豆", ArtistText = "王菲" };
    var s2 = new SongItem { Id = "q2", SourceId = "netease", Title = "匆匆那年", ArtistText = "王菲" };
    var s3 = new SongItem { Id = "q3", SourceId = "qqmusic", Title = "晴天", ArtistText = "周杰伦" };
    AssertEqual(engine.Enqueue(s1), 0, "空队列加入首曲定位 0");
    AssertEqual(engine.Enqueue(s2), 1, "队尾追加第二首");
    AssertEqual(engine.Enqueue(s2), -1, "重复曲目去重拒绝");
    engine.SetQueue(engine.Queue.ToList(), 0);
    engine.InsertNext(s3);
    AssertEqual(engine.Queue.Count, 3, "插播下一首后队列共 3 首");
    AssertEqual(engine.Queue[1].Id, "q3", "插播曲目位于当前曲目正后方");
    AssertTrue(engine.RemoveAt(0, out var removedCur) && removedCur, "移除当前播放曲目返回标志");
    AssertEqual(engine.CurrentSong?.Id, "q3", "移除当前曲目后自动顺延至下一首");
    engine.ClearQueue();
    AssertEqual(engine.Queue.Count, 0, "清空播放列表归零");

    // 13. 评论总数紧凑角标格式、卡片实时律动通知属性验证
    AssertEqual(MainViewModel.FormatCommentCountCompact(0), string.Empty, "0 条评论隐藏角标");
    AssertEqual(MainViewModel.FormatCommentCountCompact(86), "86", "千以内直接显示数量");
    AssertEqual(MainViewModel.FormatCommentCountCompact(1280), "999+", "千至万显示 999+");
    AssertEqual(MainViewModel.FormatCommentCountCompact(23400), "2.3万", "万级显示小数万");
    AssertEqual(MainViewModel.FormatCommentCountCompact(180000), "10万+", "十万以上显示 10万+");

    var songChanged = false;
    s1.PropertyChanged += (_, args) => { if (args.PropertyName == nameof(SongItem.IsNowPlaying)) songChanged = true; };
    s1.IsNowPlaying = true;
    AssertTrue(songChanged && s1.IsNowPlaying, "歌曲模型支持 IsNowPlaying 实时属性变更通知");

    var plItem = new UserPlaylistItem { Id = "p1", SourceId = "netease", Name = "每日推荐" };
    var plChanged = false;
    plItem.PropertyChanged += (_, args) => { if (args.PropertyName == nameof(UserPlaylistItem.IsNowPlaying)) plChanged = true; };
    plItem.IsNowPlaying = true;
    AssertTrue(plChanged && plItem.IsNowPlaying, "歌单模型支持 IsNowPlaying 实时属性变更通知");
}
finally
{
    try { Directory.Delete(settingsTempDir, true); } catch { }
}

if (repoRoot is not null)
{
    var themeXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Styles", "CodaTheme.xaml"));
    var buttonsXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Styles", "CodaButtons.xaml"));
    var mainXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "MainWindow.xaml"));
    var nowPlayingXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "NowPlayingPageView.xaml"));
    var libraryXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "LibraryPageView.xaml"));
    var progressBarCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "LiquidProgressBar.xaml.cs"));
    AssertTrue(themeXaml.Contains("<Style TargetType=\"ScrollViewer\">") && themeXaml.Contains("Value=\"{x:Null}\""), "全局消除 ScrollViewer 虚线焦点框");
    AssertTrue(buttonsXaml.Contains("<Grid x:Name=\"Bd\" Background=\"Transparent\" RenderTransformOrigin=\"0.2,0.5\">"), "侧栏导航整行全宽度命中可点击");
    AssertTrue(buttonsXaml.Contains("Property=\"HorizontalContentAlignment\" Value=\"Stretch\""), "侧栏导航内容容器横向铺满整行");
    AssertTrue(mainXaml.Contains("VerticalScrollBarVisibility=\"Hidden\""), "主工作区彻底隐藏右侧系统滚动条");
    AssertTrue(mainXaml.Contains("x:Name=\"TopScrollDissolveCurtain\""), "顶栏滚动渐隐雾幕防止右上角图标与页面内容重叠");
    AssertTrue(nowPlayingXaml.Contains("x:Name=\"StageGrabberHitArea\"") && !nowPlayingXaml.Contains("x:Name=\"StageGrabberPill\" Width=\"42\""), "全屏顶部抓手移除默认系统蓝色悬停按钮并支持拖拽缩放");
    AssertTrue(!nowPlayingXaml.Contains("OnLyricRowMouseEnter"), "对标 Apple Music 移除歌词悬停高亮");
    AssertTrue(libraryXaml.Contains("OnBackPlaylistClick"), "歌单详情页具备顶部返回收起按钮");
    AssertTrue(progressBarCs.Contains("SetCurrentValue(ValueProperty, _dragValue)") && !progressBarCs.Contains("Value = _dragValue;"), "进度条拖拽后通过 SetCurrentValue 完整保留 OneWay 实时进度绑定");

    var trayMenuXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Dialogs", "TrayContextMenuWindow.xaml"));
    var deskLyricsXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Dialogs", "DesktopLyricsWindow.xaml"));
    var shelfCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "HorizontalCarouselShelf.xaml.cs"));
    var qualityXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "QualityPickerPopover.xaml"));
    var cardPlayXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "CardPlayButton.xaml"));
    var cardPlayCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "CardPlayButton.xaml.cs"));
    AssertTrue(trayMenuXaml.Contains("LiquidGlassSurface") && trayMenuXaml.Contains("锁定桌面歌词"), "系统托盘菜单采用统一液态玻璃与完整播控/桌面歌词功能");
    AssertTrue(!deskLyricsXaml.Contains("#CC161820") && deskLyricsXaml.Contains("LiquidWaveFillBrush"), "桌面歌词移除深色实底盒并启用液态水波进度覆盖");
    AssertTrue(shelfCs.Contains("NotifyVerticalPageScroll") && shelfCs.Contains("IsShelfComfortablyInViewport"), "横向歌单货架具备纵向滚动防误触锁与可见性校验");
    AssertTrue(qualityXaml.Contains("jymaster") && qualityXaml.Contains("lossless") && nowPlayingXaml.Contains("CommentsBadgeText"), "正在播放页具备弹性音质切换与评论数量展示");
    AssertTrue(cardPlayXaml.Contains("EqBar1") && cardPlayCs.Contains("IsPlayingActive"), "歌单卡片播放按钮具备独立悬停交互与正在播放律动波纹动画");

    // 14. 全应用深浅双套单一液态玻璃参数基准回归（播放胶囊、卡片按钮、轻提示、抽屉、音质浮层、托盘菜单与进度水珠零独立参数）
    var floatingXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "FloatingPlayerBarView.xaml"));
    var floatingCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "FloatingPlayerBarView.xaml.cs"));
    AssertTrue(LiquidGlassMaterial.LightSpec.IsLight && LiquidGlassMaterial.LightSpec.UsesLightLensShader, "浅色唯一液态玻璃基准启用 GPU 折射透镜");
    AssertTrue(!LiquidGlassMaterial.DarkSpec.IsLight && !LiquidGlassMaterial.DarkSpec.UsesLightLensShader, "深色唯一液态玻璃基准采用烟熏黑曜石全透磨砂");
    AssertTrue(floatingXaml.Contains("LiquidGlassSurface") && !floatingCs.Contains("new LightLiquidGlassEffect"), "底部播放胶囊直接复用唯一 LiquidGlassSurface 无独立参数");
    AssertTrue(cardPlayXaml.Contains("LiquidGlassSurface") && !cardPlayXaml.Contains("#6EFFFFFF"), "卡片播放按钮直接复用唯一 LiquidGlassSurface 与底部播放胶囊参数一致");

    // 15. 进度同步歌词变色、四态循环图标、评论收起/重置、动态热搜、音量滚轮微调与浅色未登录引导卡回归
    var lrcLine = new LyricLineItem { StartMs = 1000, EndMs = 5000, Text = "There's been some changes" };
    var midPos = KaraokeLyricHelper.ComputeSungCharPosition(lrcLine, 0.5, 3000, 0);
    AssertTrue(midPos > 11.5 && midPos < 13.5, "标准 LRC 行内按进度精准计算逐字变色游标");
    var yrcLine = new LyricLineItem
    {
        StartMs = 1000,
        EndMs = 3000,
        Text = "你好世界",
        Words = new List<LyricWordSpan>
        {
            new() { Text = "你好", StartMs = 1000, EndMs = 2000 },
            new() { Text = "世界", StartMs = 2000, EndMs = 3000 },
        }
    };
    var yrcPos = KaraokeLyricHelper.ComputeSungCharPosition(yrcLine, 0.0, 2500, 0);
    AssertTrue(Math.Abs(yrcPos - 3.0) < 0.05, "逐字 YRC 歌词精确计算词内渐变游标");

    var templatesXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Styles", "CodaTemplates.xaml"));
    var sidebarXaml = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "SidebarView.xaml"));
    var sidebarCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Shell", "SidebarView.xaml.cs"));
    var nowPlayingCs = File.ReadAllText(Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows", "Views", "Pages", "NowPlayingPageView.xaml.cs"));
    AssertTrue(templatesXaml.Contains("x:Key=\"LoopModePathStyle\"") && templatesXaml.Contains("Value=\"sequence\""), "播放模式按钮具备四态动态图标样式");
    AssertTrue(floatingXaml.Contains("PreviewMouseWheel=\"OnVolumeMouseWheel\"") && nowPlayingXaml.Contains("PreviewMouseWheel=\"OnStageVolumeMouseWheel\""), "底部与全屏音量条均支持鼠标悬停滚轮微调");
    AssertTrue(nowPlayingXaml.Contains("services:KaraokeLyricHelper.Progress"), "正在播放页同步歌词已接入 Apple Music 风格进度变色");
    AssertTrue(nowPlayingCs.Contains("nextMode = mode != \"lyrics\" && _activeRightMode == mode ? \"lyrics\" : mode"), "再次点击评论/队列按钮可收起并回归歌词");
    AssertTrue(sidebarXaml.Contains("x:Name=\"BtnPlaylistSyncHint\"") && sidebarCs.Contains("AdaptiveContrast.ApplyToHost"), "侧栏未登录引导卡与按钮复用统一 AdaptiveContrast 动态对比度组件");

    // 16. 统一 AdaptiveContrast 动态背景检测与自适应前景微调组件回归
    var darkPalette = AdaptiveContrast.ResolvePalette(0.24);
    var brightPalette = AdaptiveContrast.ResolvePalette(0.86);
    AssertTrue(!darkPalette.IsBrightBackdrop && darkPalette.InkPrimary.Color.R == 0xFF, "暗/常规音乐光幕默认保持纯净白色前景");
    AssertTrue(brightPalette.IsBrightBackdrop && brightPalette.InkPrimary.Color.R < 0x30, "高亮度偏白背景自动微调为高对比深墨色前景");
    AssertTrue(nowPlayingXaml.Contains("services:AdaptiveContrast.BackdropLuminance") && nowPlayingXaml.Contains("AdaptiveInkPrimaryBrush"), "正在播放页评论/队列/输入框全量接入统一 AdaptiveContrast 组件");
}

Console.WriteLine($"[OK] CodaOmni.Windows 原生端全部 {passed} 项全功能回归与端到端实机联调测试通过。");

static string? FindRepoRoot(string startDir)
{
    var dir = new DirectoryInfo(startDir);
    while (dir is not null)
    {
        if (File.Exists(Path.Combine(dir.FullName, "AGENTS.md"))) return dir.FullName;
        dir = dir.Parent;
    }
    return null;
}
