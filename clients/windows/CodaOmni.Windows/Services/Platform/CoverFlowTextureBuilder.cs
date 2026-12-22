// Windows 原生 3D Cover Flow 抗锯齿贴图与网格构建器：缓存成对冻结 3D 材质（封面 + 倒影），彻底消除切换专辑时的 UI 线程卡顿。

using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Effects;
using System.Windows.Media.Imaging;
using System.Windows.Media.Media3D;

namespace CodaOmni.Windows.Services;

public readonly record struct CoverMaterialPair(Material CoverMaterial, Material ReflectionMaterial);

public static class CoverFlowTextureBuilder
{
    public const int TextureSize = 384;
    public const int TexturePad = 14;
    public const double QuadHalfExtent = 1.14;
    public const double VisibleBottomLocalY = -QuadHalfExtent + (QuadHalfExtent * 2.0 * TexturePad / TextureSize);
    public const double ReflectionHeight = 0.78;
    public const double ReflectionBottomLocalY = VisibleBottomLocalY - ReflectionHeight;
    public const double ReflectionVMax = 1.0 - (double)TexturePad / TextureSize;
    public const double ReflectionVMin = ReflectionVMax - ReflectionHeight / (QuadHalfExtent * 2.0);

    private static readonly Color[] FallbackPalette =
    [
        Color.FromRgb(0x3B, 0x67, 0xB2),
        Color.FromRgb(0x7A, 0x3E, 0x9D),
        Color.FromRgb(0xC8, 0x4B, 0x6F),
        Color.FromRgb(0x16, 0x8F, 0x9E),
        Color.FromRgb(0x2A, 0x8C, 0x68),
        Color.FromRgb(0xB8, 0x6B, 0x35),
    ];

    private static readonly CoverMaterialPair?[] FallbackMaterialCache = new CoverMaterialPair?[FallbackPalette.Length];

    private static readonly LinearGradientBrush SharedReflectionFadeMask = CreateReflectionFadeMask();
    private static readonly LinearGradientBrush SharedContactShadowBrush = CreateContactShadowBrush();
    private static readonly BlurEffect SharedReflectionBlur = CreateReflectionBlur();

    public static MeshGeometry3D CreateQuadMesh(
        double left,
        double bottom,
        double right,
        double top,
        bool flipV,
        double z = 0.0,
        double vMin = 0.0,
        double vMax = 1.0)
    {
        var mesh = new MeshGeometry3D
        {
            Positions = new Point3DCollection
            {
                new(left, bottom, z),
                new(right, bottom, z),
                new(right, top, z),
                new(left, top, z),
            },
            TextureCoordinates = flipV
                ? new PointCollection { new(0, vMin), new(1, vMin), new(1, vMax), new(0, vMax) }
                : new PointCollection { new(0, vMax), new(1, vMax), new(1, vMin), new(0, vMin) },
            TriangleIndices = new Int32Collection { 0, 1, 2, 0, 2, 3 },
        };
        mesh.Freeze();
        return mesh;
    }

    /// 一次性构建并冻结封面与倒影成对 3D 材质，供滑轨槽位零分配、零光栅化瞬时复用。
    public static CoverMaterialPair BuildMaterialPair(BitmapSource bmp)
    {
        var coverBrush = BuildRoundedCoverBrush(bmp);
        return CreateFrozenPair(coverBrush);
    }

    /// 获取静态预缓存的默认占位 3D 材质对（全生命周期仅渲染 6 次，切换专辑时零耗时）。
    public static CoverMaterialPair GetFallbackMaterialPair(int idx)
    {
        var slot = Math.Abs(idx) % FallbackPalette.Length;
        var existing = FallbackMaterialCache[slot];
        if (existing.HasValue) return existing.Value;
        var created = CreateFrozenPair(BuildFallbackCoverBrush(slot));
        FallbackMaterialCache[slot] = created;
        return created;
    }

    /// 预渲染带 14px 透明抗锯齿边距的 384×384 高精圆角贴图（零白边/黑边描边，GPU 双线性采样消除 3D 斜边锯齿）。
    public static Brush BuildRoundedCoverBrush(BitmapSource bmp)
    {
        var inner = TextureSize - TexturePad * 2;
        var dv = new DrawingVisual();
        RenderOptions.SetBitmapScalingMode(dv, BitmapScalingMode.HighQuality);
        RenderOptions.SetEdgeMode(dv, EdgeMode.Unspecified);
        using (var dc = dv.RenderOpen())
        {
            var clip = IosSquircleGeometry.Create(inner, inner, 28.0);
            dc.PushTransform(new TranslateTransform(TexturePad, TexturePad));
            dc.PushClip(clip);
            dc.DrawImage(bmp, new Rect(0, 0, inner, inner));
            dc.Pop();
            dc.Pop();
        }
        return RenderVisualToBrush(dv);
    }

