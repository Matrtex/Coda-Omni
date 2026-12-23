// 正在播放舞台与全应用 iOS 纯色小图标同源细微电影胶片颗粒噪点画刷生成器：一次生成并冻结无缝纹理，零运行时分配。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Shapes;

namespace CodaOmni.Windows.Services;

public static class FilmGrainHelper
{
    private const int StageTileSize = 256;
    private const int IconTileSize = 96;

    /// 适用于深色/常规彩色朦胧背景的细腻微颗粒平铺画刷。
    public static ImageBrush SubtleGrainBrush { get; } = CreateStageGrainBrush(darkMode: true);

    /// 适用于极亮浅色封面背景的细腻微颗粒平铺画刷。
    public static ImageBrush LightBackdropGrainBrush { get; } = CreateStageGrainBrush(darkMode: false);

    /// 统一刷新工作区或侧栏的纯银盐胶片微颗粒层（无柔光发灰，纯黑白底板叠加克制复古海报颗粒）。
    public static void ApplyPosterCanvas(Shape? grainLayer, bool isLight, bool isSidebar = false)
    {
        if (grainLayer is null) return;
        grainLayer.Fill = isLight ? LightBackdropGrainBrush : SubtleGrainBrush;
        grainLayer.Opacity = isLight
            ? (isSidebar ? 0.044 : 0.052)
            : (isSidebar ? 0.056 : 0.068);
    }

    /// 适用于深色主题浅色图标（亮白/亮银图形）的细腻银盐微颗粒覆盖画刷（与大屏噪点同源质感）。
    public static ImageBrush LightInkIconGrainBrush { get; } = CreateIconGrainBrush(lightInk: true);

    /// 适用于浅色主题深色图标（纯黑/深灰图形）的细腻银盐微颗粒覆盖画刷（与大屏噪点同源质感）。
    public static ImageBrush DarkInkIconGrainBrush { get; } = CreateIconGrainBrush(lightInk: false);

    private static ImageBrush CreateStageGrainBrush(bool darkMode)
    {
        var bmp = new WriteableBitmap(StageTileSize, StageTileSize, 96, 96, PixelFormats.Pbgra32, null);
        var pixels = new byte[StageTileSize * StageTileSize * 4];
        uint state = darkMode ? 0x5A17C93Du : 0x7E4B219Fu;

        for (var i = 0; i < StageTileSize * StageTileSize; i++)
        {
            var r1 = NextByte(ref state);
            var r2 = NextByte(ref state);
            var sample = (r1 + r2) >> 1;

            byte lum;
            byte alpha;
            if (darkMode)
            {
                var centered = sample - 128;
                if (centered >= 0)
                {
                    lum = 242;
                    alpha = (byte)Math.Clamp(centered * 1.15, 0, 155);
                }
                else
                {
                    lum = 10;
                    alpha = (byte)Math.Clamp((-centered) * 1.0, 0, 130);
                }
            }
            else
            {
                var centered = sample - 128;
                lum = centered >= 0 ? (byte)255 : (byte)24;
                alpha = (byte)Math.Clamp(Math.Abs(centered) * 1.2, 0, 160);
            }

            var premul = (byte)((lum * alpha + 127) / 255);
            var offset = i * 4;
            pixels[offset] = premul;
            pixels[offset + 1] = premul;
            pixels[offset + 2] = premul;
            pixels[offset + 3] = alpha;
        }

        bmp.WritePixels(new Int32Rect(0, 0, StageTileSize, StageTileSize), pixels, StageTileSize * 4, 0);
        bmp.Freeze();

        var brush = new ImageBrush(bmp)
        {
            TileMode = TileMode.Tile,
            Stretch = Stretch.None,
            Viewport = new Rect(0, 0, StageTileSize, StageTileSize),
            ViewportUnits = BrushMappingMode.Absolute,
            AlignmentX = AlignmentX.Left,
            AlignmentY = AlignmentY.Top,
        };
        RenderOptions.SetBitmapScalingMode(brush, BitmapScalingMode.NearestNeighbor);
        brush.Freeze();
        return brush;
    }

    private static ImageBrush CreateIconGrainBrush(bool lightInk)
    {
        var bmp = new WriteableBitmap(IconTileSize, IconTileSize, 96, 96, PixelFormats.Pbgra32, null);
        var pixels = new byte[IconTileSize * IconTileSize * 4];
        // 双采样三角分布银盐微粒，映射到 24×24 图标矢量坐标系内呈现细腻磨砂质感而不糊边
        uint state = lightInk ? 0x3C9A61B7u : 0x62E41F8Du;

        for (var i = 0; i < IconTileSize * IconTileSize; i++)
        {
            var r1 = NextByte(ref state);
            var r2 = NextByte(ref state);
            var centered = ((r1 + r2) >> 1) - 128; // -128..127

            byte lum;
            byte alpha;
            if (lightInk)
            {
                // 亮色纯图形上以极克制的暗微粒+亮微粒制造手工丝绒磨砂感
                lum = centered >= 0 ? (byte)255 : (byte)12;
                alpha = (byte)Math.Clamp(Math.Abs(centered) * (centered >= 0 ? 0.36 : 0.72), 0, 74);
            }
            else
            {
                // 深色纯图形上以极克制的柔银高光微粒制造 Apple 磨砂阳极质感
                lum = centered >= 0 ? (byte)246 : (byte)6;
                alpha = (byte)Math.Clamp(Math.Abs(centered) * (centered >= 0 ? 0.68 : 0.34), 0, 72);
            }

            var premul = (byte)((lum * alpha + 127) / 255);
            var offset = i * 4;
            pixels[offset] = premul;
            pixels[offset + 1] = premul;
            pixels[offset + 2] = premul;
            pixels[offset + 3] = alpha;
        }

        bmp.WritePixels(new Int32Rect(0, 0, IconTileSize, IconTileSize), pixels, IconTileSize * 4, 0);
        bmp.Freeze();

        var brush = new ImageBrush(bmp)
        {
            TileMode = TileMode.Tile,
            Stretch = Stretch.Fill,
            Viewport = new Rect(0, 0, 24, 24),
            ViewportUnits = BrushMappingMode.Absolute,
            AlignmentX = AlignmentX.Left,
            AlignmentY = AlignmentY.Top,
            Opacity = lightInk ? 0.14 : 0.12,
        };
        RenderOptions.SetBitmapScalingMode(brush, BitmapScalingMode.NearestNeighbor);
        brush.Freeze();
        return brush;
    }

    private static byte NextByte(ref uint x)
    {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        return (byte)(x & 0xFF);
    }
}
