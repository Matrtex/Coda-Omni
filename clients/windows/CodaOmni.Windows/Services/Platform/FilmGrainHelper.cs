// 正在播放舞台细微电影胶片颗粒噪点画刷生成器：一次生成并冻结无缝平铺纹理，增强朦胧光幕质感并消除色带。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CodaOmni.Windows.Services;

public static class FilmGrainHelper
{
    private const int TileSize = 256;

    /// 适用于深色/常规彩色朦胧背景的细腻微颗粒平铺画刷。
    public static ImageBrush SubtleGrainBrush { get; } = CreateGrainBrush(darkMode: true);

    /// 适用于极亮浅色封面背景的细腻微颗粒平铺画刷。
    public static ImageBrush LightBackdropGrainBrush { get; } = CreateGrainBrush(darkMode: false);

    private static ImageBrush CreateGrainBrush(bool darkMode)
    {
        var bmp = new WriteableBitmap(TileSize, TileSize, 96, 96, PixelFormats.Pbgra32, null);
        var pixels = new byte[TileSize * TileSize * 4];
        // 确定性 XorShift32 伪随机源，双采样三角分布模拟自然光学银盐微颗粒
        uint state = darkMode ? 0x5A17C93Du : 0x7E4B219Fu;

        for (var i = 0; i < TileSize * TileSize; i++)
        {
            var r1 = NextByte(ref state);
            var r2 = NextByte(ref state);
            var sample = (r1 + r2) >> 1; // 0..255，自然向中间值聚拢

            byte lum;
            byte alpha;
            if (darkMode)
            {
                // 细腻柔和的银盐微粒（略微可见的高级朦胧颗粒感，暗部不泛白发灰）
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

            // Pbgra32 预乘 Alpha
            var premul = (byte)((lum * alpha + 127) / 255);
            var offset = i * 4;
            pixels[offset] = premul;
            pixels[offset + 1] = premul;
            pixels[offset + 2] = premul;
            pixels[offset + 3] = alpha;
        }

        bmp.WritePixels(new Int32Rect(0, 0, TileSize, TileSize), pixels, TileSize * 4, 0);
        bmp.Freeze();

        var brush = new ImageBrush(bmp)
        {
            TileMode = TileMode.Tile,
            Stretch = Stretch.None,
            Viewport = new Rect(0, 0, TileSize, TileSize),
            ViewportUnits = BrushMappingMode.Absolute,
            AlignmentX = AlignmentX.Left,
            AlignmentY = AlignmentY.Top,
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
