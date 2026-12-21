// Windows 原生 3D Cover Flow 抗锯齿贴图与网格构建器：采用 18px 透明抗锯齿边距彻底消除斜边锯齿与白/黑边。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Media3D;

namespace CodaOmni.Windows.Services;

public static class CoverFlowTextureBuilder
{
    public const int TextureSize = 512;
    public const int TexturePad = 18;

    private static readonly Color[] FallbackPalette =
    [
        Color.FromRgb(0x3B, 0x67, 0xB2),
        Color.FromRgb(0x7A, 0x3E, 0x9D),
        Color.FromRgb(0xC8, 0x4B, 0x6F),
        Color.FromRgb(0x16, 0x8F, 0x9E),
        Color.FromRgb(0x2A, 0x8C, 0x68),
        Color.FromRgb(0xB8, 0x6B, 0x35),
    ];

    public static MeshGeometry3D CreateQuadMesh(double left, double bottom, double right, double top, bool flipV)
    {
        var mesh = new MeshGeometry3D
        {
            Positions = new Point3DCollection
            {
                new(left, bottom, 0),
                new(right, bottom, 0),
                new(right, top, 0),
                new(left, top, 0),
            },
            TextureCoordinates = flipV
                ? new PointCollection { new(0, 0), new(1, 0), new(1, 1), new(0, 1) }
                : new PointCollection { new(0, 1), new(1, 1), new(1, 0), new(0, 0) },
            TriangleIndices = new Int32Collection { 0, 1, 2, 0, 2, 3 },
        };
        mesh.Freeze();
        return mesh;
    }

    /// 预渲染带 18px 透明抗锯齿边距的 512×512 高精圆角贴图（零白边/黑边描边，GPU 双线性采样彻底消除 3D 斜边锯齿）。
    public static Brush BuildRoundedCoverBrush(BitmapSource bmp)
    {
        var inner = TextureSize - TexturePad * 2;
        var dv = new DrawingVisual();
        RenderOptions.SetBitmapScalingMode(dv, BitmapScalingMode.Fant);
        RenderOptions.SetEdgeMode(dv, EdgeMode.Unspecified);
        using (var dc = dv.RenderOpen())
        {
            var clip = IosSquircleGeometry.Create(inner, inner, 36.0);
            dc.PushTransform(new TranslateTransform(TexturePad, TexturePad));
            dc.PushClip(clip);
            dc.DrawImage(bmp, new Rect(0, 0, inner, inner));
            dc.Pop();
            dc.Pop();
        }
        return RenderVisualToBrush(dv);
    }

    public static Brush BuildReflectionFadeBrush(Brush source)
    {
        var dv = new DrawingVisual();
        RenderOptions.SetBitmapScalingMode(dv, BitmapScalingMode.Fant);
        var fadeMask = new LinearGradientBrush(
            new GradientStopCollection
            {
                new(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 0.00),
                new(Color.FromArgb(0x0E, 0x00, 0x00, 0x00), 0.42),
                new(Color.FromArgb(0x52, 0x00, 0x00, 0x00), 0.96),
                new(Color.FromArgb(0x58, 0x00, 0x00, 0x00), 1.00),
            },
            new Point(0.5, 0),
            new Point(0.5, 1));
        fadeMask.Freeze();
        using (var dc = dv.RenderOpen())
        {
            dc.PushOpacityMask(fadeMask);
            dc.DrawRectangle(source, null, new Rect(0, 0, TextureSize, TextureSize));
            dc.Pop();
        }
        return RenderVisualToBrush(dv);
    }

    public static Brush BuildFallbackCoverBrush(int idx)
    {
        var c1 = FallbackPalette[Math.Abs(idx) % FallbackPalette.Length];
        var c2 = FallbackPalette[(Math.Abs(idx) + 2) % FallbackPalette.Length];
        var grad = new LinearGradientBrush(c1, c2, 45);
        grad.Freeze();
        var inner = TextureSize - TexturePad * 2;
        var dv = new DrawingVisual();
        using (var dc = dv.RenderOpen())
        {
            var clip = IosSquircleGeometry.Create(inner, inner, 36.0);
            dc.PushTransform(new TranslateTransform(TexturePad, TexturePad));
            dc.PushClip(clip);
            dc.DrawRectangle(grad, null, new Rect(0, 0, inner, inner));
            var ringPen = new Pen(new SolidColorBrush(Color.FromArgb(0x44, 0xFF, 0xFF, 0xFF)), 7);
            ringPen.Freeze();
            dc.DrawEllipse(null, ringPen, new Point(inner * 0.5, inner * 0.5), 116, 116);
            var discBrush = new SolidColorBrush(Color.FromArgb(0x28, 0xFF, 0xFF, 0xFF));
            discBrush.Freeze();
            dc.DrawEllipse(discBrush, null, new Point(inner * 0.5, inner * 0.5), 54, 54);
            dc.Pop();
            dc.Pop();
        }
        return RenderVisualToBrush(dv);
    }

    private static Brush RenderVisualToBrush(DrawingVisual dv)
    {
        var rtb = new RenderTargetBitmap(TextureSize, TextureSize, 96, 96, PixelFormats.Pbgra32);
        rtb.Render(dv);
        rtb.Freeze();
        var ib = new ImageBrush(rtb) { Stretch = Stretch.Fill };
        RenderOptions.SetBitmapScalingMode(ib, BitmapScalingMode.Fant);
        RenderOptions.SetCachingHint(ib, CachingHint.Cache);
        ib.Freeze();
        return ib;
    }
}