    /// 预烘焙 90° 镜面玻璃台面倒影材质：融合轻度玻璃柔化模糊、指数菲涅尔渐隐与底边接触环境光遮蔽（运行期零 GPU 额外开销）。
    public static Brush BuildReflectionFadeBrush(Brush source)
    {
        var blurred = new DrawingVisual { Effect = SharedReflectionBlur };
        RenderOptions.SetBitmapScalingMode(blurred, BitmapScalingMode.HighQuality);
        using (var bdc = blurred.RenderOpen())
        {
            bdc.DrawRectangle(source, null, new Rect(0, 0, TextureSize, TextureSize));
        }

        var dv = new DrawingVisual();
        RenderOptions.SetBitmapScalingMode(dv, BitmapScalingMode.HighQuality);
        var blurredBrush = new VisualBrush(blurred) { Stretch = Stretch.Fill };
        using (var dc = dv.RenderOpen())
        {
            dc.PushOpacityMask(SharedReflectionFadeMask);
            dc.DrawRectangle(blurredBrush, null, new Rect(0, 0, TextureSize, TextureSize));
            dc.Pop();
            // 唱片底边与 90° 玻璃台面相接处的极细接触阴影（AO 锚定）
            var seamY = TextureSize - TexturePad;
            dc.DrawRectangle(SharedContactShadowBrush, null, new Rect(TexturePad + 10, seamY - 7, TextureSize - (TexturePad + 10) * 2, 7));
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
            var clip = IosSquircleGeometry.Create(inner, inner, 28.0);
            dc.PushTransform(new TranslateTransform(TexturePad, TexturePad));
            dc.PushClip(clip);
            dc.DrawRectangle(grad, null, new Rect(0, 0, inner, inner));
            var ringPen = new Pen(new SolidColorBrush(Color.FromArgb(0x44, 0xFF, 0xFF, 0xFF)), 5.5);
            ringPen.Freeze();
            dc.DrawEllipse(null, ringPen, new Point(inner * 0.5, inner * 0.5), 88, 88);
            var discBrush = new SolidColorBrush(Color.FromArgb(0x28, 0xFF, 0xFF, 0xFF));
            discBrush.Freeze();
            dc.DrawEllipse(discBrush, null, new Point(inner * 0.5, inner * 0.5), 40, 40);
            dc.Pop();
            dc.Pop();
        }
        return RenderVisualToBrush(dv);
    }

    private static CoverMaterialPair CreateFrozenPair(Brush coverBrush)
    {
        var coverMat = new DiffuseMaterial(coverBrush);
        coverMat.Freeze();
        var reflMat = new DiffuseMaterial(BuildReflectionFadeBrush(coverBrush));
        reflMat.Freeze();
        return new CoverMaterialPair(coverMat, reflMat);
    }

    private static BlurEffect CreateReflectionBlur()
    {
        var blur = new BlurEffect
        {
            Radius = 5.0,
            KernelType = KernelType.Gaussian,
            RenderingBias = RenderingBias.Quality,
        };
        blur.Freeze();
        return blur;
    }

    private static LinearGradientBrush CreateContactShadowBrush()
    {
        var brush = new LinearGradientBrush(
            new GradientStopCollection
            {
                new(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 0.0),
                new(Color.FromArgb(0x32, 0x00, 0x00, 0x00), 1.0),
            },
            new Point(0.5, 0),
            new Point(0.5, 1));
        brush.Freeze();
        return brush;
    }

    private static LinearGradientBrush CreateReflectionFadeMask()
    {
        var fadeMask = new LinearGradientBrush(
            new GradientStopCollection
            {
                new(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 0.00),
                new(Color.FromArgb(0x00, 0x00, 0x00, 0x00), 0.62),
                new(Color.FromArgb(0x08, 0x00, 0x00, 0x00), 0.71),
                new(Color.FromArgb(0x18, 0x00, 0x00, 0x00), 0.80),
                new(Color.FromArgb(0x32, 0x00, 0x00, 0x00), 0.89),
                new(Color.FromArgb(0x48, 0x00, 0x00, 0x00), 0.95),
                new(Color.FromArgb(0x52, 0x00, 0x00, 0x00), 0.964),
                new(Color.FromArgb(0x52, 0x00, 0x00, 0x00), 1.00),
            },
            new Point(0.5, 0),
            new Point(0.5, 1));
        fadeMask.Freeze();
        return fadeMask;
    }

    private static Brush RenderVisualToBrush(DrawingVisual dv)
    {
        var rtb = new RenderTargetBitmap(TextureSize, TextureSize, 96, 96, PixelFormats.Pbgra32);
        rtb.Render(dv);
        rtb.Freeze();
        var ib = new ImageBrush(rtb) { Stretch = Stretch.Fill };
        RenderOptions.SetBitmapScalingMode(ib, BitmapScalingMode.HighQuality);
        RenderOptions.SetCachingHint(ib, CachingHint.Cache);
        ib.Freeze();
        return ib;
    }
}
