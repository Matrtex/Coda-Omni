// 无限二维 1:1 纯直角零缝隙错行唱片墙：VSync 对齐 120fps 惯性拖动、自动缓慢巡航与严格点击/拖拽分离交互层。

using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Views.Shell;

public sealed partial class InfiniteAlbumWall : Canvas
{
    public const double DragThresholdPx = 7.0;
    public const double TileSizePx = 164.0;
    public const double RowStaggerRatio = 0.38196601125;
    private const double OverscanPx = 260.0;
    private const double SyncThresholdPx = 72.0;
    private const double AutoDriftSpeedPx = 16.0;
    private const double HoverResumeIdleSec = 2.4;
    private const double PostInteractResumeSec = 0.8;
    private const int ExploreChunkSpan = 4;

    public static readonly DependencyProperty ItemsSourceProperty =
        DependencyProperty.Register(nameof(ItemsSource), typeof(ObservableCollection<AlbumItem>), typeof(InfiniteAlbumWall),
            new PropertyMetadata(null, OnItemsSourceChanged));

    public static readonly DependencyProperty LayoutSeedProperty =
        DependencyProperty.Register(nameof(LayoutSeed), typeof(int), typeof(InfiniteAlbumWall),
            new PropertyMetadata(0, OnLayoutSeedChanged));

    public ObservableCollection<AlbumItem>? ItemsSource
    {
        get => (ObservableCollection<AlbumItem>?)GetValue(ItemsSourceProperty);
        set => SetValue(ItemsSourceProperty, value);
    }

    public int LayoutSeed
    {
        get => (int)GetValue(LayoutSeedProperty);
        set => SetValue(LayoutSeedProperty, value);
    }

    public event EventHandler<AlbumItem>? AlbumClicked;
    public event EventHandler? ExploreMoreRequested;

    private readonly record struct TileKey(int Row, int Col);

    private readonly record struct DragSample(long Ticks, double X, double Y);

    private sealed class TileVisual
    {
        public required Grid Root { get; init; }
        public required Border BodyBorder { get; init; }
        public required Image CoverImage { get; init; }
        public required ScaleTransform BodyScale { get; init; }
        public AlbumItem? BoundAlbum;
        public string? BoundCoverUrl;
        public double WorldX;
        public double WorldY;
        public double Size;
    }

    private readonly TranslateTransform _worldTransform = new();
    private readonly Canvas _worldLayer;
    private readonly Border _hoverCaptionPill;
    private readonly TextBlock _hoverCaptionTitle;
    private readonly TextBlock _hoverCaptionSub;
    private readonly Dictionary<TileKey, AlbumItem> _assignedAlbums = new();
    private readonly Dictionary<TileKey, TileVisual> _activeTiles = new();
    private readonly Stack<TileVisual> _recyclePool = new();
    private readonly HashSet<(int Rx, int Ry)> _visitedRegions = new();
    private readonly HashSet<TileKey> _neededScratch = new();
    private readonly List<TileKey> _removeScratch = new();
    private readonly DragSample[] _samples = new DragSample[8];

    private ObservableCollection<AlbumItem>? _subscribed;
    private Window? _hostWindow;
    private TileVisual? _hoveredTile;
    private AlbumItem? _pressedAlbum;
    private double _camX = 36.0;
    private double _camY = -108.0;
    private double _lastSyncCamX = double.NaN;
    private double _lastSyncCamY = double.NaN;
    private double _velX;
    private double _velY;
    private double _driftDirX = 0.848;
    private double _driftDirY = 0.530;
    private double _driftFactor;
    private bool _isPointerInside;
    private bool _isPointerDown;
    private bool _isDragging;
    private bool _stoppedFastGlide;
    private bool _hasPendingDrag;
    private bool _inertiaActive;
    private bool _renderLoopActive;
    private double _totalDragDist;
    private double _appliedDragX;
    private double _appliedDragY;
    private double _pendingDragX;
    private double _pendingDragY;
    private Point _pressPoint;
    private Point _lastRawPoint;
    private int _sampleHead;
    private int _sampleCount;
    private long _lastRenderTicks;
    private long _lastHoverMoveTicks;
    private long _lastInteractEndTicks;
    private int _visitedRegionCounter;
    private bool _transitionPaused;

