// Windows 原生单行水平轮播货架后台逻辑：支持按钮惯性翻页、Shift/触控板横滑、鼠标左键拖拽横扫与纵滚自动冒泡。

using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace CodaOmni.Windows.Views.Shell;

[ContentProperty(nameof(ShelfContent))]
public partial class HorizontalCarouselShelf : UserControl
{
    public static readonly DependencyProperty TitleProperty =
        DependencyProperty.Register(nameof(Title), typeof(string), typeof(HorizontalCarouselShelf),
            new PropertyMetadata(string.Empty, OnHeaderChanged));

    public static readonly DependencyProperty CountBadgeProperty =
        DependencyProperty.Register(nameof(CountBadge), typeof(string), typeof(HorizontalCarouselShelf),
            new PropertyMetadata(string.Empty, OnHeaderChanged));

    public static readonly DependencyProperty ShelfContentProperty =
        DependencyProperty.Register(nameof(ShelfContent), typeof(object), typeof(HorizontalCarouselShelf),
            new PropertyMetadata(null, OnShelfContentChanged));

    private static long _lastVerticalPageScrollTick;

    /// 主页面纵向滚动时通知水平货架进入 420ms 纵滚保护期，避免半露出货架滑到鼠标下瞬间误触发横滚。
    public static void NotifyVerticalPageScroll() =>
        _lastVerticalPageScrollTick = Environment.TickCount64;

    private static readonly LinearGradientBrush RightOnlyFadeMask = CreateEdgeMask(leftFade: false, rightFade: true);
    private static readonly LinearGradientBrush BothSidesFadeMask = CreateEdgeMask(leftFade: true, rightFade: true);
    private static readonly LinearGradientBrush LeftOnlyFadeMask = CreateEdgeMask(leftFade: true, rightFade: false);

    private double _animFrom;
    private double _animTarget;
    private double _animDurationMs = 280.0;
    private long _animStartTicks;
    private bool _animActive;

    private bool _pointerPressed;
    private bool _isDragging;
    private Point _dragStartPoint;
    private double _dragStartOffset;

    public event RoutedEventHandler? HeaderClicked;

    public string Title
    {
        get => (string)GetValue(TitleProperty);
        set => SetValue(TitleProperty, value);
    }

    public string CountBadge
    {
        get => (string)GetValue(CountBadgeProperty);
        set => SetValue(CountBadgeProperty, value);
    }

    public object? ShelfContent
    {
        get => GetValue(ShelfContentProperty);
        set => SetValue(ShelfContentProperty, value);
    }

    public HorizontalCarouselShelf()
    {
        InitializeComponent();
        Loaded += (_, _) => UpdateEdgeFadeVisuals();
        Unloaded += (_, _) => StopScrollAnimation();
    }

