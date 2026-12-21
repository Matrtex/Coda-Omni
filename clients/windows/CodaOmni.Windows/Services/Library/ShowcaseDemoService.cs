// Windows 原生端纯净演示数据构造服务：仅在传入 --screenshot-demo 命令行参数时激活展示视图，零个人隐私或第三方版权素材。

using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Services;

public static class ShowcaseDemoService
{
    public static void Populate(MainViewModel vm)
    {
        var artDir = Path.Combine(Path.GetTempPath(), "coda-omni-showcase-art");
        Directory.CreateDirectory(artDir);
        var covers = new[]
        {
            GenerateCover(artDir, "c1.png", Color.FromRgb(0x28, 0x35, 0x7A), Color.FromRgb(0x6D, 0x45, 0xB8), Color.FromRgb(0x38, 0xBD, 0xF8)),
            GenerateCover(artDir, "c2.png", Color.FromRgb(0x0E, 0x4B, 0x66), Color.FromRgb(0x16, 0x8F, 0x9E), Color.FromRgb(0x7D, 0xE2, 0xD1)),
            GenerateCover(artDir, "c3.png", Color.FromRgb(0x5B, 0x1E, 0x4C), Color.FromRgb(0xC8, 0x4B, 0x6F), Color.FromRgb(0xF6, 0xAD, 0x6A)),
            GenerateCover(artDir, "c4.png", Color.FromRgb(0x13, 0x4A, 0x3A), Color.FromRgb(0x2A, 0x8C, 0x68), Color.FromRgb(0xA4, 0xE5, 0xB0)),
            GenerateCover(artDir, "c5.png", Color.FromRgb(0x1B, 0x29, 0x52), Color.FromRgb(0x3B, 0x67, 0xB2), Color.FromRgb(0x9C, 0xC6, 0xFF)),
            GenerateCover(artDir, "c6.png", Color.FromRgb(0x6E, 0x3A, 0x1F), Color.FromRgb(0xCE, 0x7B, 0x3A), Color.FromRgb(0xFA, 0xD4, 0x8B)),
        };

        var songs = new List<SongItem>
        {
            new() { Id = "w1", SourceId = "local-showcase", Title = "极光漫步 (Aurora Walk)", ArtistText = "Linnea", AlbumName = "Nocturne in Glass", DurationMs = 224_000, EyebrowLabel = "每日精选", CoverUrl = covers[0] },
            new() { Id = "w2", SourceId = "local-showcase", Title = "玻璃海湾 (Glass Cove)", ArtistText = "Coda Synth Lab", AlbumName = "Liquid Refraction", DurationMs = 198_000, EyebrowLabel = "液态声景", CoverUrl = covers[1] },
            new() { Id = "w3", SourceId = "local-showcase", Title = "午夜霓虹序曲", ArtistText = "Aria Chen", AlbumName = "Velvet City 2026", DurationMs = 245_000, EyebrowLabel = "编辑推荐", CoverUrl = covers[2] },
            new() { Id = "w4", SourceId = "local-showcase", Title = "翡翠林风 (Forest Echo)", ArtistText = "Kaito Takahashi", AlbumName = "Still Horizon", DurationMs = 210_000, EyebrowLabel = "器乐精选", CoverUrl = covers[3] },
            new() { Id = "w5", SourceId = "local-showcase", Title = "星辰潮汐 (Starlight Tide)", ArtistText = "Linnea", AlbumName = "Clear Frequencies", DurationMs = 236_000, EyebrowLabel = "沉浸声景", CoverUrl = covers[4] },
            new() { Id = "w6", SourceId = "local-showcase", Title = "晴空微风 (Clear Breeze)", ArtistText = "Sora Studio", AlbumName = "Open Horizons", DurationMs = 205_000, EyebrowLabel = "新辑速递", CoverUrl = covers[5] }
        };

        var yrc = string.Join('\n', new[]
        {
            "[8000,4800](8000,800,0)夜(8800,800,0)色(9600,900,0)轻(10500,900,0)轻(11400,1400,0)落(12000,800,0)下",
            "[14000,5200](14000,900,0)玻(14900,900,0)璃(15800,900,0)折(16700,900,0)射(17600,1600,0)微(18400,800,0)光",
            "[20000,6200](20000,900,0)让(20900,850,0)每(21750,850,0)一(22600,900,0)段(23500,1000,0)旋(24500,1700,0)律",
            "[27000,5600](27000,1000,0)跨(28000,900,0)越(28900,900,0)所(29800,900,0)有(30700,1900,0)边(31600,1000,0)界"
        });
        var trans = string.Join('\n', new[]
        {
            "[00:08.00]Night falls softly over the horizon",
            "[00:14.00]Liquid glass refracts the subtle glow",
            "[00:20.00]Let every flowing melody drift freely",
            "[00:27.00]Crossing every boundary with zero walls"
        });
        var lyrics = LyricParser.ParseLrc(yrc, trans, filterMetadata: false);

        var comments = new List<CommentItem>
        {
            new() { Id = "c1", Nickname = "流光听友", Content = "Windows 原生 WPF + 实时 GPU 液态玻璃折射与无底框水波桌面歌词，流畅度拉满！", LikedCount = 142 },
            new() { Id = "c2", Nickname = "AudioCraft", Content = "支持 YRC / TTML 逐字进度变色歌词与 0.5s 精度微调，本地无损听歌体验极佳。", LikedCount = 95 },
            new() { Id = "c3", Nickname = "MiniHost", Content = "内置多平台合规适配与跨端快照同步，手机与腕表无缝接力。", LikedCount = 67 }
        };

        var plugins = new List<PluginSummary>
        {
            new() { Id = "local.sandbox.demo", Name = "本地离线示范核心", Version = "1.0.0", Mode = "enabled", Active = true },
            new() { Id = "lx.compat.sample", Name = "洛雪 script-compat 运行时验证", Version = "1.2.0", Mode = "enabled", Active = true }
        };

        vm.ApplyDemoShowcase(songs, lyrics, comments, plugins);
        vm.RecommendPlaylists.Clear();
        for (var i = 0; i < songs.Count; i++)
        {
            vm.RecommendPlaylists.Add(new UserPlaylistItem
            {
                Id = $"demo-pl-{i}",
                SourceId = "local-showcase",
                SourceName = songs[i].ArtistText,
                Name = i == 0 ? "每日精选声景" : $"{songs[i].EyebrowLabel} · {songs[i].AlbumName}",
                CoverUrl = covers[i],
                TrackCount = 18 + i * 6,
                PlayCount = 120_000L + i * 85_000L,
                IsPersonalized = i < 2
            });
        }
        vm.NotifyHomeContentChanged();
    }

