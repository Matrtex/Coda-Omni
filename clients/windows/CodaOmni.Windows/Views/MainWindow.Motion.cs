// Windows 主窗口动效与手势调度部分类：GPU 离屏纹理缓存 120fps 正在播放展开/收起、顶部抓手随鼠标下拉缩小与最大化拖拽还原。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views;

public partial class MainWindow
{
    private static readonly BitmapCache StageMotionCache = new()
    {
        RenderAtScale = 1.0,
        EnableClearType = true,
        SnapsToDevicePixels = false
    };

    private bool _pendingBrowseMaxDrag;
    private Point _browseDragStart;
    private int _stageAnimGen;

    private static DoubleAnimation CreateSmoothAnim(double? from, double to, int ms, IEasingFunction easing)
    {
        var anim = from.HasValue
            ? new DoubleAnimation(from.Value, to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = easing }
            : new DoubleAnimation(to, TimeSpan.FromMilliseconds(ms)) { EasingFunction = easing };
        Timeline.SetDesiredFrameRate(anim, 120);
        return anim;
    }

    private void OnTitleBarMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        if (e.ClickCount == 2)
        {
            ToggleMaximizeRestore();
            return;
        }
        if (WindowState == WindowState.Maximized)
        {
            _pendingBrowseMaxDrag = true;
            _browseDragStart = e.GetPosition(this);
            BrowseTitleDragBar.CaptureMouse();
            return;
        }
        try { DragMove(); } catch { }
    }

    private void OnTitleBarMouseMove(object sender, MouseEventArgs e)
    {
        if (!_pendingBrowseMaxDrag || e.LeftButton != MouseButtonState.Pressed) return;
        var pos = e.GetPosition(this);
        if ((pos - _browseDragStart).Length < 6.0) return;

        _pendingBrowseMaxDrag = false;
        if (BrowseTitleDragBar.IsMouseCaptured) BrowseTitleDragBar.ReleaseMouseCapture();

        var ratioX = Math.Clamp(pos.X / Math.Max(1.0, ActualWidth), 0.12, 0.88);
        var screenPos = PointToScreen(pos);
        var dpi = VisualTreeHelper.GetDpi(this);
        var targetWidth = RestoreBounds.Width > 200 ? RestoreBounds.Width : 1300.0;
        WindowState = WindowState.Normal;
        Left = screenPos.X / dpi.DpiScaleX - targetWidth * ratioX;
        Top = Math.Max(0, screenPos.Y / dpi.DpiScaleY - 22.0);
        try { DragMove(); } catch { }
    }

    private void OnTitleBarMouseUp(object sender, MouseEventArgs e)
    {
        _pendingBrowseMaxDrag = false;
        if (BrowseTitleDragBar.IsMouseCaptured) BrowseTitleDragBar.ReleaseMouseCapture();
    }

    private void OnTitleBarLostCapture(object sender, MouseEventArgs e) => _pendingBrowseMaxDrag = false;

    private void OnNowPlayingInteractiveDrag(double dy)
    {
        if (!_nowPlayingShown) return;
        if (NowPlayingMotionHost.CacheMode is null) NowPlayingMotionHost.CacheMode = StageMotionCache;
        NowPlayingMotionHost.BeginAnimation(OpacityProperty, null);
        NowPlayingScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        NowPlayingScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        NowPlayingTranslate.BeginAnimation(TranslateTransform.YProperty, null);

        var ratio = Math.Clamp(dy / 420.0, 0.0, 1.0);
        var scale = 1.0 - ratio * 0.14;
        NowPlayingTranslate.Y = dy * 0.78;
        NowPlayingScale.ScaleX = scale;
        NowPlayingScale.ScaleY = scale;
        NowPlayingMotionHost.Opacity = 1.0 - ratio * 0.24;

        var w = NowPlayingMotionHost.ActualWidth;
        var h = NowPlayingMotionHost.ActualHeight;
        if (w > 10 && h > 10)
        {
            var r = Math.Min(24.0, ratio * 38.0);
            NowPlayingMotionHost.Clip = r > 0.5 ? IosSquircleGeometry.Create(w, h, r) : null;
        }

        FloatingBarMotionHost.Visibility = Visibility.Visible;
        FloatingBarMotionHost.Opacity = Math.Clamp(dy / 160.0, 0.0, 1.0);
        FloatingBarTranslate.Y = Math.Max(0.0, 20.0 * (1.0 - Math.Clamp(dy / 140.0, 0.0, 1.0)));
    }

    private void OnNowPlayingInteractiveDragEnded(bool shouldDismiss)
    {
        if (!_nowPlayingShown) return;
        if (shouldDismiss)
        {
            _vm.CloseNowPlaying();
            return;
        }

        var gen = ++_stageAnimGen;
        NowPlayingMotionHost.CacheMode = StageMotionCache;
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.22 };
        var fadeEase = new CubicEase { EasingMode = EasingMode.EaseOut };
        var animY = CreateSmoothAnim(null, 0.0, 300, spring);
        animY.Completed += (_, _) =>
        {
            if (_stageAnimGen == gen && _nowPlayingShown)
            {
                NowPlayingMotionHost.CacheMode = null;
                NowPlayingMotionHost.Clip = null;
                FloatingBarMotionHost.Visibility = Visibility.Collapsed;
            }
        };
        NowPlayingTranslate.BeginAnimation(TranslateTransform.YProperty, animY);
        NowPlayingScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateSmoothAnim(null, 1.0, 300, spring));
        NowPlayingScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateSmoothAnim(null, 1.0, 300, spring));
        NowPlayingMotionHost.BeginAnimation(OpacityProperty, CreateSmoothAnim(null, 1.0, 200, fadeEase));
        FloatingBarMotionHost.BeginAnimation(OpacityProperty, CreateSmoothAnim(null, 0.0, 180, fadeEase));
    }

    private void SyncNowPlayingStageTransition(bool open, bool instant)
    {
        if (open == _nowPlayingShown && !instant) return;
        _nowPlayingShown = open;
        var gen = ++_stageAnimGen;
        if (open) PlayQueueDrawerHost.Close(instant: true);

        if (instant)
        {
            NowPlayingMotionHost.CacheMode = null;
            NowPlayingMotionHost.BeginAnimation(OpacityProperty, null);
            NowPlayingScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            NowPlayingScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            NowPlayingTranslate.BeginAnimation(TranslateTransform.YProperty, null);
            NowPlayingMotionHost.Clip = null;
            NowPlayingMotionHost.Visibility = open ? Visibility.Visible : Visibility.Collapsed;
            NowPlayingMotionHost.Opacity = open ? 1.0 : 0.0;
            NowPlayingScale.ScaleX = open ? 1.0 : 0.94;
            NowPlayingScale.ScaleY = open ? 1.0 : 0.94;
            NowPlayingTranslate.Y = open ? 0.0 : 72.0;
            FloatingBarMotionHost.BeginAnimation(OpacityProperty, null);
            FloatingBarTranslate.BeginAnimation(TranslateTransform.YProperty, null);
            FloatingBarMotionHost.Visibility = open ? Visibility.Collapsed : Visibility.Visible;
            FloatingBarMotionHost.Opacity = open ? 0.0 : 1.0;
            FloatingBarTranslate.Y = 0.0;
            return;
        }

        if (open)
        {
            // 先完成离屏布局再挂 GPU BitmapCache，整段 120fps 展开缩放仅合成单张显存纹理，彻底杜绝掉帧卡顿
            NowPlayingMotionHost.Clip = null;
            NowPlayingMotionHost.Opacity = 0.0;
            NowPlayingMotionHost.Visibility = Visibility.Visible;
            NowPlayingMotionHost.UpdateLayout();
            NowPlayingMotionHost.CacheMode = StageMotionCache;

            var springOut = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.11 };
            var fadeEase = new CubicEase { EasingMode = EasingMode.EaseOut };
            var openAnimY = CreateSmoothAnim(56.0, 0.0, 380, springOut);
            openAnimY.Completed += (_, _) =>
            {
                if (_stageAnimGen == gen && _nowPlayingShown)
                {
                    NowPlayingMotionHost.CacheMode = null;
                }
            };
            NowPlayingTranslate.BeginAnimation(TranslateTransform.YProperty, openAnimY);
            NowPlayingScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateSmoothAnim(0.945, 1.0, 380, springOut));
            NowPlayingScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateSmoothAnim(0.945, 1.0, 380, springOut));
            NowPlayingMotionHost.BeginAnimation(OpacityProperty, CreateSmoothAnim(0.0, 1.0, 220, fadeEase));

            var barOut = CreateSmoothAnim(null, 0.0, 160, fadeEase);
            barOut.Completed += (_, _) => { if (_stageAnimGen == gen && _nowPlayingShown) FloatingBarMotionHost.Visibility = Visibility.Collapsed; };
            FloatingBarMotionHost.BeginAnimation(OpacityProperty, barOut);
            FloatingBarTranslate.BeginAnimation(TranslateTransform.YProperty, CreateSmoothAnim(null, 20.0, 190, fadeEase));
        }
        else
        {
            NowPlayingMotionHost.CacheMode = StageMotionCache;
            var easeIn = new CubicEase { EasingMode = EasingMode.EaseInOut };
            var targetY = Math.Max(56.0, NowPlayingTranslate.Y + 48.0);
            NowPlayingTranslate.BeginAnimation(TranslateTransform.YProperty, CreateSmoothAnim(null, targetY, 250, easeIn));
            NowPlayingScale.BeginAnimation(ScaleTransform.ScaleXProperty, CreateSmoothAnim(null, 0.91, 250, easeIn));
            NowPlayingScale.BeginAnimation(ScaleTransform.ScaleYProperty, CreateSmoothAnim(null, 0.91, 250, easeIn));
            var fadeOut = CreateSmoothAnim(null, 0.0, 210, easeIn);
            fadeOut.Completed += (_, _) =>
            {
                if (_stageAnimGen == gen && !_nowPlayingShown)
                {
                    NowPlayingMotionHost.Visibility = Visibility.Collapsed;
                    NowPlayingMotionHost.CacheMode = null;
                    NowPlayingMotionHost.Clip = null;
                }
            };
            NowPlayingMotionHost.BeginAnimation(OpacityProperty, fadeOut);

            FloatingBarMotionHost.Visibility = Visibility.Visible;
            var barSpring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.22 };
            FloatingBarMotionHost.BeginAnimation(OpacityProperty, CreateSmoothAnim(null, 1.0, 240, easeIn));
            FloatingBarTranslate.BeginAnimation(TranslateTransform.YProperty, CreateSmoothAnim(null, 0.0, 290, barSpring));
        }
    }

    private RenderTargetBitmap CaptureOuterBorderSnapshot()
    {
        var dpi = VisualTreeHelper.GetDpi(WindowOuterBorder);
        var pxW = Math.Max(1, (int)Math.Round(WindowOuterBorder.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(WindowOuterBorder.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(WindowOuterBorder);
        rtb.Freeze();
        return rtb;
    }

    private Point GetThemeButtonOriginInBorder() =>
        TopBarControls.GetThemeOriginIn(WindowOuterBorder);

    private async Task ToggleThemeWithWaveAsync()
    {
        if (_isThemeWaveRunning) return;
        var nextLight = !_vm.IsLightTheme;
        if (WindowOuterBorder.ActualWidth <= 1 || WindowOuterBorder.ActualHeight <= 1)
        {
            if (ThemeWaveHost.IsActive) ThemeWaveHost.StopWave();
            ApplyThemeMode(nextLight);
            return;
        }
        _isThemeWaveRunning = true;
        var waveLaunched = false;
        try
        {
            var width = WindowOuterBorder.ActualWidth;
            var height = WindowOuterBorder.ActualHeight;
            var radius = WindowState == WindowState.Maximized ? 0.0 : OuterCornerRadius;
            var origin = GetThemeButtonOriginInBorder();

            // 连点切换时静默替换旧波纹，避免先解冻再冻结引起背景墙闪动。
            ThemeWaveHost.StopWave(notifyStopped: false);
            SearchHubPage?.SetAlbumWallTransitionPaused(true);
            var oldSnapshot = CaptureOuterBorderSnapshot();
            ThemeWaveHost.FreezeOldFrame(oldSnapshot, width, height, radius);

            await Dispatcher.Yield(DispatcherPriority.Render);
            ApplyThemeMode(nextLight);
            await Dispatcher.Yield(DispatcherPriority.Render);
            SyncLiquidGlassBackdrop();

            var newSnapshot = CaptureOuterBorderSnapshot();
            ThemeWaveHost.LaunchShaderWave(origin, oldSnapshot, newSnapshot, nextLight, width, height, radius);
            waveLaunched = true;
        }
        finally
        {
            if (!waveLaunched) SearchHubPage?.SetAlbumWallTransitionPaused(false);
            _isThemeWaveRunning = false;
        }
    }

    private void HandleMainContentScrollNearBottom(ScrollChangedEventArgs sc)
    {
        if (sc.ExtentHeight <= 0 || sc.ViewportHeight <= 0) return;
        if (sc.VerticalChange < 0) return;
        if (sc.VerticalOffset + sc.ViewportHeight >= sc.ExtentHeight - 360.0)
        {
            _ = _vm.HandleMainScrollNearBottomAsync();
        }
    }
}