    private static void OnHeaderChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not HorizontalCarouselShelf shelf) return;
        shelf.TitleText.Text = shelf.Title ?? string.Empty;
        var badge = shelf.CountBadge?.Trim() ?? string.Empty;
        shelf.CountBadgeText.Text = badge;
        shelf.CountBadgeText.Visibility = string.IsNullOrEmpty(badge) ? Visibility.Collapsed : Visibility.Visible;
    }

    private static void OnShelfContentChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is HorizontalCarouselShelf shelf)
        {
            shelf.ShelfContentHost.Content = e.NewValue;
            shelf.UpdateEdgeFadeVisuals();
        }
    }

    private void OnHeaderMouseEnter(object sender, MouseEventArgs e)
    {
        HeaderChevron.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty, "TextPrimaryBrush");
        HeaderChevronShift.BeginAnimation(
            TranslateTransform.XProperty,
            new DoubleAnimation(3.0, TimeSpan.FromMilliseconds(180)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
    }

    private void OnHeaderMouseLeave(object sender, MouseEventArgs e)
    {
        HeaderChevron.SetResourceReference(System.Windows.Shapes.Shape.StrokeProperty, "TextTertiaryBrush");
        HeaderChevronShift.BeginAnimation(
            TranslateTransform.XProperty,
            new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(180)) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
    }

    private void OnHeaderMouseLeftButtonUp(object sender, MouseButtonEventArgs e)
    {
        HeaderClicked?.Invoke(this, new RoutedEventArgs());
    }

    private void OnShelfPreviewMouseWheel(object sender, MouseWheelEventArgs e)
    {
        var shiftHeld = (Keyboard.Modifiers & ModifierKeys.Shift) == ModifierKeys.Shift;
        var verticalLocked = !shiftHeld && (Environment.TickCount64 - _lastVerticalPageScrollTick) < 420;
        var fullyInView = shiftHeld || IsShelfComfortablyInViewport();

        // 仅在主动按住 Shift，或页面未处于纵滚惯性且整条货架完整可见时才响应滚轮横滑；
        // 半露出的货架或快速纵滚途经时直接透传纵滚，彻底杜绝滑到一半被劫持卡住
        if (ShelfScroll.ScrollableWidth > 1.0 && !verticalLocked && fullyInView)
        {
            var baseOffset = _animActive ? _animTarget : ShelfScroll.HorizontalOffset;
            var step = -Math.Sign(e.Delta) * 210.0;
            var canMoveRight = step > 0 && baseOffset < ShelfScroll.ScrollableWidth - 1.0;
            var canMoveLeft = step < 0 && baseOffset > 1.0;
            if (canMoveRight || canMoveLeft)
            {
                e.Handled = true;
                var target = Math.Clamp(baseOffset + step, 0.0, ShelfScroll.ScrollableWidth);
                StartScrollAnimation(target, durationMs: 280.0);
                return;
            }
        }

        e.Handled = true;
        var parentEvent = new MouseWheelEventArgs(e.MouseDevice, e.Timestamp, e.Delta)
        {
            RoutedEvent = MouseWheelEvent,
            Source = sender
        };
        if (Parent is UIElement parentEl)
        {
            parentEl.RaiseEvent(parentEvent);
        }
    }

    private bool IsShelfComfortablyInViewport()
    {
        DependencyObject? cur = this;
        ScrollViewer? parentScroll = null;
        while (cur is not null)
        {
            cur = VisualTreeHelper.GetParent(cur);
            if (cur is ScrollViewer sv && !ReferenceEquals(sv, ShelfScroll))
            {
                parentScroll = sv;
                break;
            }
        }
        if (parentScroll is null || parentScroll.ViewportHeight <= 1 || ActualHeight <= 1) return true;
        try
        {
            var topLeft = TranslatePoint(new Point(0, 0), parentScroll);
            var top = topLeft.Y;
            var bottom = top + ActualHeight;
            // 货架上下边缘基本完整落入可视区（避开顶栏雾幕与底部悬浮条），才允许直接滚轮横滑
            return top >= 26.0 && bottom <= parentScroll.ViewportHeight - 36.0;
        }
        catch
        {
            return false;
        }
    }

    private void OnShelfMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (ShelfScroll.ScrollableWidth <= 1) return;
        StopScrollAnimation();
        _pointerPressed = true;
        _isDragging = false;
        _dragStartPoint = e.GetPosition(ShelfScroll);
        _dragStartOffset = ShelfScroll.HorizontalOffset;
    }

    private void OnShelfMouseMove(object sender, MouseEventArgs e)
    {
        if (!_pointerPressed || e.LeftButton != MouseButtonState.Pressed) return;
        var current = e.GetPosition(ShelfScroll);
        var dx = current.X - _dragStartPoint.X;
        var dy = current.Y - _dragStartPoint.Y;
        if (!_isDragging)
        {
            if (Math.Abs(dx) > 7.0 && Math.Abs(dx) > Math.Abs(dy))
            {
                _isDragging = true;
                ShelfScroll.CaptureMouse();
            }
            else
            {
                return;
            }
        }
        var target = Math.Clamp(_dragStartOffset - dx, 0.0, ShelfScroll.ScrollableWidth);
        ShelfScroll.ScrollToHorizontalOffset(target);
        e.Handled = true;
    }

    private void OnShelfMouseUp(object sender, MouseButtonEventArgs e)
    {
        var wasDragging = _isDragging;
        _pointerPressed = false;
        _isDragging = false;
        if (ShelfScroll.IsMouseCaptured) ShelfScroll.ReleaseMouseCapture();
        if (wasDragging)
        {
            e.Handled = true;
        }
    }

    private void OnShelfScrollChanged(object sender, ScrollChangedEventArgs e) => UpdateEdgeFadeVisuals();

    /// 按横向滚动进度动态切换边缘渐隐羽化与右侧柔焦视觉引导带，给用户清晰可横滑的视觉暗示。
    private void UpdateEdgeFadeVisuals()
    {
        var max = ShelfScroll.ScrollableWidth;
        if (max <= 2.0)
        {
            ShelfScroll.OpacityMask = null;
            RightBlurGuide.Opacity = 0.0;
            return;
        }

        var canLeft = ShelfScroll.HorizontalOffset > 3.0;
        var canRight = ShelfScroll.HorizontalOffset < max - 3.0;
        ShelfScroll.OpacityMask = (canLeft, canRight) switch
        {
            (false, true) => RightOnlyFadeMask,
            (true, true) => BothSidesFadeMask,
            (true, false) => LeftOnlyFadeMask,
            _ => null
        };
        RightBlurGuide.Opacity = canRight ? 0.92 : 0.0;
    }

    private static LinearGradientBrush CreateEdgeMask(bool leftFade, bool rightFade)
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
        if (leftFade)
        {
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 0.00));
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.04));
        }
        else
        {
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.00));
        }

        if (rightFade)
        {
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.89));
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x88, 0, 0, 0), 0.95));
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 1.00));
        }
        else
        {
            brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 1.00));
        }
        brush.Freeze();
        return brush;
    }

    private void StartScrollAnimation(double targetOffset, double durationMs)
    {
        _animFrom = ShelfScroll.HorizontalOffset;
        _animTarget = targetOffset;
        _animDurationMs = Math.Max(140.0, durationMs);
        _animStartTicks = Stopwatch.GetTimestamp();
        if (!_animActive)
        {
            _animActive = true;
            CompositionTarget.Rendering += OnAnimationFrame;
        }
    }

    private void StopScrollAnimation()
    {
        if (!_animActive) return;
        _animActive = false;
        CompositionTarget.Rendering -= OnAnimationFrame;
    }

    private void OnAnimationFrame(object? sender, EventArgs e)
    {
        var elapsedMs = (Stopwatch.GetTimestamp() - _animStartTicks) * 1000.0 / Stopwatch.Frequency;
        var t = Math.Clamp(elapsedMs / _animDurationMs, 0.0, 1.0);
        var eased = 1.0 - Math.Pow(1.0 - t, 4.0);
        ShelfScroll.ScrollToHorizontalOffset(_animFrom + (_animTarget - _animFrom) * eased);
        if (t >= 1.0)
        {
            ShelfScroll.ScrollToHorizontalOffset(_animTarget);
            StopScrollAnimation();
        }
    }
}
