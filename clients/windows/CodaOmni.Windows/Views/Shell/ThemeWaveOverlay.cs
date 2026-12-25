// Windows 双缓冲零闪屏 GPU 液态玻璃主题波纹容器：锁帧切换新旧主题后以 144Hz 着色器驱动不规则玻璃折射波扩散。

using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Media.Media3D;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public sealed class ThemeWaveOverlay : Grid
{
    // 参考 iOS 流体弹簧曲线时长，兼具轻快响应与丝滑液态尾韵
    private const double DurationMs = 780.0;
    private const double LensWidthPx = 108.0;
    private const double BendStrengthPx = 64.0;
    private const double AberrationPx = 13.0;
    private const double SwellPx = 56.0;

    private readonly Image _surface;
    private readonly Stopwatch _clock = new();

    private ThemeWaveEffect? _effect;
    private Point _origin;
    private double _maxRadius;
    private double _width;
    private double _height;
    private bool _toLight;
    private bool _running;
    private bool _hasOverlayFrame;

    public bool IsActive => _running || _hasOverlayFrame;

    /// 当主题过渡覆盖层真正收起时通知宿主恢复被冻结的后台动画。
    public event Action? WaveStopped;

    public ThemeWaveOverlay()
    {
        IsHitTestVisible = false;
        Visibility = Visibility.Collapsed;
        _surface = new Image
        {
            Stretch = Stretch.Fill,
            SnapsToDevicePixels = true,
            IsHitTestVisible = false
        };
        RenderOptions.SetBitmapScalingMode(_surface, BitmapScalingMode.HighQuality);
        Children.Add(_surface);
    }

    /// 阶段 1：点击瞬间立即以旧主题不透明快照覆盖整窗，确保后台切换主题时 0 闪屏、0 提前变色。
    public void FreezeOldFrame(BitmapSource oldSnapshot, double width, double height, double cornerRadius)
    {
        DetachRendering();
        _clock.Reset();
        _width = Math.Max(1.0, width);
        _height = Math.Max(1.0, height);
        ApplyRoundedClip(_width, _height, cornerRadius);
        _surface.Effect = null;
        _surface.Source = oldSnapshot;
        Visibility = Visibility.Visible;
        _hasOverlayFrame = true;
    }

    /// 阶段 2：新旧两张完整纹理均已就绪后启动纯 ps_2_0 GPU/合成全兼容不规则液态玻璃折射波动画。
    public void LaunchShaderWave(
        Point origin,
        BitmapSource oldSnapshot,
        BitmapSource newSnapshot,
        bool toLight,
        double width,
        double height,
        double cornerRadius)
    {
        DetachRendering();
        _origin = origin;
        _toLight = toLight;
        _width = Math.Max(1.0, width);
        _height = Math.Max(1.0, height);
        _maxRadius = ComputeMaxRadius(origin, _width, _height);
        ApplyRoundedClip(_width, _height, cornerRadius);

        var oldBrush = new ImageBrush(oldSnapshot) { Stretch = Stretch.Fill };
        oldBrush.Freeze();

        _effect = new ThemeWaveEffect
        {
            OldInput = oldBrush,
            Params0 = new Point4D(_width, _height, origin.X, origin.Y),
            Params1 = new Point4D(1.0 / _width, 1.0 / _height, 1.0, 0.72),
            Params2 = new Point4D(1.0 / LensWidthPx, BendStrengthPx * 2.85, AberrationPx, 0.58),
            Params3 = ComputePhaseVector(0.0),
            Params4 = ComputeTintAndActive(toLight, fade: 1.0, active: 0.0)
        };

        _surface.Source = newSnapshot;
        _surface.Effect = _effect;
        Visibility = Visibility.Visible;
        _hasOverlayFrame = true;
        _running = true;
        _clock.Restart();
        CompositionTarget.Rendering += OnRenderingFrame;
    }

    public void RenderStaticPreviewFrame(
        Point origin,
        BitmapSource oldSnapshot,
        BitmapSource newSnapshot,
        bool toLight,
        double width,
        double height,
        double cornerRadius,
        double progress)
    {
        StopWave();
        _origin = origin;
        _toLight = toLight;
        _width = Math.Max(1.0, width);
        _height = Math.Max(1.0, height);
        _maxRadius = ComputeMaxRadius(origin, _width, _height);
        ApplyRoundedClip(_width, _height, cornerRadius);

        var oldBrush = new ImageBrush(oldSnapshot) { Stretch = Stretch.Fill };
        oldBrush.Freeze();

        var k = Math.Clamp(progress, 0.02, 0.96);
        var ease = 1.0 - Math.Pow(1.0 - k, 2.45);
        var radius = Math.Max(2.0, ease * _maxRadius);
        var fade = Math.Pow(1.0 - k, 0.62) * Math.Min(1.0, k * 14.0 + 0.35);

        _effect = new ThemeWaveEffect
        {
            OldInput = oldBrush,
            Params0 = new Point4D(_width, _height, origin.X, origin.Y),
            Params1 = new Point4D(1.0 / _width, 1.0 / _height, radius, fade * 0.72),
            Params2 = new Point4D(1.0 / LensWidthPx, BendStrengthPx * 2.85 * fade, AberrationPx * fade, 0.58 * fade),
            Params3 = ComputePhaseVector(k * 1.45),
            Params4 = ComputeTintAndActive(toLight, fade, active: 1.0)
        };
        _surface.Source = newSnapshot;
        _surface.Effect = _effect;
        Visibility = Visibility.Visible;
    }

    public void StopWave(bool notifyStopped = true)
    {
        DetachRendering();
        _clock.Reset();
        _effect = null;
        _surface.Effect = null;
        _surface.Source = null;
        Visibility = Visibility.Collapsed;
        var hadFrame = _hasOverlayFrame;
        _hasOverlayFrame = false;
        if (notifyStopped && hadFrame)
        {
            WaveStopped?.Invoke();
        }
    }

    private void DetachRendering()
    {
        if (_running)
        {
            CompositionTarget.Rendering -= OnRenderingFrame;
            _running = false;
        }
    }

    private void OnRenderingFrame(object? sender, EventArgs e)
    {
        if (!_running || _effect is null) return;
        var elapsedMs = _clock.Elapsed.TotalMilliseconds;
        var k = Math.Clamp(elapsedMs / DurationMs, 0.0, 1.0);
        if (k >= 1.0)
        {
            StopWave();
            return;
        }
        var ease = 1.0 - Math.Pow(1.0 - k, 2.45);
        var radius = Math.Max(2.0, ease * _maxRadius);
        var fade = Math.Pow(1.0 - k, 0.62) * Math.Min(1.0, k * 14.0 + 0.35);
        _effect.Params1 = new Point4D(1.0 / _width, 1.0 / _height, radius, fade * 0.72);
        _effect.Params2 = new Point4D(1.0 / LensWidthPx, BendStrengthPx * 2.85 * fade, AberrationPx * fade, 0.58 * fade);
        _effect.Params3 = ComputePhaseVector(elapsedMs / 1000.0);
        _effect.Params4 = ComputeTintAndActive(_toLight, fade, active: 1.0);
    }

    private static Point4D ComputePhaseVector(double tSec)
    {
        var a2 = tSec * 2.8 + 0.55;
        var a3 = tSec * 3.6 + 1.65;
        return new Point4D(
            0.56 * SwellPx * Math.Cos(a2),
            0.56 * SwellPx * Math.Sin(a2),
            0.44 * SwellPx * Math.Cos(a3),
            -0.44 * SwellPx * Math.Sin(a3)
        );
    }

    private static Point4D ComputeTintAndActive(bool toLight, double fade, double active) =>
        toLight
            ? new Point4D(0.42 * fade, 0.80 * fade, 1.00 * fade, active)
            : new Point4D(0.92 * fade, 0.42 * fade, 0.78 * fade, active);

    private void ApplyRoundedClip(double width, double height, double cornerRadius)
    {
        if (cornerRadius > 0.1)
        {
            Clip = IosSquircleGeometry.Create(width, height, cornerRadius);
        }
        else
        {
            Clip = null;
        }
    }

    private static double ComputeMaxRadius(Point o, double w, double h)
    {
        var d1 = Hypot(o.X, o.Y);
        var d2 = Hypot(w - o.X, o.Y);
        var d3 = Hypot(o.X, h - o.Y);
        var d4 = Hypot(w - o.X, h - o.Y);
        return Math.Max(Math.Max(d1, d2), Math.Max(d3, d4)) + 160.0;
    }

    private static double Hypot(double x, double y) => Math.Sqrt(x * x + y * y);
}
