// Windows 原生端全量行为回归测试：音质格式化、LRC/YRC/TTML 逐字歌词解析、听歌报告与本地 HttpListener 真实 Bridge 客户端联调。

using System.Net;
using System.Net.Sockets;
using System.Text;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

void AssertEqual<T>(T actual, T expected, string label)
{
    if (!EqualityComparer<T>.Default.Equals(actual, expected))
    {
        throw new Exception($"断言失败 [{label}]：期望 {expected}，实际 {actual}");
    }
}

void AssertTrue(bool cond, string label)
{
    if (!cond) throw new Exception($"断言失败 [{label}]：条件未成立");
}

// 1. 音质与时长格式化
AssertEqual(FormatHelpers.FormatDuration(245_000), "4:05", "时长格式化");
AssertEqual(FormatHelpers.FormatQualityLabel("lossless", 935_088), "无损 · 935.1 kbps", "无损码率格式化");
AssertEqual(FormatHelpers.FormatQualityLabel("exhigh", 320_000), "极高 · 320 kbps", "320k 码率格式化");

// 2. 标准 LRC + 翻译 + 元数据过滤
var parsed = LyricParser.ParseLrc(
    "[00:00.00]作词：测试\n[00:10.00]第一句正文\n[00:15.00]第二句正文\n[00:20.00]第三句正文\n[00:25.00]第四句正文",
    "[00:10.05]First line"
);
AssertEqual(parsed.Count, 4, "过滤作词元数据行");
AssertEqual(parsed[0].Text, "第一句正文", "首行正文");
AssertEqual(parsed[0].Translation, "First line", "双语翻译对齐");
AssertEqual(LyricParser.FindActiveLineIndex(parsed, 16_000), 1, "二分定位当前歌词行");

// 3. YRC 与 AMLL TTML 逐字歌词解析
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
AssertEqual(ttml.Count, 1, "TTML 行数");
AssertEqual(ttml[0].Text, "星光", "TTML 文本");
AssertEqual(ttml[0].Translation, "Starlight", "TTML 翻译");
AssertEqual(ttml[0].Romanization, "seikou", "TTML 罗马音");
AssertTrue(ttml[0].IsSecondaryAgent, "TTML 对唱标识");

// 4. 听歌报告统计
var song = new SongItem { Id = "w1", SourceId = "local", Title = "测试曲目", ArtistText = "歌手A" };
var report = LocalLibraryService.BuildReport(new[]
{
    new ListeningRecordItem { SongKey = song.SongKey, Song = song, PlayedAt = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(), ListenedMs = 180_000, Completed = true }
}, 7);
AssertEqual(report.TotalPlays, 1, "报告播放次数");
AssertEqual(report.TotalMinutes, 3, "报告分钟数");

// 5. 启动本地真实 HttpListener 测试服务器，全链路测试 Windows BridgeClient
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
        string responseJson = "{}";

        if (path == "/api/health")
            responseJson = "{\"ok\":true}";
        else if (path == "/api/plugins")
            responseJson = "{\"plugins\":[{\"id\":\"p1\",\"mode\":\"enabled\",\"active\":true,\"sha256\":\"abc\",\"manifest\":{\"name\":{\"zh-Hans\":\"测试插件\"},\"version\":\"1.2.0\"}}]}";
        else if (path == "/api/recommend")
            responseJson = "{\"tracks\":[{\"id\":\"rec-1\",\"sourceId\":\"p1\",\"title\":\"推荐曲目\",\"artists\":[{\"name\":\"歌手甲\"}],\"durationMs\":200000}]}";
        else if (path == "/api/aggregate/search")
            responseJson = "{\"results\":[{\"sourceId\":\"p1\",\"items\":[{\"id\":\"s-1\",\"title\":\"搜索曲目\",\"artists\":[{\"name\":\"歌手乙\"}],\"durationMs\":180000}]}]}";
        else if (path == "/api/playback/resolve")
            responseJson = "{\"audio\":{\"url\":\"https://example.invalid/s-1.flac\",\"quality\":\"lossless\",\"bitrate\":960000}}";
        else if (path == "/api/lyrics/resolve")
            responseJson = "{\"lyrics\":{\"lrc\":\"[00:01.00]本地HTTP测试歌词\",\"translation\":\"[00:01.00]Local HTTP Lyric\"}}";
        else if (path == "/api/comments")
            responseJson = "{\"items\":[{\"id\":\"c1\",\"content\":\"很好听\",\"likedCount\":66,\"user\":{\"nickname\":\"评友\"}}]}";
        else if (path == "/api/sync" && method == "PUT")
        {
            using var reader = new StreamReader(ctx.Request.InputStream, Encoding.UTF8);
            syncedSnapshotJson = await reader.ReadToEndAsync();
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
    var plugins = await client.ListPluginsAsync();
    AssertEqual(plugins.Count, 1, "插件列表数量");
    AssertEqual(plugins[0].Name, "测试插件", "插件中文名提取");

    var rec = await client.FetchRecommendAsync();
    AssertEqual(rec[0].Title, "推荐曲目", "推荐列表解析");

    var search = await client.AggregateSearchSongsAsync("test");
    AssertEqual(search[0].Title, "搜索曲目", "聚合搜索解析");

    var audio = await client.ResolveAudioAsync(search[0]);
    AssertTrue(audio.HasValue && audio.Value.Url.EndsWith(".flac"), "音频流解析");

    var lyrics = await client.ResolveLyricsAsync(search[0]);
    AssertTrue(lyrics.Lrc?.Contains("本地HTTP测试歌词") == true, "歌词解析");

    var comments = await client.FetchCommentsAsync(search[0]);
    AssertEqual(comments[0].Nickname, "评友", "评论昵称解析");
    AssertEqual(comments[0].LikedCount, 66, "评论点赞数解析");

    AssertTrue(await client.SetPluginModeAsync("p1", "match-only"), "插件模式切换");
    AssertTrue(await client.InstallLxScriptAsync("// lx demo"), "洛雪脚本上传");
    AssertTrue(await client.PushSyncSnapshotAsync(rec), "跨端快照推送");

    var pulled = await client.PullSyncLikedSongsAsync();
    AssertEqual(pulled.Count, 1, "跨端快照拉取数量");
    AssertEqual(pulled[0].Title, "推荐曲目", "跨端快照曲目对齐");
}
finally
{
    listener.Stop();
    await serverTask;
}

Console.WriteLine("[OK] CodaOmni.Windows 原生端全部 18 项回归与端到端 HTTP 联调测试通过。");
