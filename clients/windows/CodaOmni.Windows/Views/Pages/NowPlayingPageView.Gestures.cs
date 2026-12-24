// Windows 正在播放舞台手势部分类：顶栏双击最大化/最大化下拉缩小拖动窗口，以及顶部抓手按住随鼠标下拉缩小收起。

using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace CodaOmni.Windows.Views.Pages;

public partial class NowPlayingPageView
{
    public event Action<double>? InteractiveDismissDragUpdated;
    public event Action<bool>? InteractiveDismissDragEnded;

    private bool _pendingMaximizedDrag;
    private Point _topDragStart;
    private bool _isGrabberDragging;
    private bool _grabberMoved;
    private Point _grabberStartScreen;
    private double _grabberLastDy;

    private void OnCloseStageClick(object sender, RoutedEventArgs e) => Vm?.CloseNowPlaying();

    private void OnTopDragMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        var win = Window.GetWindow(this);
        if (win is null) return;
        if (e.ClickCount == 2)
        {
            win.WindowState = win.WindowState == WindowState.Maximized ? WindowState.Normal : WindowState.Maximized;
            return;
        }
        if (win.WindowState == WindowState.Maximized)
        {
            _pendingMaximizedDrag = true;
            _topDragStart = e.GetPosition(win);
            TopDragBar.CaptureMouse();
            return;
        }
        try { win.DragMove(); } catch { }
    }

    private void OnTopDragMouseMove(object sender, MouseEventArgs e)
    {
        if (!_pendingMaximizedDrag || e.LeftButton != MouseButtonState.Pressed) return;
        var win = Window.GetWindow(this);
        if (win is null) return;
        var pos = e.GetPosition(win);
        if ((pos - _topDragStart).Length < 6.0) return;

        _pendingMaximizedDrag = false;
        if (TopDragBar.IsMouseCaptured) TopDragBar.ReleaseMouseCapture();

        var ratioX = Math.Clamp(pos.X / Math.Max(1.0, win.ActualWidth), 0.12, 0.88);
        var screenPos = win.PointToScreen(pos);
        var dpi = VisualTreeHelper.GetDpi(win);
        var targetWidth = win.RestoreBounds.Width > 200 ? win.RestoreBounds.Width : 1300.0;
        win.WindowState = WindowState.Normal;
        win.Left = screenPos.X / dpi.DpiScaleX - targetWidth * ratioX;
        win.Top = Math.Max(0, screenPos.Y / dpi.DpiScaleY - 22.0);
        try { win.DragMove(); } catch { }
    }

    private void OnTopDragMouseUp(object sender, MouseButtonEventArgs e)
    {
        _pendingMaximizedDrag = false;
        if (TopDragBar.IsMouseCaptured) TopDragBar.ReleaseMouseCapture();
    }

    private void OnTopDragLostCapture(object sender, MouseEventArgs e) => _pendingMaximizedDrag = false;

    private void OnGrabberMouseEnter(object sender, MouseEventArgs e)
    {
        var dur = TimeSpan.FromMilliseconds(220);
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.28 };
        GrabberPillScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.18, dur) { EasingFunction = spring });
        GrabberPillScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.12, dur) { EasingFunction = spring });
        var light = Vm?.IsStageBrightBackdrop == true;
        StageGrabberPill.Background = light ? CreateFrozenBrush(0x66, 0x14, 0x16, 0x20) : CreateFrozenBrush(0x88, 0xFF, 0xFF, 0xFF);
    }

    private void OnGrabberMouseLeave(object sender, MouseEventArgs e)
    {
        if (_isGrabberDragging) return;
        ResetGrabberPillVisual();
    }

    private void OnGrabberMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left) return;
        _isGrabberDragging = true;
        _grabberMoved = false;
        _grabberLastDy = 0.0;
        _grabberStartScreen = StageGrabberHitArea.PointToScreen(e.GetPosition(StageGrabberHitArea));
        StageGrabberHitArea.CaptureMouse();
        e.Handled = true;
    }

    private void OnGrabberMouseMove(object sender, MouseEventArgs e)
    {
        if (!_isGrabberDragging || e.LeftButton != MouseButtonState.Pressed) return;
        var curScreen = StageGrabberHitArea.PointToScreen(e.GetPosition(StageGrabberHitArea));
        var dpi = VisualTreeHelper.GetDpi(this);
        var dy = (curScreen.Y - _grabberStartScreen.Y) / dpi.DpiScaleY;
        if (!_grabberMoved && Math.Abs(dy) >= 6.0) _grabberMoved = true;
        if (_grabberMoved)
        {
            _grabberLastDy = Math.Max(0.0, dy);
            InteractiveDismissDragUpdated?.Invoke(_grabberLastDy);
        }
    }

    private void OnGrabberMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (!_isGrabberDragging) return;
        FinishGrabberGesture(commit: true);
        e.Handled = true;
    }

    private void OnGrabberLostCapture(object sender, MouseEventArgs e)
    {
        if (_isGrabberDragging) FinishGrabberGesture(commit: false);
    }

    private void FinishGrabberGesture(bool commit)
    {
        _isGrabberDragging = false;
        if (StageGrabberHitArea.IsMouseCaptured) StageGrabberHitArea.ReleaseMouseCapture();
        ResetGrabberPillVisual();
        if (!_grabberMoved)
        {
            if (commit) Vm?.CloseNowPlaying();
            return;
        }
        InteractiveDismissDragEnded?.Invoke(commit && _grabberLastDy >= 96.0);
    }

    private void ResetGrabberPillVisual()
    {
        var dur = TimeSpan.FromMilliseconds(200);
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        GrabberPillScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        GrabberPillScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        var light = Vm?.IsStageBrightBackdrop == true;
        StageGrabberPill.Background = light ? CreateFrozenBrush(0x38, 0x14, 0x16, 0x20) : CreateFrozenBrush(0x48, 0xFF, 0xFF, 0xFF);
    }

    private void OnQualityBadgeMouseEnter(object sender, MouseEventArgs e)
    {
        var spring = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.36 };
        var dur = TimeSpan.FromMilliseconds(220);
        QualityBadgeScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.07, dur) { EasingFunction = spring });
        QualityBadgeScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.07, dur) { EasingFunction = spring });
    }

    private void OnQualityBadgeMouseLeave(object sender, MouseEventArgs e)
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        var dur = TimeSpan.FromMilliseconds(180);
        QualityBadgeScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
        QualityBadgeScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(1.0, dur) { EasingFunction = ease });
    }

    private void PositionQualityPickerBelowBadge()
    {
        if (StageRoot.ActualHeight <= 1 || StageQualityBadge.ActualHeight <= 1) return;
        try
        {
            var badgeCenterBottom = StageQualityBadge.TranslatePoint(
                new Point(StageQualityBadge.ActualWidth * 0.5, StageQualityBadge.ActualHeight),
                StageRoot);
            const double popoverWidth = 228.0;
            var estimatedPopoverHeight = 36.0 + Math.Min(10, Vm?.CurrentTrackQualities.Count ?? 0) * 29.0;
            var leftOffset = Math.Clamp(badgeCenterBottom.X - popoverWidth * 0.5, 16.0, Math.Max(16.0, StageRoot.ActualWidth - popoverWidth - 16.0));
            var topOffset = badgeCenterBottom.Y + 6.0;
            var maxTop = Math.Max(16.0, StageRoot.ActualHeight - estimatedPopoverHeight - 14.0);
            if (topOffset > maxTop) topOffset = maxTop;
            QualityPicker.Margin = new Thickness(leftOffset, topOffset, 0, 0);
        }
        catch
        {
            // 忽略未挂载时的坐标计算
        }
    }

    private void OnQualityPickerOpenStateChanged(bool open)
    {
        var anim = new DoubleAnimation(open ? 180.0 : 0.0, TimeSpan.FromMilliseconds(220))
        {
            EasingFunction = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.28 }
        };
        QualityChevronRotate.BeginAnimation(RotateTransform.AngleProperty, anim);
    }

    private void OnQualityBadgeClick(object sender, MouseButtonEventArgs e)
    {
        e.Handled = true;
        if (Vm is null) return;
        PositionQualityPickerBelowBadge();
        QualityPicker.Toggle(
            Vm.CurrentAudioQualityId,
            Vm.IsStageBrightBackdrop,
            StageBokehCacheHost,
            Vm.CurrentTrackQualities,
            Vm.CurrentQualitySourceName);
        if (QualityPicker.IsOpen) _ = Vm.RefreshTrackQualitiesAsync();
    }

    private async void OnQualitySelected(string quality)
    {
        if (Vm is null) return;
        try
        {
            var bounce = new BackEase { EasingMode = EasingMode.EaseOut, Amplitude = 0.45 };
            QualityBadgeScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.90, 1.0, TimeSpan.FromMilliseconds(260)) { EasingFunction = bounce });
            QualityBadgeScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.90, 1.0, TimeSpan.FromMilliseconds(260)) { EasingFunction = bounce });
            await Vm.SwitchPlaybackQualityAsync(quality);
        }
        catch (Exception ex)
        {
            Vm.ShowToast($"音质切换异常：{ex.Message}");
        }
    }

    private void SyncQualityPicker()
    {
        PositionQualityPickerBelowBadge();
        QualityPicker.Open(
            Vm?.CurrentAudioQualityId ?? string.Empty,
            Vm?.IsStageBrightBackdrop ?? false,
            StageBokehCacheHost,
            instant: true,
            options: Vm?.CurrentTrackQualities,
            sourceName: Vm?.CurrentQualitySourceName);
    }

    public void OpenQualityPickerPreview(bool open)
    {
        if (open) SyncQualityPicker();
        else QualityPicker.Close(instant: true);
    }
}
