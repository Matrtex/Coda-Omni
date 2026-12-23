// Windows Sleeve 无限二维唱片墙与真实音乐专辑准入过滤回归测试。

using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.Views.Shell;

namespace CodaOmni.Windows.Tests;

internal static class AlbumWallTests
{
    public static int RunAll()
    {
        var passed = 0;

        void AssertTrue(bool cond, string label)
        {
            if (!cond) throw new InvalidOperationException($"断言失败: {label}");
            passed++;
        }

        void AssertEqual<T>(T actual, T expected, string label)
        {
            if (!EqualityComparer<T>.Default.Equals(actual, expected))
                throw new InvalidOperationException($"断言失败: {label} (actual={actual}, expected={expected})");
            passed++;
        }

        // 1. Sleeve 黄金比例错行偏移
        var off0 = InfiniteAlbumWall.ComputeRowOffsetX(0, 0);
        var off1 = InfiniteAlbumWall.ComputeRowOffsetX(1, 0);
        var offNeg = InfiniteAlbumWall.ComputeRowOffsetX(-1, 0);
        AssertTrue(off0 >= 0 && off1 > 10 && offNeg >= 0 && Math.Abs(off1 - off0) > 20, "Sleeve 专辑墙相邻行错缝偏移有效且支持负行号");

        // 2. 二维互质晶格相邻与错行零重复
        const int wallPool = 24;
        var collisionFound = false;
        for (var r = -3; r <= 3; r++)
        {
            for (var c = -3; c <= 3; c++)
            {
                var cur = InfiniteAlbumWall.ResolveSleeveAlbumIndex(r, c, 2, wallPool);
                var right = InfiniteAlbumWall.ResolveSleeveAlbumIndex(r, c + 1, 2, wallPool);
                var downLeft = InfiniteAlbumWall.ResolveSleeveAlbumIndex(r + 1, c - 1, 2, wallPool);
                var down = InfiniteAlbumWall.ResolveSleeveAlbumIndex(r + 1, c, 2, wallPool);
                var downRight = InfiniteAlbumWall.ResolveSleeveAlbumIndex(r + 1, c + 1, 2, wallPool);
                if (cur == right || cur == downLeft || cur == down || cur == downRight) collisionFound = true;
            }
        }
        AssertTrue(!collisionFound, "Sleeve 二维晶格排布保证相邻及错行接触封面零重复");

        // 3. 真实音乐专辑准入过滤：剔除个人歌单、UGC 合集、DJ 串烧、电台、缺专辑 ID 并按归一化封面去重
        var filteredWall = AlbumWallFilter.FilterRealAlbums([
            new AlbumItem { Id = "al-1", SourceId = "apple", Name = "Random Access Memories", ArtistName = "Daft Punk", CoverUrl = "https://example.invalid/ram.jpg?param=200" },
            new AlbumItem { Id = "al-dup", SourceId = "qq", Name = "Random Access Memories", ArtistName = "Daft Punk", CoverUrl = "https://example.invalid/ram.jpg?param=400" },
            new AlbumItem { Id = "pl-1", SourceId = "netease", Name = "深夜emo个人私藏歌单合集", ArtistName = "某网友", CoverUrl = "https://example.invalid/ugc.jpg" },
            new AlbumItem { Id = "dj-1", SourceId = "kugou", Name = "2026抖音热歌车载DJ串烧", ArtistName = "群星", CoverUrl = "https://example.invalid/dj.jpg" },
            new AlbumItem { Id = "rad-1", SourceId = "netease", Name = "睡前助眠白噪音电台", ArtistName = "播客主播", CoverUrl = "https://example.invalid/radio.jpg" },
            new AlbumItem { Id = "", SourceId = "netease", Name = "缺专辑ID的单曲", ArtistName = "测试歌手", CoverUrl = "https://example.invalid/noid.jpg" }
        ]);
        AssertEqual(filteredWall.Count, 1, "真实音乐专辑过滤器剔除个人歌单/DJ串烧/电台/无专辑ID并按封面去重");
        AssertEqual(filteredWall[0].Id, "al-1", "真实音乐专辑过滤器保留唯一正规专辑");

        // 4. 从歌曲提取真实专辑：必须有真实专辑名与专辑 ID，不拿单曲标题冒充专辑
        var songWithAlbum = new SongItem
        {
            Id = "s-1",
            SourceId = "apple",
            Title = "Instant Crush",
            ArtistText = "Daft Punk",
            AlbumName = "Random Access Memories",
            AlbumId = "al-1",
            CoverUrl = "https://example.invalid/ram.jpg"
        };
        AssertTrue(AlbumWallFilter.TryCreateRealAlbumFromSong(songWithAlbum, out var extracted) && extracted.Name == "Random Access Memories",
            "带真实专辑信息的歌曲可提取正规专辑");

        var songNoAlbum = new SongItem
        {
            Id = "s-2",
            SourceId = "netease",
            Title = "个人收藏杂曲",
            ArtistText = "歌手B",
            AlbumName = string.Empty,
            AlbumId = string.Empty,
            CoverUrl = "https://example.invalid/single.jpg"
        };
        AssertTrue(!AlbumWallFilter.TryCreateRealAlbumFromSong(songNoAlbum, out _), "缺专辑名/专辑ID的歌曲绝不混入专辑墙");

        // 5. 严格点击/拖拽分离与自动漂移方向归一化
        AssertTrue(
            InfiniteAlbumWall.ShouldTreatAsClick(
                wasDragging: false, stoppedFastGlide: false, totalDragDistance: 2.0,
                new System.Windows.Point(100, 100), new System.Windows.Point(102, 101)),
            "静止微动点击正常进入专辑");
        AssertTrue(
            !InfiniteAlbumWall.ShouldTreatAsClick(
                wasDragging: true, stoppedFastGlide: false, totalDragDistance: 42.0,
                new System.Windows.Point(100, 100), new System.Windows.Point(140, 112)),
            "左键拖动松手绝不误触进入专辑");
        AssertTrue(
            !InfiniteAlbumWall.ShouldTreatAsClick(
                wasDragging: false, stoppedFastGlide: false, totalDragDistance: 18.0,
                new System.Windows.Point(100, 100), new System.Windows.Point(100, 100)),
            "来回拖回原点松手也不误判为点击");
        AssertTrue(
            !InfiniteAlbumWall.ShouldTreatAsClick(
                wasDragging: false, stoppedFastGlide: true, totalDragDistance: 0.0,
                new System.Windows.Point(100, 100), new System.Windows.Point(100, 100)),
            "高速惯性滑行时轻点急停不误进专辑");
        var (ddx, ddy) = InfiniteAlbumWall.ComputeDriftDirection(300, 400, 1, 0);
        AssertTrue(Math.Abs(ddx - 0.6) < 0.001 && Math.Abs(ddy - 0.8) < 0.001, "自动缓慢滚动顺应最新拖拽方向归一化");

        return passed;
    }
}
