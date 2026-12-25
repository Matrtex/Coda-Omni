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

    private static readonly CoverMaterialPair?[] DarkFallbackMaterialCache = new CoverMaterialPair?[1];
    private static readonly CoverMaterialPair?[] LightFallbackMaterialCache = new CoverMaterialPair?[1];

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

    /// 获取静态预缓存的克制中性占位 3D 材质对（杜绝加载前高饱和渐变底色闪屏，按深浅主题匹配低对比黑曜石/雾银质感）。
    public static CoverMaterialPair GetFallbackMaterialPair(int idx, bool isLight = false)
    {
        var cache = isLight ? LightFallbackMaterialCache : DarkFallbackMaterialCache;
        var existing = cache[0];
        if (existing.HasValue) return existing.Value;
        var created = CreateFrozenPair(BuildFallbackCoverBrush(idx, isLight));
        cache[0] = created;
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

    public static Brush BuildFallbackCoverBrush(int idx, bool isLight = false)
    {
        _ = idx;
        var c1 = isLight ? Color.FromRgb(0xEC, 0xEE, 0xF2) : Color.FromRgb(0x18, 0x1A, 0x20);
        var c2 = isLight ? Color.FromRgb(0xE1, 0xE4, 0xEA) : Color.FromRgb(0x12, 0x14, 0x1A);
        var grad = new LinearGradientBrush(c1, c2, 45);
        grad.Freeze();
        var borderBrush = new SolidColorBrush(isLight
            ? Color.FromArgb(0x16, 0x00, 0x00, 0x00)
            : Color.FromArgb(0x16, 0xFF, 0xFF, 0xFF));
        borderBrush.Freeze();
        var borderPen = new Pen(borderBrush, 1.5);
        borderPen.Freeze();
        var markColor = isLight
            ? Color.FromArgb(0x1C, 0x00, 0x00, 0x00)
            : Color.FromArgb(0x1A, 0xFF, 0xFF, 0xFF);
        var ringPen = new Pen(new SolidColorBrush(markColor), 2.5);
        ringPen.Freeze();
        var dotBrush = new SolidColorBrush(isLight
            ? Color.FromArgb(0x14, 0x00, 0x00, 0x00)
            : Color.FromArgb(0x12, 0xFF, 0xFF, 0xFF));
        dotBrush.Freeze();

        var inner = TextureSize - TexturePad * 2;
        var dv = new DrawingVisual();
        using (var dc = dv.RenderOpen())
        {
            var clip = IosSquircleGeometry.Create(inner, inner, 28.0);
            dc.PushTransform(new TranslateTransform(TexturePad, TexturePad));
            dc.PushClip(clip);
            dc.DrawRectangle(grad, borderPen, new Rect(0, 0, inner, inner));
            // 极克制微弱唱片轮廓，避免高饱和底色与粗白环在封面加载前抢镜闪现
            dc.DrawEllipse(null, ringPen, new Point(inner * 0.5, inner * 0.5), 44, 44);
            dc.DrawEllipse(dotBrush, null, new Point(inner * 0.5, inner * 0.5), 11, 11);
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
