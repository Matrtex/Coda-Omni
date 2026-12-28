// 验证 Windows WPF 端统一歌单 JSON（v1）编解码、严格 UTF-8、URL/递归防泄漏、cloud+大整数重启保留、原子写盘与 16 MiB 边界。

using System.IO;
using System.Text;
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
            File.ReadAllText(Path.Combine(repoRoot, "core", "fixtures", "playlist-exchange", name), PlaylistSanitizeHelper.StrictUtf8);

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

        // 3. cloud + song 同大整数 ID 全链路与重启持久化不丢不冲突
        var cloudLists = PlaylistExchangeService.Decode(ReadFixture("v1-cloud-bigint-edge.json"));
        AssertEqual(cloudLists.Count, 1, "cloud 大整数歌单数量");
        AssertEqual(cloudLists[0].Songs.Count, 3, "cloud 与 song 同 ID 共存");
        AssertEqual(cloudLists[0].Songs[0].Id, "9007199254740993", "大整数 song ID 精确保留");
        AssertEqual(cloudLists[0].Songs[0].Kind, "song", "普通曲目 kind");
        AssertEqual(cloudLists[0].Songs[1].Id, "9007199254740993", "大整数 cloud ID 精确保留");
        AssertEqual(cloudLists[0].Songs[1].Kind, "cloud", "云盘曲目 kind");
        AssertEqual(cloudLists[0].Songs[2].Id, "18446744073709551615", "64位无符号整数 ID 精确保留");

        var tempDir = Path.Combine(Path.GetTempPath(), $"coda-wpf-pl-test-{Guid.NewGuid():N}");
        Directory.CreateDirectory(tempDir);
        try
        {
            var svc1 = new LocalLibraryService(tempDir);
            svc1.SaveLocalPlaylists(cloudLists);
            var svc2 = new LocalLibraryService(tempDir);
            var reloaded = svc2.LoadLocalPlaylists();
            AssertEqual(reloaded.Count, 1, "重启加载歌单数");
            AssertEqual(reloaded[0].Songs.Count, 3, "重启后 cloud 与 song 不冲突不丢失");
            AssertEqual(reloaded[0].Songs[0].Kind, "song", "重启保留 song kind");
            AssertEqual(reloaded[0].Songs[1].Kind, "cloud", "重启保留 cloud kind");
            AssertEqual(reloaded[0].Songs[2].Id, "18446744073709551615", "重启保留大整数 ID");

            // 重命名、移除曲目与删除歌单持久化回归
            reloaded[0].Name = "云盘与大整数重命名";
            reloaded[0].Songs.RemoveAt(0);
            reloaded[0].TrackCount = reloaded[0].Songs.Count;
            svc2.SaveLocalPlaylists(reloaded);
            var afterEdit = new LocalLibraryService(tempDir).LoadLocalPlaylists();
            AssertEqual(afterEdit[0].Name, "云盘与大整数重命名", "重命名重启保留");
            AssertEqual(afterEdit[0].Songs.Count, 2, "移除曲目重启保留");
            AssertEqual(afterEdit[0].Songs[0].Kind, "cloud", "移除 song 后 cloud 仍保留");

            svc2.SaveLocalPlaylists(Array.Empty<CodaOmni.Windows.Models.UserPlaylistItem>());
            AssertEqual(new LocalLibraryService(tempDir).LoadLocalPlaylists().Count, 0, "删除歌单重启保留");

            // 严格 UTF-8 拒绝非法字节与原子写盘/失败保原件
            var badUtf8Path = Path.Combine(tempDir, "bad-utf8.json");
            File.WriteAllBytes(badUtf8Path, new byte[] { 0xFF, 0xFE, 0x7B, 0x7D });
            var utf8Rejected = false;
            try { PlaylistSanitizeHelper.ReadAllTextStrictUtf8(badUtf8Path, PlaylistExchangeService.MaxBytes); }
            catch (DecoderFallbackException) { utf8Rejected = true; }
            AssertTrue(utf8Rejected, "严格 UTF-8 拒绝非法字节序列");

            var exportPath = Path.Combine(tempDir, "export-atomic.json");
            PlaylistSanitizeHelper.WriteAllTextAtomic(exportPath, "{\"orig\":true}");
            AssertEqual(File.ReadAllText(exportPath, PlaylistSanitizeHelper.StrictUtf8), "{\"orig\":true}", "首次原子落盘成功");
            PlaylistSanitizeHelper.WriteAllTextAtomic(exportPath, singleJson);
            AssertEqual(PlaylistExchangeService.Decode(File.ReadAllText(exportPath, PlaylistSanitizeHelper.StrictUtf8)).Count, 1, "覆盖原子落盘成功");

            var failOnDir = false;
            var dirTarget = Path.Combine(tempDir, "existing-dir");
            Directory.CreateDirectory(dirTarget);
            try { PlaylistSanitizeHelper.WriteAllTextAtomic(dirTarget, singleJson); }
            catch { failOnDir = true; }
            AssertTrue(failOnDir, "写入目录路径原子失败");
            AssertTrue(Directory.GetFiles(tempDir, "*.tmp").Length == 0, "失败后无残留临时文件");
        }
        finally
        {
            try { Directory.Delete(tempDir, recursive: true); } catch { }
        }

        // 4. URL userinfo、敏感查询参数、递归路径/签名/JWT 剥离与无害封面保留
        var leakLists = PlaylistExchangeService.Decode(ReadFixture("legacy-bigint-and-leaks.json"));
        AssertEqual(leakLists.Count, 1, "泄漏样例解码成功");
        AssertEqual(leakLists[0].Songs[0].Id, "9007199254740993", "旧版大整数 ID 精确保留");
        AssertEqual(leakLists[0].Songs[1].Id, "18446744073709551615", "旧版 64 位整数 ID 精确保留");
        AssertEqual(leakLists[0].Songs[1].CoverUrl, "https://example.invalid/covers/clean.jpg?param=300y300", "无害封面 URL 保留");
        var leakExport = PlaylistExchangeService.EncodeAll(leakLists, 1735348000000);
        foreach (var forbidden in new[]
        {
            "user:pass@", "X-Amz-Signature", "vkey=", "Users", "/Users/alice", "/storage/emulated",
            "eyJhbGciOiJIUzI1NiJ9", "/api/proxy/", "sig=deadbeef", "stream.flac", "emptyAfterStrip"
        })
        {
            AssertTrue(!leakExport.Contains(forbidden, StringComparison.Ordinal), $"深度清洗不含泄漏:{forbidden}");
        }
        AssertTrue(leakExport.Contains("param=300y300", StringComparison.Ordinal), "深度清洗保留无害参数");

        // 5. 所有共用坏文件样例原子拒绝 + 16 MiB 边界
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

        var oversizeThrew = false;
        var prefix = "{\"schema\":\"coda-omni.playlist-exchange\",\"schemaVersion\":1,\"kind\":\"playlist\",\"exportedAt\":1,\"playlists\":[{\"id\":\"p\",\"title\":\"big\",\"description\":\"";
        var suffix = "\",\"songs\":[]}]}";
        var exactPad = PlaylistExchangeService.MaxBytes - Encoding.UTF8.GetByteCount(prefix) - Encoding.UTF8.GetByteCount(suffix);
        var exactPayload = prefix + new string('a', exactPad) + suffix;
        AssertEqual(Encoding.UTF8.GetByteCount(exactPayload), PlaylistExchangeService.MaxBytes, "构造精确 16 MiB 载荷");
        AssertEqual(PlaylistExchangeService.Decode(exactPayload).Count, 1, "精确 16 MiB 允许解码");
        try { PlaylistExchangeService.Decode(prefix + new string('a', exactPad + 1) + suffix); }
        catch { oversizeThrew = true; }
        AssertTrue(oversizeThrew, "超过 16 MiB 拒绝解码");

        // 5b. 事项 #149：自选封面生成样图去元数据、1:1 裁剪、离线重启持久化、移除恢复默认、坏图保原图与 4 MiB 总量校验
        var samplePng = BuildSyntheticPngWithMetadata(640, 400, "GPS=39.9,116.4 C:\\Users\\alice\\secret.png");
        var processedCover = PlaylistCoverService.ProcessLocalCoverBytes(samplePng);
        AssertEqual(processedCover.MimeType, "image/jpeg", "自选封面重编码类型");
        AssertEqual(processedCover.Width, 400, "非方形样图 1:1 居中裁剪宽");
        AssertEqual(processedCover.Height, 400, "非方形样图 1:1 居中裁剪高");
        var jpegBytes = PlaylistCoverService.DecodeBase64Strict(processedCover.DataBase64);
        AssertTrue(jpegBytes.Length <= PlaylistCoverService.MaxBytes, "单张自选封面不超过 128 KiB");
        var jpegLatin = Encoding.Latin1.GetString(jpegBytes);
        foreach (var leaked in new[] { "GPS=39.9", "alice", "secret.png", "tEXt", "Exif" })
        {
            AssertTrue(!jpegLatin.Contains(leaked, StringComparison.Ordinal), $"重编码封面无元数据泄漏:{leaked}");
        }

        var badImgThrew = false;
        try { PlaylistCoverService.ProcessLocalCoverBytes(Encoding.UTF8.GetBytes("not-a-valid-image")); }
        catch { badImgThrew = true; }
        AssertTrue(badImgThrew, "损坏图片拒绝解码");

        var coverLists = PlaylistExchangeService.Decode(ReadFixture("v1-custom-cover.json"));
        AssertEqual(coverLists.Count, 1, "共用自选封面样例解码");
        AssertTrue(coverLists[0].CoverImage is not null, "共用样例保留 coverImage");
        AssertEqual(coverLists[0].CoverImage!.Width, 64, "共用样例封面宽");

        var coverDir = Path.Combine(Path.GetTempPath(), $"coda-wpf-cover-test-{Guid.NewGuid():N}");
        Directory.CreateDirectory(coverDir);
        try
        {
            coverLists[0].CoverImage = processedCover;
            var lib1 = new LocalLibraryService(coverDir);
            lib1.SaveLocalPlaylists(coverLists);
            var reloadedCover = new LocalLibraryService(coverDir).LoadLocalPlaylists();
            AssertEqual(reloadedCover[0].CoverImage?.DataBase64, processedCover.DataBase64, "自选封面离线重启保留");

            var exportedCoverJson = PlaylistExchangeService.EncodeSingle(reloadedCover[0], 1735349600000);
            AssertTrue(!exportedCoverJson.Contains("alice", StringComparison.Ordinal), "导出 JSON 无本机路径");
            AssertEqual(PlaylistExchangeService.Decode(exportedCoverJson)[0].CoverImage?.DataBase64, processedCover.DataBase64, "自选封面 JSON 往返一致");

            reloadedCover[0].CoverImage = null;
            lib1.SaveLocalPlaylists(reloadedCover);
            AssertTrue(new LocalLibraryService(coverDir).LoadLocalPlaylists()[0].CoverImage is null, "移除封面恢复默认重启保留");
        }
        finally
        {
            try { Directory.Delete(coverDir, recursive: true); } catch { }
        }

        // 4 MiB 单文件总封面预算校验（真实可完整解码的 ~110 KiB 合法无元数据 PNG）
        var validBigPng = BuildSyntheticPngWithMetadata(192, 192, null);
        AssertTrue(validBigPng.Length > 100 * 1024 && validBigPng.Length <= PlaylistCoverService.MaxBytes, "构造合法 ~110 KiB 封面");
        var bigCover = new PlaylistCoverImage { MimeType = "image/png", Width = 192, Height = 192, DataBase64 = Convert.ToBase64String(validBigPng) };
        var overBudgetLists = Enumerable.Range(0, 40).Select(i => new CodaOmni.Windows.Models.UserPlaylistItem
        {
            Id = $"ov-{i}", Name = $"预算-{i}", CoverImage = bigCover, IsCloud = false, Songs = new()
        }).ToList();
        var budgetThrew = false;
        try { PlaylistExchangeService.EncodeAll(overBudgetLists, 1); }
        catch { budgetThrew = true; }
        AssertTrue(budgetThrew, "超过 4 MiB 总封面预算拒绝导出");

        // 6. 跨端实时双向往返钩子
        var inPath = Environment.GetEnvironmentVariable("CODA_ROUNDTRIP_IN");
        var handoffRaw = !string.IsNullOrEmpty(inPath) ? File.ReadAllText(inPath, PlaylistSanitizeHelper.StrictUtf8) : ReadFixture("v1-single-mixed.json");
        var handoffLists = PlaylistExchangeService.Decode(handoffRaw);
        AssertTrue(handoffLists.Count > 0, "跨端输入歌单非空");
        var handoffSingle = PlaylistExchangeService.EncodeSingle(handoffLists[0], 1735344000000);
        var handoffAll = PlaylistExchangeService.EncodeAll(handoffLists, 1735344000000);
        var outSingle = Environment.GetEnvironmentVariable("CODA_ROUNDTRIP_OUT_SINGLE");
        if (!string.IsNullOrEmpty(outSingle)) PlaylistSanitizeHelper.WriteAllTextAtomic(outSingle, handoffSingle);
        var outAll = Environment.GetEnvironmentVariable("CODA_ROUNDTRIP_OUT_ALL");
        if (!string.IsNullOrEmpty(outAll)) PlaylistSanitizeHelper.WriteAllTextAtomic(outAll, handoffAll);
        AssertEqual(PlaylistExchangeService.Decode(handoffSingle).Count, 1, "跨端单歌单再解码");
        AssertEqual(PlaylistExchangeService.Decode(handoffAll).Count, handoffLists.Count, "跨端全部歌单再解码");

        return passed;
    }

    /// 在已加载的 WPF Application STA 上下文中验证 3D 封面流响应自建歌单自选封面更换与移除。
    public static int VerifyCoverFlowCoverRefresh()
    {
        var samplePng = BuildSyntheticPngWithMetadata(128, 96, null);
        var processedCover = PlaylistCoverService.ProcessLocalCoverBytes(samplePng);
        var vmDir = Path.Combine(Path.GetTempPath(), $"coda-wpf-cf-test-{Guid.NewGuid():N}");
        Directory.CreateDirectory(vmDir);
        try
        {
            var vm = new CodaOmni.Windows.ViewModels.MainViewModel(new LocalLibraryService(vmDir)) { SuppressSettingsSave = true };
            var pl = vm.CreateLocalPlaylist("封面流联动歌单")!;
            var view = new CodaOmni.Windows.Views.Pages.CoverFlowPageView { DataContext = vm };
            view.RebuildDeck();
            if (view.GetDeckCoverUrl(pl.PlaylistKey) is not null)
                throw new Exception("初始新建空歌单在封面流中不应已有自选封面");
            vm.SetLocalPlaylistCover(pl, processedCover);
            var afterSet = view.GetDeckCoverUrl(pl.PlaylistKey);
            if (string.IsNullOrEmpty(afterSet) || !afterSet.StartsWith("data:image/jpeg;base64,", StringComparison.Ordinal))
                throw new Exception("设置自选封面后 3D 封面流卡组应自动同步为新封面 DataURL");
            vm.SetLocalPlaylistCover(pl, null);
            var afterClear = view.GetDeckCoverUrl(pl.PlaylistKey);
            if (afterClear is not null)
                throw new Exception("移除自选封面后 3D 封面流卡组应自动恢复默认封面");
            return 3;
        }
        finally
        {
            try { Directory.Delete(vmDir, recursive: true); } catch { }
        }
    }

    private static byte[] BuildSyntheticPngWithMetadata(int width, int height, string? secretText)
    {
        static uint Crc32(byte[] data)
        {
            var crc = 0xFFFFFFFFu;
            foreach (var b in data)
            {
                crc ^= b;
                for (var i = 0; i < 8; i++) crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB88320u : crc >> 1;
            }
            return ~crc;
        }
        static uint Adler32(byte[] data)
        {
            uint a = 1, b = 0;
            foreach (var x in data) { a = (a + x) % 65521; b = (b + a) % 65521; }
            return (b << 16) | a;
        }
        static void WriteBE32(Stream s, uint v)
        {
            s.WriteByte((byte)(v >> 24));
            s.WriteByte((byte)(v >> 16));
            s.WriteByte((byte)(v >> 8));
            s.WriteByte((byte)v);
        }
        static void WriteChunk(Stream s, string type, byte[] data)
        {
            var tb = Encoding.ASCII.GetBytes(type);
            WriteBE32(s, (uint)data.Length);
            s.Write(tb, 0, 4);
            s.Write(data, 0, data.Length);
            var crcBuf = new byte[4 + data.Length];
            Buffer.BlockCopy(tb, 0, crcBuf, 0, 4);
            Buffer.BlockCopy(data, 0, crcBuf, 4, data.Length);
            WriteBE32(s, Crc32(crcBuf));
        }
        using var ms = new MemoryStream();
        ms.Write(new byte[] { 0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A });
        using (var ihdr = new MemoryStream())
        {
            WriteBE32(ihdr, (uint)width);
            WriteBE32(ihdr, (uint)height);
            ihdr.Write(new byte[] { 8, 2, 0, 0, 0 });
            WriteChunk(ms, "IHDR", ihdr.ToArray());
        }
        if (!string.IsNullOrEmpty(secretText))
        {
            var textBytes = Encoding.UTF8.GetBytes("Comment\0" + secretText);
            WriteChunk(ms, "tEXt", textBytes);
        }
        var raw = new byte[(width * 3 + 1) * height];
        var pos = 0;
        for (var y = 0; y < height; y++)
        {
            raw[pos++] = 0;
            for (var x = 0; x < width; x++)
            {
                raw[pos++] = (byte)((x * 255) / Math.Max(1, width));
                raw[pos++] = (byte)((y * 255) / Math.Max(1, height));
                raw[pos++] = (byte)(((x + y) * 127) / Math.Max(1, width + height));
            }
        }
        using (var z = new MemoryStream())
        {
            z.WriteByte(0x78);
            z.WriteByte(0x01);
            var off = 0;
            while (off < raw.Length)
            {
                var take = Math.Min(65535, raw.Length - off);
                z.WriteByte(off + take == raw.Length ? (byte)1 : (byte)0);
                var len = (ushort)take;
                var nlen = (ushort)~len;
                z.WriteByte((byte)(len & 0xFF));
                z.WriteByte((byte)(len >> 8));
                z.WriteByte((byte)(nlen & 0xFF));
                z.WriteByte((byte)(nlen >> 8));
                z.Write(raw, off, take);
                off += take;
            }
            WriteBE32(z, Adler32(raw));
            WriteChunk(ms, "IDAT", z.ToArray());
        }
        WriteChunk(ms, "IEND", Array.Empty<byte>());
        return ms.ToArray();
    }
}
