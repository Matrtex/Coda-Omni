// Windows 零视觉损失内存优化专项回归测试：校验封面脱离 MemoryStream 解码、阴影/模糊冻结池、懒挂载与共享菜单契约。

using System.IO;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Tests;

internal static class MemoryOptimizationTests
{
    public static async Task<int> RunAsync(string? repoRoot)
    {
        if (string.IsNullOrWhiteSpace(repoRoot))
        {
            throw new InvalidOperationException("[FAIL] 未定位到仓库根目录");
        }
        var count = 0;

        void AssertEqual<T>(T actual, T expected, string label)
        {
            if (!EqualityComparer<T>.Default.Equals(actual, expected))
            {
                throw new InvalidOperationException($"[FAIL] {label}: expected={expected}, actual={actual}");
            }
            count++;
        }

        void AssertTrue(bool cond, string label)
        {
            if (!cond) throw new InvalidOperationException($"[FAIL] {label}");
            count++;
        }

        // 1. 封面解码宽度分档归一化（合并重复缓存档位且保持 150%+ DPI 锐度）
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(48), 64, "小图标归档至 64");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(96), 96, "光幕基准归档至 96");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(128), 128, "单曲缩略图归档至 128");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(240), 320, "专辑墙 240 合并至 320 档");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(340), 320, "卡片 340 合并至 320 档");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(384), 400, "CoverFlow 384 合并至 400 档");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(420), 400, "大卡 420 合并至 400 档");
        AssertEqual(ArtworkImageHelper.NormalizeDecodeWidth(720), 640, "舞台大图归档至 640 档");

        // 2. 封面解码后彻底脱离 BitmapImage/MemoryStream 引用并生成冻结独立 BitmapSource
        var tmpFile = Path.Combine(Path.GetTempPath(), $"coda-art-mem-{Guid.NewGuid():N}.png");
        try
        {
            var pixels = new byte[128 * 128 * 4];
            for (var i = 0; i < pixels.Length; i += 4)
            {
                pixels[i] = 0x90;
                pixels[i + 1] = 0x60;
                pixels[i + 2] = 0x40;
                pixels[i + 3] = 0xFF;
            }
            var raw = BitmapSource.Create(128, 128, 96, 96, PixelFormats.Bgra32, null, pixels, 128 * 4);
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(raw));
            using (var fs = File.Create(tmpFile))
            {
                encoder.Save(fs);
            }

            var uri = new Uri(tmpFile).AbsoluteUri;
            var loaded = await ArtworkImageHelper.LoadBitmapAsync(uri, 128);
            AssertTrue(loaded is not null, "本地测试封面异步加载成功");
            AssertTrue(loaded!.IsFrozen, "解码封面必须已冻结供跨线程安全复用");
            AssertTrue(loaded is not BitmapImage, "解码结果不得保留强引用 MemoryStream 的 BitmapImage");
            AssertEqual(loaded.PixelWidth, 128, "解码后宽度与目标一致");
            ArtworkImageHelper.TrimCache(maxKeepEntries: 0);
        }
        finally
        {
            try { File.Delete(tmpFile); } catch { }
        }

        // 3. 液态玻璃阴影与羽化侧栏画刷冻结实例复用
        var sh1 = LiquidGlassMaterial.CreateElevationShadow(light: false, LiquidGlassVariant.Pill, 52.0);
        var sh2 = LiquidGlassMaterial.CreateElevationShadow(light: false, LiquidGlassVariant.Pill, 52.0);
        AssertTrue(sh1.IsFrozen && ReferenceEquals(sh1, sh2), "相同参数液态玻璃阴影必须命中冻结缓存池");
        var nav1 = LiquidGlassMaterial.CreateFaceBrush(light: true, LiquidGlassVariant.FeatheredNav);
        var nav2 = LiquidGlassMaterial.CreateFaceBrush(light: true, LiquidGlassVariant.FeatheredNav);
        AssertTrue(nav1.IsFrozen && ReferenceEquals(nav1, nav2), "侧栏羽化导航画刷复用冻结单例");

        // 4. 歌词行景深 BlurEffect 共享冻结池与离屏卸载
        var lineA = new LyricLineItem { Text = "第一句" };
        var lineB = new LyricLineItem { Text = "第二句" };
        lineA.ApplyContinuousFocus(2.0, lightBackdrop: false);
        lineB.ApplyContinuousFocus(2.0, lightBackdrop: false);
        AssertTrue(lineA.LineBlurEffect is not null && lineA.LineBlurEffect.IsFrozen, "非焦点歌词行模糊效果已冻结");
        AssertTrue(ReferenceEquals(lineA.LineBlurEffect, lineB.LineBlurEffect), "同模糊半径歌词行复用同一冻结 BlurEffect");
        lineA.ClearBlurEffect();
        AssertTrue(lineA.LineBlurEffect is null, "退出播放大屏后歌词行模糊效果立即释放");

        // 5. XAML 架构回归守卫：按需玻璃、懒挂载页与共享右键菜单
        var winRoot = Path.Combine(repoRoot, "clients", "windows", "CodaOmni.Windows");
        var surfaceXaml = File.ReadAllText(Path.Combine(winRoot, "Views", "Shell", "LiquidGlassSurface.xaml"));
        AssertTrue(!surfaceXaml.Contains("<VisualBrush", StringComparison.Ordinal), "LiquidGlassSurface.xaml 不得静态预建 VisualBrush");
        AssertTrue(!surfaceXaml.Contains("<BlurEffect", StringComparison.Ordinal), "LiquidGlassSurface.xaml 不得静态预建 BlurEffect");

        var cardBtnXaml = File.ReadAllText(Path.Combine(winRoot, "Views", "Shell", "CardPlayButton.xaml"));
        AssertTrue(cardBtnXaml.Contains("IsGlassActive=\"False\"", StringComparison.Ordinal), "CardPlayButton 默认保持液态玻璃休眠直至悬停或播放");

        var mainXaml = File.ReadAllText(Path.Combine(winRoot, "Views", "MainWindow.xaml"));
        foreach (var hostName in new[]
        {
            "DiscoverPageHost", "AlbumDetailPageHost", "CollectionPageHost",
            "LibraryPageHost", "ReportPageHost", "PlatformsPageHost",
            "SettingsPageHost", "ArtistDetailPageHost"
        })
        {
            AssertTrue(mainXaml.Contains($"x:Name=\"{hostName}\"", StringComparison.Ordinal), $"MainWindow 含懒加载次级页面宿主 {hostName}");
        }

        foreach (var pageFile in new[]
        {
            "HomePageView.xaml", "LibraryPageView.xaml", "AlbumDetailPageView.xaml",
            "CollectionPageView.xaml", "SearchPageView.xaml", "SearchHubView.xaml",
            "ArtistDetailPageView.xaml", "ReportPageView.xaml"
        })
        {
            var xaml = File.ReadAllText(Path.Combine(winRoot, "Views", "Pages", pageFile));
            AssertTrue(!xaml.Contains("<ContentControl.ContextMenu>", StringComparison.Ordinal), $"{pageFile} 不得在列表项模板内逐行实例化 ContextMenu");
            AssertTrue(xaml.Contains("PlacementTarget.DataContext", StringComparison.Ordinal), $"{pageFile} 共享 ContextMenu 必须绑定 PlacementTarget.DataContext");
        }

        return count;
    }
}
