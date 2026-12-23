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

    /// 适用于主窗口与侧栏深色单色画布的暗房海报银盐颗粒画刷（校准至 8-bit 可清晰感知的 4~7/255 细腻肌理）。
    public static ImageBrush PosterDarkGrainBrush { get; } = CreatePosterCanvasGrainBrush(darkMode: true);

    /// 适用于主窗口与侧栏浅色单色画布的美术棉纸微纤维颗粒画刷（校准至温润印刷海报纸感）。
    public static ImageBrush PosterLightPaperGrainBrush { get; } = CreatePosterCanvasGrainBrush(darkMode: false);

    /// 深色暗房黑白柔光暗角罩层：极克制顶左银灰漫反射光 + 边缘暗角，为胶片颗粒提供真实明暗衬托。
    public static Brush PosterDarkToneBrush { get; } = CreatePosterToneBrush(darkMode: true);

    /// 浅色美术纸柔光暗角罩层：微温纸面高光 + 极淡页缘收束。
    public static Brush PosterLightToneBrush { get; } = CreatePosterToneBrush(darkMode: false);

    /// 统一刷新工作区或侧栏的海报暗房颗粒与黑白柔光暗角（克制甜点区间：轻柔可辨、绝不喧宾夺主）。
    public static void ApplyPosterCanvas(Shape? grainLayer, Shape? toneLayer, bool isLight, bool isSidebar = false)
    {
        if (grainLayer is not null)
        {
            grainLayer.Fill = isLight ? PosterLightPaperGrainBrush : PosterDarkGrainBrush;
            grainLayer.Opacity = isLight
                ? (isSidebar ? 0.26 : 0.34)
                : (isSidebar ? 0.28 : 0.36);
        }
        if (toneLayer is not null)
        {
            toneLayer.Fill = isLight ? PosterLightToneBrush : PosterDarkToneBrush;
            toneLayer.Opacity = isSidebar ? 0.24 : 0.38;
        }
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

    private static ImageBrush CreatePosterCanvasGrainBrush(bool darkMode)
    {
        var bmp = new WriteableBitmap(StageTileSize, StageTileSize, 96, 96, PixelFormats.Pbgra32, null);
        var pixels = new byte[StageTileSize * StageTileSize * 4];
        uint state = darkMode ? 0x9B43E71Du : 0x4C81A53Bu;

        // 3 次均匀采样近似高斯银盐颗粒分布，微带极轻胶片暖银色温，8-bit 输出稳定落入 4~7/255 细腻肌理区
        for (var i = 0; i < StageTileSize * StageTileSize; i++)
        {
            var r1 = NextByte(ref state);
            var r2 = NextByte(ref state);
            var r3 = NextByte(ref state);
            var centered = ((r1 + r2 + r3) / 3) - 128; // -128..127，高斯集中分布避免生硬电子雪花
            var mag = Math.Abs(centered);

            byte r, g, b, alpha;
            if (darkMode)
            {
                if (centered >= 0)
                {
                    // 极淡暖银高光微粒（黑胶哑光封套质感）
                    r = 238; g = 236; b = 232;
                    alpha = (byte)Math.Clamp(mag * 0.24, 0, 22);
                }
                else
                {
                    // 深炭暗粒增强层次
                    r = 6; g = 7; b = 9;
                    alpha = (byte)Math.Clamp(mag * 0.30, 0, 28);
                }
            }
            else
            {
                if (centered < 0)
                {
                    // 美术棉纸温灰纤维微粒
                    r = 58; g = 56; b = 52;
                    alpha = (byte)Math.Clamp(mag * 0.22, 0, 20);
                }
                else
                {
                    r = 255; g = 255; b = 255;
                    alpha = (byte)Math.Clamp(mag * 0.28, 0, 26);
                }
            }

            var offset = i * 4;
            pixels[offset] = (byte)((b * alpha + 127) / 255);
            pixels[offset + 1] = (byte)((g * alpha + 127) / 255);
            pixels[offset + 2] = (byte)((r * alpha + 127) / 255);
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

    private static Brush CreatePosterToneBrush(bool darkMode)
    {
        var group = new DrawingGroup();
        if (darkMode)
        {
            // 顶左柔和银白棚拍主光 + 四周极轻暗房暗角（纯黑白单色，绝不引入杂色）
            var studioGlow = new RadialGradientBrush
            {
                Center = new Point(0.24, 0.14),
                GradientOrigin = new Point(0.24, 0.14),
                RadiusX = 0.78,
                RadiusY = 0.68,
            };
            studioGlow.GradientStops.Add(new GradientStop(Color.FromArgb(0x16, 0xF5, 0xF3, 0xEE), 0.0));
            studioGlow.GradientStops.Add(new GradientStop(Color.FromArgb(0x07, 0xE8, 0xE9, 0xEE), 0.45));
            studioGlow.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 1.0));
            studioGlow.Freeze();

            var vignette = new RadialGradientBrush
            {
                Center = new Point(0.50, 0.46),
                GradientOrigin = new Point(0.50, 0.46),
                RadiusX = 0.86,
                RadiusY = 0.86,
            };
            vignette.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 0.56));
            vignette.GradientStops.Add(new GradientStop(Color.FromArgb(0x28, 0x03, 0x04, 0x06), 1.0));
            vignette.Freeze();

            group.Children.Add(new GeometryDrawing(studioGlow, null, new RectangleGeometry(new Rect(0, 0, 1, 1))));
            group.Children.Add(new GeometryDrawing(vignette, null, new RectangleGeometry(new Rect(0, 0, 1, 1))));
        }
        else
        {
            var paperHighlight = new RadialGradientBrush
            {
                Center = new Point(0.26, 0.15),
                GradientOrigin = new Point(0.26, 0.15),
                RadiusX = 0.80,
                RadiusY = 0.72,
            };
            paperHighlight.GradientStops.Add(new GradientStop(Color.FromArgb(0x46, 0xFF, 0xFF, 0xFF), 0.0));
            paperHighlight.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0xFF, 0xFF, 0xFF), 1.0));
            paperHighlight.Freeze();

            var edgeShade = new RadialGradientBrush
            {
                Center = new Point(0.50, 0.48),
                GradientOrigin = new Point(0.50, 0.48),
                RadiusX = 0.88,
                RadiusY = 0.88,
            };
            edgeShade.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0x16, 0x1A, 0x24), 0.60));
            edgeShade.GradientStops.Add(new GradientStop(Color.FromArgb(0x10, 0x16, 0x18, 0x20), 1.0));
            edgeShade.Freeze();

            group.Children.Add(new GeometryDrawing(paperHighlight, null, new RectangleGeometry(new Rect(0, 0, 1, 1))));
            group.Children.Add(new GeometryDrawing(edgeShade, null, new RectangleGeometry(new Rect(0, 0, 1, 1))));
        }
        group.Freeze();
        var brush = new DrawingBrush(group)
        {
            Stretch = Stretch.Fill,
            Viewport = new Rect(0, 0, 1, 1),
            ViewportUnits = BrushMappingMode.RelativeToBoundingBox,
        };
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
