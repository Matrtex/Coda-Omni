// Windows 正在播放舞台物理歌词滚动与连续景深部分类：临界阻尼弹簧跟随、左键长按跟手拖拽惯性、丝滑滚轮与浏览态居中时间参考线。

using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Pages;

public partial class NowPlayingPageView
{
    private const double FocalViewportRatio = 0.38;
    private const double DragActivationDistancePx = 5.0;
    private const double SpringOmega = 10.5;
    private const double InertiaFriction = 4.6;
    private const double WheelStepFactor = 0.78;

    private enum LyricsScrollMode
    {
        Idle,
        FollowSpring,
        Dragging,
        WheelSmooth,
        Inertia
    }

    private readonly Stopwatch _physicsClock = new();
    private readonly DispatcherTimer _manualResumeTimer = new();
    private readonly List<(long TimestampTicks, double Y)> _dragSamples = new(12);

    private LyricsScrollMode _scrollMode = LyricsScrollMode.Idle;
    private bool _physicsHooked;
    private double _currentOffset;
    private double _targetOffset;
    private double _scrollVelocity;
    private double _browseClearFactor;

    private bool _isPointerDown;
    private bool _isPointerDragging;
    private bool _suppressNextRowClick;
    private Point _dragStartPoint;
    private double _dragStartOffset;

    private bool _isManualBrowsing;
    private int _lastManualFocusIdx = -1;

    private void InitializeLyricsScrollEngine()
    {
        _manualResumeTimer.Interval = TimeSpan.FromSeconds(2.6);
        _manualResumeTimer.Tick += OnManualBrowseResumeTick;
    }

    private void DisposeLyricsScrollEngine()
    {
        _manualResumeTimer.Stop();
        DetachScrollPhysics();
    }

    private void EnsurePhysicsRunning()
    {
        if (_physicsHooked) return;
        _physicsHooked = true;
        _physicsClock.Restart();
        CompositionTarget.Rendering += OnLyricsPhysicsFrame;
    }

    private void DetachScrollPhysics()
    {
        if (!_physicsHooked) return;
        CompositionTarget.Rendering -= OnLyricsPhysicsFrame;
        _physicsHooked = false;
        _physicsClock.Stop();
    }

