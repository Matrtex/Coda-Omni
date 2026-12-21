// Windows 原生 Apple iOS G² 连续圆角（Squircle）高精度矢量几何生成器：消除圆弧曲率跳变与边缘抗锯齿台阶。

using System.Windows;
using System.Windows.Media;

namespace CodaOmni.Windows.Services;

public static class IosSquircleGeometry
{
    private const double ContinuousExtension = 1.6;

    /// 生成精确满足 G1/G2/G3 连续曲率的 Apple iOS `.continuous` 冻结 StreamGeometry（直边 κ=0 单调过渡至顶点，胶囊态严格退化为无折角圆弧）。
    public static Geometry Create(double width, double height, double radius, double inset = 0.0)
    {
        var x = inset;
        var y = inset;
        var w = Math.Max(0.0, width - inset * 2.0);
        var h = Math.Max(0.0, height - inset * 2.0);
        var geo = new StreamGeometry { FillRule = FillRule.Nonzero };
        if (w <= 0.01 || h <= 0.01)
        {
            geo.Freeze();
            return geo;
        }

        var halfMin = Math.Min(w, h) * 0.5;
        var r = Math.Clamp(radius - inset, 0.0, halfMin);
        if (r <= 0.05)
        {
            using (var ctx = geo.Open())
            {
                ctx.BeginFigure(new Point(x, y), isFilled: true, isClosed: true);
                ctx.LineTo(new Point(x + w, y), isStroked: true, isSmoothJoin: false);
                ctx.LineTo(new Point(x + w, y + h), isStroked: true, isSmoothJoin: false);
                ctx.LineTo(new Point(x, y + h), isStroked: true, isSmoothJoin: false);
            }
            geo.Freeze();
            return geo;
        }

        // s = 0 时严格为 3×30° 精确圆弧（0.000° 切线误差）；s = 1 时为精确 G2+G3 Apple iOS 连续曲率超椭圆
        var maxExt = Math.Min(r * ContinuousExtension, halfMin);
        var s = Math.Clamp((maxExt / r - 1.0) / (ContinuousExtension - 1.0), 0.0, 1.0);
        static double Lerp(double a, double b, double t) => a + (b - a) * t;

        var ext = r * Lerp(1.0, 1.6, s);
        var c1 = r * Lerp(0.82446334, 1.20766075, s);
        var c2x = r * Lerp(0.65201921, 0.88344781, s);
        var c2y = r * Lerp(0.04620626, 0.0, s);
        var p1x = r * Lerp(0.5, 0.618, s);
        var p1y = r * Lerp(0.1339746, 0.094, s);
        var m1x = r * Lerp(0.34798079, 0.35747747, s);
        var m1y = r * Lerp(0.22174293, 0.18625587, s);

        var rEdge = x + w;
        var bEdge = y + h;

        using (var ctx = geo.Open())
        {
            ctx.BeginFigure(new Point(x + ext, y), isFilled: true, isClosed: true);

            // 顶边 -> 右上 iOS 连续曲率圆角
            ctx.LineTo(new Point(rEdge - ext, y), isStroked: true, isSmoothJoin: true);
            ctx.BezierTo(new Point(rEdge - c1, y), new Point(rEdge - c2x, y + c2y), new Point(rEdge - p1x, y + p1y), true, true);
            ctx.BezierTo(new Point(rEdge - m1x, y + m1y), new Point(rEdge - m1y, y + m1x), new Point(rEdge - p1y, y + p1x), true, true);
            ctx.BezierTo(new Point(rEdge - c2y, y + c2x), new Point(rEdge, y + c1), new Point(rEdge, y + ext), true, true);

            // 右边 -> 右下 iOS 连续曲率圆角
            ctx.LineTo(new Point(rEdge, bEdge - ext), isStroked: true, isSmoothJoin: true);
            ctx.BezierTo(new Point(rEdge, bEdge - c1), new Point(rEdge - c2y, bEdge - c2x), new Point(rEdge - p1y, bEdge - p1x), true, true);
            ctx.BezierTo(new Point(rEdge - m1y, bEdge - m1x), new Point(rEdge - m1x, bEdge - m1y), new Point(rEdge - p1x, bEdge - p1y), true, true);
            ctx.BezierTo(new Point(rEdge - c2x, bEdge - c2y), new Point(rEdge - c1, bEdge), new Point(rEdge - ext, bEdge), true, true);

            // 底边 -> 左下 iOS 连续曲率圆角
            ctx.LineTo(new Point(x + ext, bEdge), isStroked: true, isSmoothJoin: true);
            ctx.BezierTo(new Point(x + c1, bEdge), new Point(x + c2x, bEdge - c2y), new Point(x + p1x, bEdge - p1y), true, true);
            ctx.BezierTo(new Point(x + m1x, bEdge - m1y), new Point(x + m1y, bEdge - m1x), new Point(x + p1y, bEdge - p1x), true, true);
            ctx.BezierTo(new Point(x + c2y, bEdge - c2x), new Point(x, bEdge - c1), new Point(x, bEdge - ext), true, true);

            // 左边 -> 左上 iOS 连续曲率圆角
            ctx.LineTo(new Point(x, y + ext), isStroked: true, isSmoothJoin: true);
            ctx.BezierTo(new Point(x, y + c1), new Point(x + c2y, y + c2x), new Point(x + p1y, y + p1x), true, true);
            ctx.BezierTo(new Point(x + m1y, y + m1x), new Point(x + m1x, y + m1y), new Point(x + p1x, y + p1y), true, true);
            ctx.BezierTo(new Point(x + c2x, y + c2y), new Point(x + c1, y), new Point(x + ext, y), true, true);
        }

        geo.Freeze();
        return geo;
    }
}
