// 自动隐藏悬浮滚动条交互辅助器：滚动或悬停右侧边缘时柔和浮现，停止滚动后延迟自动淡出，风格对齐 Apple Music / macOS 细胶囊滚动条。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media.Animation;
using System.Windows.Threading;

namespace CodaOmni.Windows.Services;

public static class OverlayScrollBarHelper
{
    public static readonly DependencyProperty AutoHideProperty = DependencyProperty.RegisterAttached(
        "AutoHide",
        typeof(bool),
        typeof(OverlayScrollBarHelper),
        new PropertyMetadata(false, OnAutoHideChanged));

    public static readonly DependencyProperty TrackMarginProperty = DependencyProperty.RegisterAttached(
        "TrackMargin",
        typeof(Thickness),
        typeof(OverlayScrollBarHelper),
        new PropertyMetadata(new Thickness(0, 10, 3, 10)));

    private static readonly DependencyProperty StateProperty = DependencyProperty.RegisterAttached(
        "State",
        typeof(OverlayScrollState),
        typeof(OverlayScrollBarHelper),
        new PropertyMetadata(null));

    public static bool GetAutoHide(DependencyObject d) => (bool)d.GetValue(AutoHideProperty);
    public static void SetAutoHide(DependencyObject d, bool value) => d.SetValue(AutoHideProperty, value);

    public static Thickness GetTrackMargin(DependencyObject d) => (Thickness)d.GetValue(TrackMarginProperty);
    public static void SetTrackMargin(DependencyObject d, Thickness value) => d.SetValue(TrackMarginProperty, value);