    public InfiniteAlbumWall()
    {
        ClipToBounds = true;
        Background = Brushes.Transparent;
        Cursor = Cursors.Hand;

        // 单一 GPU 世界图层承载全部 1:1 唱片封套，拖移仅更新 1 个平移矩阵并关闭子树命中测试
        _worldLayer = new Canvas { IsHitTestVisible = false, RenderTransform = _worldTransform };
        Children.Add(_worldLayer);

        // 桌面端悬停轻浮胶囊：静置时整面专辑墙 100% 纯净无字，悬停某张封面时在左下角轻柔呈现专辑名与歌手
        (_hoverCaptionPill, _hoverCaptionTitle, _hoverCaptionSub) = BuildHoverCaptionPill();
        Children.Add(_hoverCaptionPill);

        SizeChanged += (_, _) =>
        {
            PositionHoverCaption();
            SyncVisibleTiles(force: true);
            UpdateAutoDriftLoop();
        };
        Loaded += (_, _) =>
        {
            AttachHostWindow();
            PositionHoverCaption();
            SyncVisibleTiles(force: true);
            UpdateAutoDriftLoop();
        };
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible)
            {
                SyncVisibleTiles(force: true);
                UpdateAutoDriftLoop();
            }
            else
            {
                StopRenderLoop();
                ReleaseOffscreenTiles();
            }
        };
        Unloaded += (_, _) =>
        {
            DetachHostWindow();
            StopRenderLoop();
            ReleaseOffscreenTiles();
        };
    }

    /// 按最近拖拽/滑行速度归一化新的自动缓慢漂移方向；速度过低时保留原方向。
    public static (double X, double Y) ComputeDriftDirection(double vx, double vy, double fallbackX, double fallbackY)
    {
        var speed = Math.Sqrt(vx * vx + vy * vy);
        return speed > 20.0 ? (vx / speed, vy / speed) : (fallbackX, fallbackY);
    }

    /// 严格区分点击与拖拽：任何触发过拖动、累计路径超阈值、起止位移超阈值或用于急停高速滑行的点按均不进入专辑。
    public static bool ShouldTreatAsClick(
        bool wasDragging,
        bool stoppedFastGlide,
        double totalDragDistance,
        Point pressPoint,
        Point releasePoint)
    {
        if (wasDragging || stoppedFastGlide || totalDragDistance >= DragThresholdPx) return false;
        var dx = releasePoint.X - pressPoint.X;
        var dy = releasePoint.Y - pressPoint.Y;
        return dx * dx + dy * dy < DragThresholdPx * DragThresholdPx;
    }

    public void ResetViewAndReseed()
    {
        _inertiaActive = false;
        _velX = 0;
        _velY = 0;
        StopRenderLoop();
        ClearHoverTile();
        _camX = 36.0;
        _camY = -108.0;
        _assignedAlbums.Clear();
        _visitedRegions.Clear();
        _visitedRegionCounter = 0;
        ClearActiveVisuals();
        SyncVisibleTiles(force: true);
        UpdateAutoDriftLoop();
    }

    private static void OnItemsSourceChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is not InfiniteAlbumWall wall) return;
        if (wall._subscribed is not null) wall._subscribed.CollectionChanged -= wall.OnCollectionChanged;
        wall._subscribed = e.NewValue as ObservableCollection<AlbumItem>;
        if (wall._subscribed is not null) wall._subscribed.CollectionChanged += wall.OnCollectionChanged;
        wall._assignedAlbums.Clear();
        wall.ClearActiveVisuals();
        wall.SyncVisibleTiles(force: true);
        wall.UpdateAutoDriftLoop();
    }

    private static void OnLayoutSeedChanged(DependencyObject d, DependencyPropertyChangedEventArgs e)
    {
        if (d is InfiniteAlbumWall wall) wall.ResetViewAndReseed();
    }

    private void OnCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        if (e.Action is NotifyCollectionChangedAction.Reset
            or NotifyCollectionChangedAction.Remove
            or NotifyCollectionChangedAction.Replace)
        {
            _assignedAlbums.Clear();
            ClearActiveVisuals();
        }
        SyncVisibleTiles(force: true);
        UpdateAutoDriftLoop();
    }

    protected override void OnMouseEnter(MouseEventArgs e)
    {
        base.OnMouseEnter(e);
        _isPointerInside = true;
        _lastHoverMoveTicks = Stopwatch.GetTimestamp();
    }

    protected override void OnMouseLeftButtonDown(MouseButtonEventArgs e)
    {
        base.OnMouseLeftButtonDown(e);
        if (_transitionPaused) return;
        _stoppedFastGlide = _inertiaActive && Math.Sqrt(_velX * _velX + _velY * _velY) > 100.0;
        _inertiaActive = false;
        _driftFactor = 0;
        _velX = 0;
        _velY = 0;
        StopRenderLoop();

        var pt = e.GetPosition(this);
        _isPointerDown = true;
        _isDragging = false;
        _hasPendingDrag = false;
        _totalDragDist = 0;
        _pressPoint = pt;
        _lastRawPoint = pt;
        _appliedDragX = pt.X;
        _appliedDragY = pt.Y;
        _pendingDragX = pt.X;
        _pendingDragY = pt.Y;
        _pressedAlbum = FindAlbumAtViewportPoint(pt);
        _sampleHead = 0;
        _sampleCount = 0;
        PushDragSample(Stopwatch.GetTimestamp(), pt.X, pt.Y);

        CaptureMouse();
        e.Handled = true;
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (_transitionPaused) return;
        var pos = e.GetPosition(this);

        if (!_isPointerDown)
        {
            _isPointerInside = true;
            _lastHoverMoveTicks = Stopwatch.GetTimestamp();
            if (!_inertiaActive) UpdateHoverTile(pos);
            return;
        }

        var stepDx = pos.X - _lastRawPoint.X;
        var stepDy = pos.Y - _lastRawPoint.Y;
        _lastRawPoint = pos;
        _totalDragDist += Math.Sqrt(stepDx * stepDx + stepDy * stepDy);

        if (!_isDragging)
        {
            var dx = pos.X - _pressPoint.X;
            var dy = pos.Y - _pressPoint.Y;
            if (_totalDragDist < DragThresholdPx && dx * dx + dy * dy < DragThresholdPx * DragThresholdPx)
            {
                return;
            }
            _isDragging = true;
            _appliedDragX = pos.X;
            _appliedDragY = pos.Y;
            ClearHoverTile();
            Cursor = Cursors.SizeAll;
            EnsureRenderLoop();
        }

        _pendingDragX = pos.X;
        _pendingDragY = pos.Y;
        _hasPendingDrag = true;
        PushDragSample(Stopwatch.GetTimestamp(), pos.X, pos.Y);
        e.Handled = true;
    }

    protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
    {
        base.OnMouseLeftButtonUp(e);
        if (_transitionPaused || !_isPointerDown) return;

        var releasePt = e.GetPosition(this);
        if (_isDragging)
        {
            _pendingDragX = releasePt.X;
            _pendingDragY = releasePt.Y;
            _hasPendingDrag = true;
            FlushPendingDrag();
            PushDragSample(Stopwatch.GetTimestamp(), releasePt.X, releasePt.Y);
        }

        // 先完整快照拖拽状态，再调用 ReleaseMouseCapture（后者会同步触发 OnLostMouseCapture 重置字段）
        var wasDragging = _isDragging;
        var totalMoved = _totalDragDist;
        var pressPt = _pressPoint;
        var pressedAlbum = _pressedAlbum;
        var stoppedFastGlide = _stoppedFastGlide;
        var (vx, vy) = wasDragging ? ComputeReleaseVelocity(Stopwatch.GetTimestamp()) : (0.0, 0.0);

        _isPointerDown = false;
        _isDragging = false;
        _hasPendingDrag = false;
        _pressedAlbum = null;
        ReleaseMouseCapture();
        Cursor = Cursors.Hand;

        if (ShouldTreatAsClick(wasDragging, stoppedFastGlide, totalMoved, pressPt, releasePt))
        {
            var clicked = FindAlbumAtViewportPoint(releasePt);
            if (clicked is not null && pressedAlbum is not null && ReferenceEquals(clicked, pressedAlbum))
            {
                AlbumClicked?.Invoke(this, clicked);
            }
            e.Handled = true;
            return;
        }

        if (wasDragging && Math.Sqrt(vx * vx + vy * vy) > 55.0)
        {
            (_driftDirX, _driftDirY) = ComputeDriftDirection(vx, vy, _driftDirX, _driftDirY);
            _velX = vx;
            _velY = vy;
            _inertiaActive = true;
            EnsureRenderLoop();
        }
        else
        {
            if (wasDragging)
            {
                var dragDx = -(releasePt.X - pressPt.X);
                var dragDy = -(releasePt.Y - pressPt.Y);
                (_driftDirX, _driftDirY) = ComputeDriftDirection(dragDx * 4.0, dragDy * 4.0, _driftDirX, _driftDirY);
            }
            _lastInteractEndTicks = Stopwatch.GetTimestamp();
            UpdateAutoDriftLoop();
        }
        e.Handled = true;
    }

    protected override void OnMouseLeave(MouseEventArgs e)
    {
        base.OnMouseLeave(e);
        _isPointerInside = false;
        if (!_isPointerDown) ClearHoverTile();
    }

    protected override void OnLostMouseCapture(MouseEventArgs e)
    {
        base.OnLostMouseCapture(e);
        _isPointerDown = false;
        _isDragging = false;
        _hasPendingDrag = false;
        _pressedAlbum = null;
        Cursor = Cursors.Hand;
        if (!_inertiaActive) UpdateAutoDriftLoop();
    }

    protected override void OnPreviewMouseWheel(MouseWheelEventArgs e)
    {
        base.OnPreviewMouseWheel(e);
        if (_transitionPaused) return;
        if (ItemsSource is null || ItemsSource.Count == 0) return;
        ClearHoverTile();
        _driftFactor = 0;
        var delta = -e.Delta * 2.6;
        if ((Keyboard.Modifiers & ModifierKeys.Shift) != 0)
        {
            _velX = Math.Clamp(_velX + delta, -2800.0, 2800.0);
        }
        else
        {
            _velY = Math.Clamp(_velY + delta, -2800.0, 2800.0);
        }
        (_driftDirX, _driftDirY) = ComputeDriftDirection(_velX, _velY, _driftDirX, _driftDirY);
        _inertiaActive = true;
        EnsureRenderLoop();
        e.Handled = true;
    }

    private void PushDragSample(long ticks, double x, double y)
    {
        _samples[_sampleHead] = new DragSample(ticks, x, y);
        _sampleHead = (_sampleHead + 1) % _samples.Length;
        if (_sampleCount < _samples.Length) _sampleCount++;
    }

    private (double Vx, double Vy) ComputeReleaseVelocity(long nowTicks)
    {
        if (_sampleCount < 2) return (0, 0);
        var freq = (double)Stopwatch.Frequency;
        var newestIdx = (_sampleHead - 1 + _samples.Length) % _samples.Length;
        var newest = _samples[newestIdx];
        if ((nowTicks - newest.Ticks) / freq > 0.10) return (0, 0);

        DragSample? anchor = null;
        for (var i = 1; i < _sampleCount; i++)
        {
            var idx = (_sampleHead - 1 - i + _samples.Length * 2) % _samples.Length;
            var candidate = _samples[idx];
            var age = (newest.Ticks - candidate.Ticks) / freq;
            if (age > 0.095) break;
            anchor = candidate;
            if (age >= 0.032) break;
        }
        if (anchor is null) return (0, 0);
        var dt = (newest.Ticks - anchor.Value.Ticks) / freq;
        if (dt < 0.004) return (0, 0);
        var vx = Math.Clamp(-(newest.X - anchor.Value.X) / dt, -3400.0, 3400.0);
        var vy = Math.Clamp(-(newest.Y - anchor.Value.Y) / dt, -3400.0, 3400.0);
        return (vx, vy);
    }

    private void EnsureRenderLoop()
    {
        if (_transitionPaused || _renderLoopActive) return;
        _renderLoopActive = true;
        _lastRenderTicks = Stopwatch.GetTimestamp();
        CompositionTarget.Rendering += OnRenderFrame;
    }

    private void StopRenderLoop()
    {
        if (!_renderLoopActive) return;
        _renderLoopActive = false;
        CompositionTarget.Rendering -= OnRenderFrame;
    }

    private void FlushPendingDrag()
    {
        if (!_hasPendingDrag) return;
        _camX -= _pendingDragX - _appliedDragX;
        _camY -= _pendingDragY - _appliedDragY;
        _appliedDragX = _pendingDragX;
        _appliedDragY = _pendingDragY;
        _hasPendingDrag = false;
        ApplyCameraTransform();
        SyncVisibleTiles(force: false);
    }

    private void AttachHostWindow()
    {
        var win = Window.GetWindow(this);
        if (ReferenceEquals(win, _hostWindow)) return;
        DetachHostWindow();
        _hostWindow = win;
        if (_hostWindow is not null) _hostWindow.StateChanged += OnHostWindowStateChanged;
    }

    private void DetachHostWindow()
    {
        if (_hostWindow is null) return;
        _hostWindow.StateChanged -= OnHostWindowStateChanged;
        _hostWindow = null;
    }

    private void OnHostWindowStateChanged(object? sender, EventArgs e) => UpdateAutoDriftLoop();

    private bool ShouldRunAutoDrift() =>
        !_transitionPaused &&
        IsLoaded && IsVisible && ItemsSource is { Count: > 0 } &&
        ActualWidth > 1.0 && ActualHeight > 1.0 &&
        _hostWindow?.WindowState != WindowState.Minimized;

    private void UpdateAutoDriftLoop()
    {
        if (!_transitionPaused && (_isDragging || _inertiaActive || ShouldRunAutoDrift()))
        {
            EnsureRenderLoop();
        }
        else
        {
            StopRenderLoop();
        }
    }

    private void OnRenderFrame(object? sender, EventArgs e)
    {
        if (_transitionPaused)
        {
            StopRenderLoop();
            return;
        }
        var now = Stopwatch.GetTimestamp();
        var dt = Math.Clamp((now - _lastRenderTicks) / (double)Stopwatch.Frequency, 0.001, 0.05);
        _lastRenderTicks = now;

        if (_isPointerDown && _isDragging)
        {
            FlushPendingDrag();
            return;
        }

        if (_inertiaActive)
        {
            _camX += _velX * dt;
            _camY += _velY * dt;
            var damp = Math.Exp(-3.8 * dt);
            _velX *= damp;
            _velY *= damp;
            ApplyCameraTransform();
            SyncVisibleTiles(force: false);

            var speed = Math.Sqrt(_velX * _velX + _velY * _velY);
            if (speed < AutoDriftSpeedPx * 1.15)
            {
                (_driftDirX, _driftDirY) = ComputeDriftDirection(_velX, _velY, _driftDirX, _driftDirY);
                _velX = 0;
                _velY = 0;
                _inertiaActive = false;
                _driftFactor = _isPointerInside ? 0.25 : 1.0;
                if (!ShouldRunAutoDrift()) StopRenderLoop();
            }
            return;
        }

        if (!ShouldRunAutoDrift())
        {
            StopRenderLoop();
            return;
        }

        var freq = (double)Stopwatch.Frequency;
        var idleAfterInteract = (now - _lastInteractEndTicks) / freq >= PostInteractResumeSec;
        var hoverAllowsDrift = !_isPointerInside || (now - _lastHoverMoveTicks) / freq >= HoverResumeIdleSec;
        var targetFactor = !_isPointerDown && idleAfterInteract && hoverAllowsDrift ? 1.0 : 0.0;
        _driftFactor += (targetFactor - _driftFactor) * (1.0 - Math.Exp(-3.2 * dt));

        if (_driftFactor > 0.002)
        {
            if (_driftFactor > 0.35) ClearHoverTile();
            _camX += _driftDirX * AutoDriftSpeedPx * _driftFactor * dt;
            _camY += _driftDirY * AutoDriftSpeedPx * _driftFactor * dt;
            ApplyCameraTransform();
            SyncVisibleTiles(force: false);
        }
    }

    private void ApplyCameraTransform()
    {
        _worldTransform.X = -_camX;
        _worldTransform.Y = -_camY;
    }
}
