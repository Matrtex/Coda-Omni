// 隔离验证本地曲库的目录导入、升级迁移、离线检索、缓存恢复与兼容模式。

using System.IO;
using System.Text.Json;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Tests;

internal static class LocalLibraryIndexTests
{
    public static async Task<int> RunAllAsync()
    {
        var count = 0;
        void Check(bool condition, string message)
        {
            if (!condition) throw new InvalidOperationException($"曲库断言失败：{message}");
            count++;
        }

        var root = Directory.CreateTempSubdirectory("coda-library-test-");
        try
        {
            var data = root.CreateSubdirectory("data").FullName;
            var music = root.CreateSubdirectory("测试音乐").FullName;
            var nested = Directory.CreateDirectory(Path.Combine(music, "子目录")).FullName;
            var file = Path.Combine(nested, "Coda - 夜行曲.MP3");
            var lyrics = Path.ChangeExtension(file, ".lrc");
            await File.WriteAllTextAsync(file, "audio");
            await File.WriteAllTextAsync(lyrics, "[00:00]序曲");
            await File.WriteAllTextAsync(Path.Combine(nested, "忽略.txt"), "text");
            var store = new LocalLibraryService(data);
            var first = await CollectAsync(store.Tracks.LoadAsync([
                new SongItem { SourceId = "local", Id = "win-legacy", LocalPath = file },
                new SongItem { SourceId = "remote", Id = "ignored", LocalPath = file },
            ]));
            var song = first.Tracks.Single();
            Check(song.Id == "win-legacy" && song.SourceId == "local", "升级迁移保留收藏 ID");
            Check(song.LocalLrcPath == lyrics && song.ArtistText == "Coda" && song.Title == "夜行曲", "解析文件名与歌词");
            var hasDll = File.Exists(Path.Combine(AppContext.BaseDirectory, "coda_library.dll"));
            Check(store.Tracks.IsUsingFallback != hasDll, "根据安装产物选择原生或兼容模式");

            var added = Path.Combine(music, "100%_Live.flac");
            await File.WriteAllTextAsync(added, "audio");
            var folder = await CollectAsync(store.Tracks.ImportAsync([music, file.ToLowerInvariant(), added.ToLowerInvariant()]));
            Check(folder.Tracks.Count == 1 && folder.Unchanged == 3, "递归导入按规范路径去重");
            Check(folder.Tracks[0].LocalPath == added, "过滤非音频文件");
            var again = await CollectAsync(store.Tracks.ImportAsync([music]));
            Check(again.Tracks.Count == 0 && again.Unchanged == 2, "无变化不重新导入");
            Check((await store.Tracks.SearchAsync("夜行")).Single().Id == song.Id, "双字中文命中");
            Check((await store.Tracks.SearchAsync("CODa")).Single().Id == song.Id, "忽略大小写");
            Check((await store.Tracks.SearchAsync("%_liVE")).Single().LocalPath == added, "按字面匹配通配符");
            Check((await store.Tracks.SearchAsync("离线曲库")).Count == 2, "可按专辑检索");
            Check((await store.Tracks.SearchAsync("   ")).Count == 0, "空搜索不返回整个库");

            var reopen = new LocalLibraryService(data).Tracks;
            var cached = await CollectAsync(reopen.LoadAsync());
            Check(cached.Tracks.Count == 2 && cached.Tracks.Any(s => s.Id == song.Id), "重启保留原 ID");
            if (hasDll)
            {
                File.Delete(lyrics);
                var updated = await CollectAsync(reopen.RefreshAsync());
                var track = updated.Tracks.Single();
                Check(track.LocalLrcPath is null && track.Id == song.Id && updated.Unchanged == 1, "只更新变化的歌词");
                await File.AppendAllTextAsync(added, "-changed");
                var delta = await CollectAsync(reopen.RefreshAsync());
                Check(delta.Tracks.Single().Id == folder.Tracks[0].Id && delta.Unchanged == 1, "大小变化增量更新");
                await File.AppendAllTextAsync(added, "-reimport");
                var reimport = await CollectAsync(reopen.ImportAsync([added]));
                var manifest = Path.Combine(data, "library.paths.jsonl");
                Check(reimport.Tracks.Count == 1 && File.ReadLines(manifest).Count() == 2, "更新不重复追加清单");

                var pending = Path.Combine(data, "library.pending.jsonl");
                var third = Path.Combine(music, "临时导入.wma");
                await File.WriteAllTextAsync(third, "audio");
                await File.WriteAllTextAsync(pending, JsonSerializer.Serialize(new { Path = third, Id = "win-pending" }));
                var recovered = await CollectAsync(new LocalLibraryService(data).Tracks.LoadAsync());
                Check(recovered.Tracks.Any(s => s.Id == "win-pending") && !File.Exists(pending), "恢复兼容模式新增文件");

                var incompatible = root.CreateSubdirectory("incompatible").FullName;
                var db = Path.Combine(incompatible, "library.sqlite3");
                await File.WriteAllTextAsync(db, "incompatible");
                File.Copy(manifest, Path.Combine(incompatible, "library.paths.jsonl"));
                var fallback = new LocalLibraryService(incompatible).Tracks;
                var saved = await CollectAsync(fallback.LoadAsync());
                Check(fallback.IsUsingFallback && saved.Tracks.Count == 3, "索引不可读时按清单回退");
                Check((await fallback.SearchAsync("夜行曲")).Single().Id == song.Id, "兼容模式按文件名搜索");
                Check(await File.ReadAllTextAsync(db) == "incompatible", "保留不可读的原始索引");
            }

            var many = root.CreateSubdirectory("batch").FullName;
            for (var i = 0; i < 257; i++) File.WriteAllBytes(Path.Combine(many, $"整批{i:D3}.ogg"), []);
            var pages = new List<int>();
            await foreach (var batch in reopen.ImportAsync([many])) pages.Add(batch.Tracks.Count);
            Check(pages.SequenceEqual([256, 1]), "分批投递大曲库");
            Check((await reopen.SearchAsync("整批")).Count == 200, "大结果集上限");
            using var cancel = new CancellationTokenSource();
            await cancel.CancelAsync();
            try
            {
                await reopen.SearchAsync("整批", cancel.Token);
                Check(false, "取消过期查询");
            }
            catch (OperationCanceledException)
            {
                count++;
            }
            return count;
        }
        finally
        {
            root.Delete(recursive: true);
        }
    }

    private static async Task<(List<SongItem> Tracks, int Unchanged)> CollectAsync(IAsyncEnumerable<LocalTrackBatch> batches)
    {
        var tracks = new List<SongItem>();
        var unchanged = 0;
        await foreach (var batch in batches)
        {
            tracks.AddRange(batch.Tracks);
            unchanged += batch.Unchanged;
        }
        return (tracks, unchanged);
    }
}
