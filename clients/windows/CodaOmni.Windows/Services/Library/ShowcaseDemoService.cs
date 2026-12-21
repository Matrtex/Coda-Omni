// Windows 原生端纯净演示数据构造服务：仅在传入 --screenshot-demo 命令行参数时激活展示视图，零商业平台或版权依赖。

using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Services;

public static class ShowcaseDemoService
{
    public static void Populate(MainViewModel vm)
    {
        var songs = new List<SongItem>
        {
            new() { Id = "w1", SourceId = "local-showcase", Title = "极光漫步 (Aurora Walk)", ArtistText = "Linnea", AlbumName = "Nocturne in Glass", DurationMs = 224_000, EyebrowLabel = "每日精选" },
            new() { Id = "w2", SourceId = "local-showcase", Title = "玻璃海湾 (Glass Cove)", ArtistText = "Coda Synth Lab", AlbumName = "Liquid Refraction", DurationMs = 198_000, EyebrowLabel = "液态声景" },
            new() { Id = "w3", SourceId = "local-showcase", Title = "午夜霓虹序曲", ArtistText = "Aria Chen", AlbumName = "Velvet City 2026", DurationMs = 245_000, EyebrowLabel = "编辑推荐" },
            new() { Id = "w4", SourceId = "local-showcase", Title = "翡翠林风 (Forest Echo)", ArtistText = "Kaito Takahashi", AlbumName = "Still Horizon", DurationMs = 210_000, EyebrowLabel = "器乐精选" },
            new() { Id = "w5", SourceId = "local-showcase", Title = "星辰潮汐 (Starlight Tide)", ArtistText = "Linnea", AlbumName = "Clear Frequencies", DurationMs = 236_000, EyebrowLabel = "沉浸声景" },
            new() { Id = "w6", SourceId = "local-showcase", Title = "晴空微风 (Clear Breeze)", ArtistText = "Sora Studio", AlbumName = "Open Horizons", DurationMs = 205_000, EyebrowLabel = "新辑速递" }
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
            new() { Id = "c1", Nickname = "流光听友", Content = "Windows 原生 WPF + Mica 亚克力毛玻璃配合桌面浮窗歌词，内存占用极低！", LikedCount = 142 },
            new() { Id = "c2", Nickname = "AudioCraft", Content = "支持 YRC/TTML 逐字歌词与 0.5s 精度微调，本地无损听歌体验极佳。", LikedCount = 95 },
            new() { Id = "c3", Nickname = "MiniHost", Content = "纯净宿主模式可无缝通过 Bridge 同步手机与腕表喜欢曲库。", LikedCount = 67 }
        };

        var plugins = new List<PluginSummary>
        {
            new() { Id = "local.sandbox.demo", Name = "本地离线示范核心", Version = "1.0.0", Mode = "enabled", Active = true },
            new() { Id = "lx.compat.sample", Name = "洛雪 script-compat 运行时验证", Version = "1.2.0", Mode = "enabled", Active = true }
        };

        vm.ApplyDemoShowcase(songs, lyrics, comments, plugins);
    }
}