    private static string GenerateCover(string dir, string name, Color c1, Color c2, Color c3)
    {
        var path = Path.Combine(dir, name);
        const int size = 360;
        var dv = new DrawingVisual();
        using (var dc = dv.RenderOpen())
        {
            var bg = new LinearGradientBrush(c1, c2, new Point(0, 0), new Point(1, 1));
            dc.DrawRectangle(bg, null, new Rect(0, 0, size, size));

            var orb1 = new RadialGradientBrush(Color.FromArgb(0xCC, c3.R, c3.G, c3.B), Color.FromArgb(0x00, c3.R, c3.G, c3.B));
            dc.DrawEllipse(orb1, null, new Point(size * 0.76, size * 0.24), size * 0.56, size * 0.56);

            var orb2 = new RadialGradientBrush(Color.FromArgb(0x7A, 0xFF, 0xFF, 0xFF), Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF));
            dc.DrawEllipse(orb2, null, new Point(size * 0.22, size * 0.78), size * 0.44, size * 0.44);

            var ringPen = new Pen(new SolidColorBrush(Color.FromArgb(0x38, 0xFF, 0xFF, 0xFF)), 2.2);
            dc.DrawEllipse(null, ringPen, new Point(size * 0.5, size * 0.5), size * 0.26, size * 0.26);
            dc.DrawEllipse(new SolidColorBrush(Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF)), null, new Point(size * 0.5, size * 0.5), size * 0.14, size * 0.14);
        }
        var rtb = new RenderTargetBitmap(size, size, 96, 96, PixelFormats.Pbgra32);
        rtb.Render(dv);
        var enc = new PngBitmapEncoder();
        enc.Frames.Add(BitmapFrame.Create(rtb));
        using (var fs = File.Create(path)) enc.Save(fs);
        return new Uri(path).AbsoluteUri;
    }
}