    private void OnActiveLyricIndexChanged(int activeIdx)
    {
        if (activeIdx < 0 || LyricsStagePanel.Visibility != Visibility.Visible) return;
        if (_isManualBrowsing)
        {
            ApplyContinuousLyricsFocus();
            return;
        }
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(activeIdx, instant: false));
    }

    private void ScrollLyricIntoFocus(int index, bool instant)
    {
        var desired = ComputeFocusOffsetForLine(index);
        if (!desired.HasValue) return;
        var clamped = ClampScrollOffset(desired.Value);
        UpdateGuideOverlayVerticalPosition();

        if (instant)
        {
            _scrollMode = LyricsScrollMode.Idle;
            _scrollVelocity = 0.0;
            _currentOffset = clamped;
            _targetOffset = clamped;
            _browseClearFactor = _isManualBrowsing ? 1.0 : 0.0;
            LyricsScrollViewer.ScrollToVerticalOffset(clamped);
            ApplyContinuousLyricsFocus();
            UpdateGuideOverlayVisual();
            DetachScrollPhysics();
            return;
        }

        _currentOffset = LyricsScrollViewer.VerticalOffset;
        _targetOffset = clamped;
        _scrollMode = LyricsScrollMode.FollowSpring;
        EnsurePhysicsRunning();
    }

    private double? ComputeFocusOffsetForLine(int index)
    {
        if (index < 0 || index >= LyricsItemsControl.Items.Count) return null;
        if (LyricsItemsControl.ItemContainerGenerator.ContainerFromIndex(index) is not FrameworkElement container)
        {
            return null;
        }
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH <= 1.0) return null;
        try
        {
            var pt = container.TranslatePoint(new Point(0, 0), LyricsItemsControl);
            return pt.Y - viewportH * FocalViewportRatio + container.ActualHeight * 0.5;
        }
        catch
        {
            return null;
        }
    }

    private double ClampScrollOffset(double offset)
    {
        var max = Math.Max(0.0, LyricsScrollViewer.ScrollableHeight);
        return Math.Clamp(offset, 0.0, max);
    }

    private void OnLyricsPhysicsFrame(object? sender, EventArgs e)
    {
        if (!IsVisible || _activeRightMode != "lyrics")
        {
            DetachScrollPhysics();
            return;
        }

        var dt = Math.Clamp(_physicsClock.Elapsed.TotalSeconds, 0.001, 0.05);
        _physicsClock.Restart();

        var maxOffset = Math.Max(0.0, LyricsScrollViewer.ScrollableHeight);
        var targetClear = _isManualBrowsing ? 1.0 : 0.0;
        var clearRate = _isManualBrowsing ? 14.0 : 6.5;
        _browseClearFactor += (targetClear - _browseClearFactor) * (1.0 - Math.Exp(-dt * clearRate));
        if (Math.Abs(_browseClearFactor - targetClear) < 0.004) _browseClearFactor = targetClear;

        switch (_scrollMode)
        {
            case LyricsScrollMode.FollowSpring:
            {
                // 临界阻尼弹簧：切句与回弹速度连续、无过冲抖动，呈现细腻流动感
                var disp = _currentOffset - _targetOffset;
                var accel = -SpringOmega * SpringOmega * disp - 2.0 * SpringOmega * _scrollVelocity;
                _scrollVelocity += accel * dt;
                _currentOffset += _scrollVelocity * dt;

                if (Math.Abs(_currentOffset - _targetOffset) < 0.35 && Math.Abs(_scrollVelocity) < 4.0)
                {
                    _currentOffset = _targetOffset;
                    _scrollVelocity = 0.0;
                    _scrollMode = LyricsScrollMode.Idle;
                }
                LyricsScrollViewer.ScrollToVerticalOffset(ClampScrollOffset(_currentOffset));
                break;
            }

            case LyricsScrollMode.WheelSmooth:
            {
                var diff = _targetOffset - _currentOffset;
                var prev = _currentOffset;
                var factor = 1.0 - Math.Exp(-dt * 15.0);
                _currentOffset += diff * factor;
                _scrollVelocity = (_currentOffset - prev) / dt;
                if (Math.Abs(diff) < 0.35)
                {
                    _currentOffset = _targetOffset;
                    _scrollVelocity = 0.0;
                    _scrollMode = LyricsScrollMode.Idle;
                }
                LyricsScrollViewer.ScrollToVerticalOffset(ClampScrollOffset(_currentOffset));
                UpdateManualFocusFromViewport();
                break;
            }

            case LyricsScrollMode.Inertia:
            {
                _currentOffset += _scrollVelocity * dt;
                _scrollVelocity *= Math.Exp(-dt * InertiaFriction);

                if (_currentOffset < 0.0)
                {
                    _currentOffset = 0.0;
                    _scrollVelocity = 0.0;
                    _scrollMode = LyricsScrollMode.Idle;
                }
                else if (_currentOffset > maxOffset)
                {
                    _currentOffset = maxOffset;
                    _scrollVelocity = 0.0;
                    _scrollMode = LyricsScrollMode.Idle;
                }
                else if (Math.Abs(_scrollVelocity) < 12.0)
                {
                    _scrollVelocity = 0.0;
                    _scrollMode = LyricsScrollMode.Idle;
                }

                LyricsScrollViewer.ScrollToVerticalOffset(_currentOffset);
                UpdateManualFocusFromViewport();
                break;
            }

            case LyricsScrollMode.Dragging:
            {
                UpdateManualFocusFromViewport();
                break;
            }
        }

        ApplyContinuousLyricsFocus();
        UpdateGuideOverlayVisual();

        if (_scrollMode == LyricsScrollMode.Idle && Math.Abs(_browseClearFactor - targetClear) < 0.004)
        {
            DetachScrollPhysics();
        }
    }

    /// 拦截 WPF 原本硬跳 48px 的滚轮事件，转为 60fps 阻尼惯性丝滑滚动。
    private void OnLyricsManualScroll(object sender, MouseWheelEventArgs e)
    {
        if (LyricsItemsControl.Items.Count == 0 || e.Delta == 0) return;
        e.Handled = true;
        EnterManualBrowseMode();

        var baseTarget = _scrollMode == LyricsScrollMode.WheelSmooth ? _targetOffset : LyricsScrollViewer.VerticalOffset;
        _currentOffset = LyricsScrollViewer.VerticalOffset;
        _targetOffset = ClampScrollOffset(baseTarget - e.Delta * WheelStepFactor);
        _scrollMode = LyricsScrollMode.WheelSmooth;
        EnsurePhysicsRunning();
        RestartManualResumeCountdown();
    }

    private void OnLyricsDragMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (e.ChangedButton != MouseButton.Left || LyricsItemsControl.Items.Count == 0) return;
        _isPointerDown = true;
        _isPointerDragging = false;
        _suppressNextRowClick = false;
        _dragStartPoint = e.GetPosition(LyricsScrollViewer);
        _dragStartOffset = LyricsScrollViewer.VerticalOffset;
        _currentOffset = _dragStartOffset;
        _scrollVelocity = 0.0;
        _dragSamples.Clear();
        _dragSamples.Add((Stopwatch.GetTimestamp(), _dragStartPoint.Y));
    }

    private void OnLyricsDragMouseMove(object sender, MouseEventArgs e)
    {
        if (!_isPointerDown || e.LeftButton != MouseButtonState.Pressed) return;
        var pos = e.GetPosition(LyricsScrollViewer);
        var dy = pos.Y - _dragStartPoint.Y;

        if (!_isPointerDragging)
        {
            if (Math.Abs(dy) < DragActivationDistancePx) return;
            _isPointerDragging = true;
            _suppressNextRowClick = true;
            _scrollMode = LyricsScrollMode.Dragging;
            EnterManualBrowseMode();
            _manualResumeTimer.Stop();
            LyricsScrollViewer.Cursor = Cursors.SizeNS;
            LyricsScrollViewer.CaptureMouse();
            EnsurePhysicsRunning();
        }

        var rawOffset = _dragStartOffset - dy;
        var maxOffset = Math.Max(0.0, LyricsScrollViewer.ScrollableHeight);
        // 拖出边界时平滑夹紧，保持稳定跟手
        _currentOffset = Math.Clamp(rawOffset, 0.0, maxOffset);
        LyricsScrollViewer.ScrollToVerticalOffset(_currentOffset);

        var now = Stopwatch.GetTimestamp();
        _dragSamples.Add((now, pos.Y));
        while (_dragSamples.Count > 10 && (now - _dragSamples[0].TimestampTicks) * 1000.0 / Stopwatch.Frequency > 90.0)
        {
            _dragSamples.RemoveAt(0);
        }

        UpdateManualFocusFromViewport();
        ApplyContinuousLyricsFocus();
        e.Handled = true;
    }

    private void OnLyricsDragMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (!_isPointerDown) return;
        var wasDragging = _isPointerDragging;
        FinishPointerDrag(releaseVelocity: wasDragging);
        if (wasDragging) e.Handled = true;
    }

    private void OnLyricsDragLostCapture(object sender, MouseEventArgs e)
    {
        if (_isPointerDown || _isPointerDragging)
        {
            FinishPointerDrag(releaseVelocity: _isPointerDragging);
        }
    }

    private void FinishPointerDrag(bool releaseVelocity)
    {
        _isPointerDown = false;
        _isPointerDragging = false;
        LyricsScrollViewer.ClearValue(CursorProperty);
        if (LyricsScrollViewer.IsMouseCaptured) LyricsScrollViewer.ReleaseMouseCapture();

        if (!releaseVelocity) return;

        var velocity = EstimateDragReleaseVelocity();
        if (Math.Abs(velocity) > 36.0)
        {
            _scrollVelocity = Math.Clamp(velocity, -3200.0, 3200.0);
            _scrollMode = LyricsScrollMode.Inertia;
            EnsurePhysicsRunning();
        }
        else
        {
            _scrollVelocity = 0.0;
            _scrollMode = LyricsScrollMode.Idle;
        }
        RestartManualResumeCountdown();
    }

    private double EstimateDragReleaseVelocity()
    {
        if (_dragSamples.Count < 2) return 0.0;
        var newest = _dragSamples[^1];
        var oldest = _dragSamples[0];
        for (var i = _dragSamples.Count - 2; i >= 0; i--)
        {
            var elapsedMs = (newest.TimestampTicks - _dragSamples[i].TimestampTicks) * 1000.0 / Stopwatch.Frequency;
            oldest = _dragSamples[i];
            if (elapsedMs >= 55.0) break;
        }
        var dtSec = (newest.TimestampTicks - oldest.TimestampTicks) / (double)Stopwatch.Frequency;
        if (dtSec < 0.006) return 0.0;
        // 手指/鼠标向上拖（Y 减小）对应滚动偏移增大，取负号得滚动速度 px/s
        return -(newest.Y - oldest.Y) / dtSec;
    }

    private void EnterManualBrowseMode()
    {
        _isManualBrowsing = true;
        UpdateGuideOverlayVerticalPosition();
        EnsurePhysicsRunning();
    }

    private void RestartManualResumeCountdown()
    {
        _manualResumeTimer.Stop();
        _manualResumeTimer.Start();
    }

    private void OnLyricsScrollChanged(object sender, ScrollChangedEventArgs e)
    {
        if (!_isManualBrowsing || _scrollMode != LyricsScrollMode.Idle || Vm is null) return;
        if (Math.Abs(e.VerticalChange) < 0.25) return;
        _currentOffset = LyricsScrollViewer.VerticalOffset;
        UpdateManualFocusFromViewport();
        ApplyContinuousLyricsFocus();
    }

    private void UpdateManualFocusFromViewport()
    {
        if (Vm is null || LyricsItemsControl.Items.Count == 0) return;
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH <= 1.0) return;
        var focalY = LyricsScrollViewer.VerticalOffset + viewportH * FocalViewportRatio;

        var bestIdx = -1;
        var bestDist = double.MaxValue;
        var currentDist = double.MaxValue;
        for (var i = 0; i < LyricsItemsControl.Items.Count; i++)
        {
            if (LyricsItemsControl.ItemContainerGenerator.ContainerFromIndex(i) is not FrameworkElement container) continue;
            try
            {
                var pt = container.TranslatePoint(new Point(0, 0), LyricsItemsControl);
                var centerY = pt.Y + container.ActualHeight * 0.5;
                var dist = Math.Abs(centerY - focalY);
                if (i == _lastManualFocusIdx) currentDist = dist;
                if (dist < bestDist)
                {
                    bestDist = dist;
                    bestIdx = i;
                }
            }
            catch
            {
                // 忽略容器卸载瞬间坐标异常
            }
        }

        if (bestIdx >= 0 && (bestIdx != _lastManualFocusIdx) && (bestDist + 4.0 < currentDist || _lastManualFocusIdx < 0))
        {
            _lastManualFocusIdx = bestIdx;
            Vm.SetManualLyricFocusIndex(bestIdx);
            if (bestIdx < Vm.LyricLines.Count)
            {
                LyricsGuideTimeText.Text = FormatHelpers.FormatDuration(Vm.LyricLines[bestIdx].StartMs);
            }
        }
    }

    /// 按每行与视野 38% 聚焦带的实时像素距离，连续平滑更新 GPU 缩放、透明度与光学景深模糊。
    private void ApplyContinuousLyricsFocus()
    {
        if (Vm is null || Vm.LyricLines.Count == 0) return;
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH <= 1.0) return;

        var light = Vm.IsStageBrightBackdrop;
        var activePlayIdx = Vm.ActiveLyricIndex;
        var focalY = LyricsScrollViewer.VerticalOffset + viewportH * FocalViewportRatio;
        const double rowUnitPx = 68.0;

        for (var i = 0; i < Vm.LyricLines.Count; i++)
        {
            var line = Vm.LyricLines[i];
            var isPlayActive = i == activePlayIdx;
            if (LyricsItemsControl.ItemContainerGenerator.ContainerFromIndex(i) is FrameworkElement container
                && container.ActualHeight > 1.0)
            {
                try
                {
                    var pt = container.TranslatePoint(new Point(0, 0), LyricsItemsControl);
                    var centerY = pt.Y + container.ActualHeight * 0.5;
                    var signedDist = (centerY - focalY) / rowUnitPx;
                    line.ApplyContinuousFocus(signedDist, light, _browseClearFactor, isPlayActive);
                    continue;
                }
                catch
                {
                    // 容器坐标暂时不可用时回退至索引行距
                }
            }

            var fallbackFocus = _isManualBrowsing && _lastManualFocusIdx >= 0
                ? _lastManualFocusIdx
                : (activePlayIdx >= 0 ? activePlayIdx : 0);
            line.ApplyContinuousFocus(i - fallbackFocus, light, _browseClearFactor, isPlayActive);
        }
    }

    private void UpdateGuideOverlayVerticalPosition()
    {
        var viewportH = LyricsScrollViewer.ViewportHeight;
        if (viewportH <= 1.0 || LyricsFocusGuideOverlay is null) return;
        var top = Math.Max(8.0, viewportH * FocalViewportRatio - LyricsFocusGuideOverlay.Height * 0.5);
        LyricsFocusGuideOverlay.Margin = new Thickness(0, top, 6, 0);
    }

    private void UpdateGuideOverlayVisual()
    {
        if (LyricsFocusGuideOverlay is null) return;
        LyricsFocusGuideOverlay.Opacity = Math.Clamp(_browseClearFactor * 0.96, 0.0, 1.0);
        LyricsFocusGuideOverlay.IsHitTestVisible = _isManualBrowsing && _browseClearFactor > 0.25;
    }

    private void OnManualBrowseResumeTick(object? sender, EventArgs e)
    {
        _manualResumeTimer.Stop();
        if (Vm is { IsPlaying: true })
        {
            ClearManualLyricsBrowse(recenter: true);
        }
    }

    private void ClearManualLyricsBrowse(bool recenter)
    {
        _manualResumeTimer.Stop();
        _isManualBrowsing = false;
        _lastManualFocusIdx = -1;
        Vm?.SetManualLyricFocusIndex(null);
        if (recenter && Vm is { ActiveLyricIndex: >= 0 } && LyricsStagePanel.Visibility == Visibility.Visible)
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () => ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: false));
        }
        else
        {
            EnsurePhysicsRunning();
        }
    }

    private void OnLyricRowClick(object sender, MouseButtonEventArgs e)
    {
        if (_suppressNextRowClick)
        {
            _suppressNextRowClick = false;
            return;
        }
        if (Vm is not null && sender is FrameworkElement { DataContext: LyricLineItem line })
        {
            ClearManualLyricsBrowse(recenter: false);
            Vm.SeekToMs(line.StartMs);
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
            {
                if (Vm is { ActiveLyricIndex: >= 0 }) ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: false);
            });
        }
    }

    private void OnLyricsGuidePlayClick(object sender, RoutedEventArgs e)
    {
        e.Handled = true;
        if (Vm is null || _lastManualFocusIdx < 0 || _lastManualFocusIdx >= Vm.LyricLines.Count) return;
        var target = Vm.LyricLines[_lastManualFocusIdx];
        ClearManualLyricsBrowse(recenter: false);
        Vm.SeekToMs(target.StartMs);
        if (!Vm.IsPlaying) Vm.TogglePlayPause();
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
        {
            if (Vm is { ActiveLyricIndex: >= 0 }) ScrollLyricIntoFocus(Vm.ActiveLyricIndex, instant: false);
        });
    }
}