    private static void OnAutoHideChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not ScrollViewer sv) return;
        if (e.NewValue is true)
        {
            Attach(sv);
        }
        else
        {
            Detach(sv);
        }
    }

    private static void Attach(ScrollViewer sv)
    {
        if (sv.GetValue(StateProperty) is OverlayScrollState) return;
        var state = new OverlayScrollState(sv);
        sv.SetValue(StateProperty, state);
        sv.Loaded += state.OnLoaded;
        sv.Unloaded += state.OnUnloaded;
        sv.ScrollChanged += state.OnScrollChanged;
        sv.PreviewMouseWheel += state.OnPreviewMouseWheel;
        if (sv.IsLoaded) state.BindScrollBar();
    }

    private static void Detach(ScrollViewer sv)
    {
        if (sv.GetValue(StateProperty) is not OverlayScrollState state) return;
        sv.ClearValue(StateProperty);
        sv.Loaded -= state.OnLoaded;
        sv.Unloaded -= state.OnUnloaded;
        sv.ScrollChanged -= state.OnScrollChanged;
        sv.PreviewMouseWheel -= state.OnPreviewMouseWheel;
        state.Dispose();
    }

    private sealed class OverlayScrollState
    {
        private static readonly TimeSpan HoldDuration = TimeSpan.FromMilliseconds(1150);
        private static readonly TimeSpan FadeInDuration = TimeSpan.FromMilliseconds(140);
        private static readonly TimeSpan FadeOutDuration = TimeSpan.FromMilliseconds(540);

        private readonly ScrollViewer _sv;
        private readonly DispatcherTimer _hideTimer = new() { Interval = HoldDuration };
        private ScrollBar? _vBar;
        private bool _isPointerOverBar;
        private bool _isDraggingBar;
        private bool _isShown;

        public OverlayScrollState(ScrollViewer sv)
        {
            _sv = sv;
            _hideTimer.Tick += OnHideTimerTick;
        }

        public void OnLoaded(object sender, RoutedEventArgs e) => BindScrollBar();

        public void OnUnloaded(object sender, RoutedEventArgs e) => _hideTimer.Stop();

        public void BindScrollBar()
        {
            _sv.ApplyTemplate();
            var bar = _sv.Template?.FindName("PART_VerticalScrollBar", _sv) as ScrollBar;
            if (ReferenceEquals(bar, _vBar)) return;
            UnbindScrollBar();
            _vBar = bar;
            if (_vBar is null) return;
            _vBar.Opacity = 0.0;
            _vBar.MouseEnter += OnBarMouseEnter;
            _vBar.MouseLeave += OnBarMouseLeave;
            _vBar.PreviewMouseLeftButtonDown += OnBarMouseDown;
            _vBar.PreviewMouseLeftButtonUp += OnBarMouseUp;
            _vBar.LostMouseCapture += OnBarLostCapture;
        }

        public void OnScrollChanged(object sender, ScrollChangedEventArgs e)
        {
            if (_vBar is null) BindScrollBar();
            if (_sv.ScrollableHeight <= 1.0)
            {
                _hideTimer.Stop();
                SetVisible(false, instant: true);
                return;
            }
            if (Math.Abs(e.VerticalChange) > 0.2)
            {
                RevealAndScheduleHide();
            }
        }

        public void OnPreviewMouseWheel(object sender, MouseWheelEventArgs e)
        {
            if (_vBar is null) BindScrollBar();
            if (_sv.ScrollableHeight > 1.0 && e.Delta != 0)
            {
                RevealAndScheduleHide();
            }
        }

        private void OnBarMouseEnter(object sender, MouseEventArgs e)
        {
            if (_sv.ScrollableHeight <= 1.0) return;
            _isPointerOverBar = true;
            _hideTimer.Stop();
            SetVisible(true, instant: false);
        }

        private void OnBarMouseLeave(object sender, MouseEventArgs e)
        {
            _isPointerOverBar = false;
            if (!_isDraggingBar && _isShown)
            {
                _hideTimer.Stop();
                _hideTimer.Start();
            }
        }

        private void OnBarMouseDown(object sender, MouseButtonEventArgs e)
        {
            _isDraggingBar = true;
            _hideTimer.Stop();
            SetVisible(true, instant: false);
        }

        private void OnBarMouseUp(object sender, MouseButtonEventArgs e)
        {
            _isDraggingBar = false;
            if (!_isPointerOverBar)
            {
                _hideTimer.Stop();
                _hideTimer.Start();
            }
        }

        private void OnBarLostCapture(object sender, MouseEventArgs e)
        {
            _isDraggingBar = false;
            if (!_isPointerOverBar && _isShown)
            {
                _hideTimer.Stop();
                _hideTimer.Start();
            }
        }

        private void OnHideTimerTick(object? sender, EventArgs e)
        {
            _hideTimer.Stop();
            if (!_isPointerOverBar && !_isDraggingBar)
            {
                SetVisible(false, instant: false);
            }
        }

        private void RevealAndScheduleHide()
        {
            SetVisible(true, instant: false);
            _hideTimer.Stop();
            if (!_isPointerOverBar && !_isDraggingBar)
            {
                _hideTimer.Start();
            }
        }

        private void SetVisible(bool visible, bool instant)
        {
            if (_vBar is null) return;
            if (_isShown == visible && !instant) return;
            _isShown = visible;

            if (instant)
            {
                _vBar.BeginAnimation(UIElement.OpacityProperty, null);
                _vBar.Opacity = visible ? 1.0 : 0.0;
                return;
            }

            var anim = new DoubleAnimation(visible ? 1.0 : 0.0, visible ? FadeInDuration : FadeOutDuration)
            {
                EasingFunction = visible
                    ? new CubicEase { EasingMode = EasingMode.EaseOut }
                    : new CubicEase { EasingMode = EasingMode.EaseInOut }
            };
            _vBar.BeginAnimation(UIElement.OpacityProperty, anim);
        }

        private void UnbindScrollBar()
        {
            if (_vBar is null) return;
            _vBar.MouseEnter -= OnBarMouseEnter;
            _vBar.MouseLeave -= OnBarMouseLeave;
            _vBar.PreviewMouseLeftButtonDown -= OnBarMouseDown;
            _vBar.PreviewMouseLeftButtonUp -= OnBarMouseUp;
            _vBar.LostMouseCapture -= OnBarLostCapture;
            _vBar = null;
        }

        public void Dispose()
        {
            _hideTimer.Stop();
            _hideTimer.Tick -= OnHideTimerTick;
            UnbindScrollBar();
        }
    }
}
