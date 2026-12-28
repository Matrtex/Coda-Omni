// 验证 Windows WPF 端统一歌单 JSON（v1）单/全量导入导出、旧格式兼容、冲突合并与坏文件保护。

using System.IO;
using System.Text.Json;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Tests;

public static class PlaylistExchangeTests
{
    public static int RunAll(string repoRoot)
    {
        var passed = 0;

        void AssertTrue(bool cond, string label)
        {
            if (!cond) throw new Exception($"WPF 歌单 JSON 断言失败 [{label}]");
            passed++;
        }

        void AssertEqual<T>(T actual, T expected, string label)
        {
            if (!EqualityComparer<T>.Default.Equals(actual, expected))
                throw new Exception($"WPF 歌单 JSON 断言失败 [{label}]：期望 {expected}，实际 {actual}");
            passed++;
        }

        string ReadFixture(string name) =>
            File.ReadAllText(Path.Combine(repoRoot, "core", "fixtures", "playlist-exchange", name));

        // 1. 统一 v1 单歌单与全部歌单往返
        var single = PlaylistExchangeService.Decode(ReadFixture("v1-single-mixed.json"));
        AssertEqual(single.Count, 1, "v1 单歌单数量");
        AssertEqual(single[0].Id, "pl-mixed-001", "v1 单歌单 id");
        AssertTrue(
            single[0].Songs.Select(s => s.SongKey).SequenceEqual(new[] { "source-alpha:1001", "source-beta:1001", "local:local-track-7" }),
            "v1 混合来源顺序"
        );

        var singleJson = PlaylistExchangeService.EncodeSingle(single[0], 1735344000000);
        using (var doc = JsonDocument.Parse(singleJson))
        {
            AssertEqual(doc.RootElement.GetProperty("schema").GetString(), PlaylistExchangeService.SchemaId, "v1 schema");
            AssertEqual(doc.RootElement.GetProperty("schemaVersion").GetInt32(), 1, "v1 schemaVersion");
            AssertEqual(doc.RootElement.GetProperty("kind").GetString(), "playlist", "v1 single kind");
        }
        AssertTrue(
            PlaylistExchangeService.Decode(singleJson)[0].Songs.Select(s => s.SongKey).SequenceEqual(single[0].Songs.Select(s => s.SongKey)),
            "v1 单歌单往返一致"
        );

        var all = PlaylistExchangeService.Decode(ReadFixture("v1-all-playlists.json"));
        AssertEqual(all.Count, 2, "v1 全部歌单数量");
        var allJson = PlaylistExchangeService.EncodeAll(all, 1735344500000);
        using (var doc = JsonDocument.Parse(allJson))
        {
            AssertEqual(doc.RootElement.GetProperty("kind").GetString(), "playlists", "v1 all kind");
        }
        AssertEqual(PlaylistExchangeService.Decode(allJson).Count, 2, "v1 全部歌单往返一致");

        // 2. 旧 WPF / Web / Android 兼容、冲突合并、幂等性与敏感字段剥离
        var wpf = PlaylistExchangeService.Decode(ReadFixture("legacy-wpf-playlists.json"));
        var web = PlaylistExchangeService.Decode(ReadFixture("legacy-web-local-playlists.json"));
        var android = PlaylistExchangeService.Decode(ReadFixture("legacy-android-array.json"));
        AssertEqual(wpf.Count, 1, "旧 WPF 云端歌单跳过");

        var merged = PlaylistExchangeService.Merge(single, wpf.Concat(web).Concat(android));
        AssertEqual(merged.Playlists.Count, 2, "合并后总歌单数");
        AssertEqual(merged.Playlists[0].Name, "夜航混合歌单", "冲突合并保留本地原标题");
        AssertTrue(
            merged.Playlists[0].Songs.Select(s => s.SongKey).SequenceEqual(
                new[] { "source-alpha:1001", "source-beta:1001", "local:local-track-7", "local:win-local-9", "source-delta:3003" }
            ),
            "冲突合并保持原序并追加去重曲目"
        );

        var exported = PlaylistExchangeService.EncodeAll(merged.Playlists, 1735346000000);
        foreach (var forbidden in new[] { "SESSION=secret", "SUQzAwAAAA==", "should-be-removed", "tok-123", "ticket=", "private.flac", "stream.mp3", "secret.flac", "content://" })
        {
            AssertTrue(!exported.Contains(forbidden, StringComparison.Ordinal), $"导出不含敏感内容:{forbidden}");
        }

        var again = PlaylistExchangeService.Merge(merged.Playlists, wpf.Concat(web).Concat(android));
        AssertEqual(again.AddedPlaylists, 0, "二次合并新增歌单为 0");
        AssertEqual(again.MergedPlaylists, 0, "二次合并冲突歌单为 0");
        AssertEqual(again.AddedSongs, 0, "二次合并新增曲目为 0");

        // 3. 所有共用坏文件样例原子拒绝
        using (var doc = JsonDocument.Parse(ReadFixture("invalid-cases.json")))
        {
            foreach (var item in doc.RootElement.GetProperty("cases").EnumerateArray())
            {
                var name = item.GetProperty("name").GetString()!;
                var raw = item.GetProperty("raw").GetString()!;
                var threw = false;
                try { PlaylistExchangeService.Decode(raw); }
                catch { threw = true; }
                AssertTrue(threw, $"拒绝坏文件:{name}");
            }
        }
        var deepThrew = false;
        try { PlaylistExchangeService.Decode(new string('[', 70) + new string(']', 70)); }
        catch { deepThrew = true; }
        AssertTrue(deepThrew, "拒绝超深嵌套");

        // 4. 跨端实时双向往返钩子
        var inPath = Environment.GetEnvironmentVariable("CODA_ROUNDTRIP_IN");
        var handoffRaw = !string.IsNullOrEmpty(inPath) ? File.ReadAllText(inPath) : ReadFixture("v1-single-mixed.json");
        var handoffLists = PlaylistExchangeService.Decode(handoffRaw);
        AssertTrue(handoffLists.Count > 0, "跨端输入歌单非空");
        var handoffSingle = PlaylistExchangeService.EncodeSingle(handoffLists[0], 1735344000000);
        var handoffAll = PlaylistExchangeService.EncodeAll(handoffLists, 1735344000000);
        var outSingle = Environment.GetEnvironmentVariable("CODA_ROUNDTRIP_OUT_SINGLE");
        if (!string.IsNullOrEmpty(outSingle)) File.WriteAllText(outSingle, handoffSingle);
        var outAll = Environment.GetEnvironmentVariable("CODA_ROUNDTRIP_OUT_ALL");
        if (!string.IsNullOrEmpty(outAll)) File.WriteAllText(outAll, handoffAll);
        AssertEqual(PlaylistExchangeService.Decode(handoffSingle).Count, 1, "跨端单歌单再解码");
        AssertEqual(PlaylistExchangeService.Decode(handoffAll).Count, handoffLists.Count, "跨端全部歌单再解码");

        return passed;
    }
}
