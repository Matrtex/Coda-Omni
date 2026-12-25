// 无限 1:1 纯直角零缝隙错行唱片墙排布与渲染层：黄金比例错行、邻域无重晶格映射、纯封面磁贴池与悬停信息胶囊。

using System.Collections.ObjectModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public sealed partial class InfiniteAlbumWall
{
    private static readonly SolidColorBrush SeamBorderBrush = FreezeBrush(0x14, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush HoverPillBg = FreezeBrush(0xDC, 0x10, 0x11, 0x16);
    private static readonly SolidColorBrush HoverPillBorder = FreezeBrush(0x28, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush HoverTitleInk = FreezeBrush(0xFC, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush HoverSubInk = FreezeBrush(0xB8, 0xFF, 0xFF, 0xFF);
    private static readonly CubicEase HoverEase = CreateFrozenEase();

    /// 计算第 row 行的确定性黄金比例水平错行偏移（px），使相邻行形成实体唱片墙有机错缝。
    public static double ComputeRowOffsetX(int row, int seed, double tileSize = TileSizePx)
    {
        var raw = row * RowStaggerRatio + seed * 0.2718281828;
        var frac = raw - Math.Floor(raw);
        return frac * tileSize;
    }

    /// 二维互质晶格映射：保证任意相邻水平与错行上下接触的 1:1 封面在池大小 ≥ 12 时零重复。
    public static int ResolveAlbumWallIndex(int row, int col, int seed, int itemCount)
    {
        if (itemCount <= 1) return 0;
        var baseOffset = PositiveMod((int)(MixHash(seed, 0x51F2A9, 1, 7) % (uint)itemCount), itemCount);
        var colStep = FindCoprimeStep(itemCount, (int)(MixHash(seed, 19, 3, 11) % (uint)itemCount) | 1);
        var rowMultiplier = PickRowMultiplier(itemCount, seed);
        var rowStep = PositiveMod((long)rowMultiplier * colStep, itemCount);
        var raw = baseOffset + (long)col * colStep + (long)row * rowStep;
        return PositiveMod(raw, itemCount);
    }

    private const int MaxRecyclePoolSize = 24;

    private void SyncVisibleTiles(bool force)
    {
        if (!IsVisible)
        {
            ReleaseOffscreenTiles();
            return;
        }
        var items = ItemsSource;
        var vw = ActualWidth;
        var vh = ActualHeight;
        if (items is null || items.Count == 0 || vw <= 1.0 || vh <= 1.0)
        {
            ClearActiveVisuals();
            return;
        }

        ApplyCameraTransform();
        if (!force && !double.IsNaN(_lastSyncCamX) &&
            Math.Abs(_camX - _lastSyncCamX) < SyncThresholdPx &&
            Math.Abs(_camY - _lastSyncCamY) < SyncThresholdPx)
        {
            return;
        }

        _lastSyncCamX = _camX;
        _lastSyncCamY = _camY;
        _neededScratch.Clear();

        var minRow = (int)Math.Floor((_camY - OverscanPx) / TileSizePx);
        var maxRow = (int)Math.Floor((_camY + vh + OverscanPx) / TileSizePx);
        var newlyDiscoveredRegions = 0;

        for (var row = minRow; row <= maxRow; row++)
        {
            var rowOffset = ComputeRowOffsetX(row, LayoutSeed, TileSizePx);
            var minCol = (int)Math.Floor((_camX - OverscanPx - rowOffset) / TileSizePx);
            var maxCol = (int)Math.Floor((_camX + vw + OverscanPx - rowOffset) / TileSizePx);
            var worldY = row * TileSizePx;
            var ry = FloorDiv(row, ExploreChunkSpan);

            for (var col = minCol; col <= maxCol; col++)
            {
                if (_visitedRegions.Add((FloorDiv(col, ExploreChunkSpan), ry))) newlyDiscoveredRegions++;
                var worldX = col * TileSizePx + rowOffset;
                var key = new TileKey(row, col);
                _neededScratch.Add(key);

                if (!_activeTiles.TryGetValue(key, out var tv))
                {
                    tv = RentTileVisual();
                    BindTileVisual(tv, ResolveAlbumForTile(key, items), worldX, worldY, TileSizePx);
                    _activeTiles[key] = tv;
                }
            }
        }

        if (_activeTiles.Count > _neededScratch.Count)
        {
            _removeScratch.Clear();
            foreach (var key in _activeTiles.Keys)
            {
                if (!_neededScratch.Contains(key)) _removeScratch.Add(key);
            }
            for (var i = 0; i < _removeScratch.Count; i++)
            {
                var key = _removeScratch[i];
                var tv = _activeTiles[key];
                _activeTiles.Remove(key);
                if (ReferenceEquals(_hoveredTile, tv)) ClearHoverTile();
                RecycleOrDisposeTile(tv);
            }
        }

        if (newlyDiscoveredRegions > 0)
        {
            _visitedRegionCounter += newlyDiscoveredRegions;
            if (_visitedRegionCounter >= 3)
            {
                _visitedRegionCounter = 0;
                ExploreMoreRequested?.Invoke(this, EventArgs.Empty);
            }
        }
    }

    private AlbumItem ResolveAlbumForTile(TileKey key, ObservableCollection<AlbumItem> items)
    {
        if (_assignedAlbums.TryGetValue(key, out var existing)) return existing;
        var idx = ResolveAlbumWallIndex(key.Row, key.Col, LayoutSeed, items.Count);
        var picked = items[idx];
        if (_assignedAlbums.Count > 600) _assignedAlbums.Clear();
        _assignedAlbums[key] = picked;
        return picked;
    }

    private TileVisual RentTileVisual()
    {
        if (_recyclePool.Count > 0)
        {
            var recycled = _recyclePool.Pop();
            recycled.Root.Visibility = Visibility.Visible;
            return recycled;
        }

        var bodyScale = new ScaleTransform(1.0, 1.0);
        var img = new Image { Stretch = Stretch.UniformToFill };
        RenderOptions.SetBitmapScalingMode(img, BitmapScalingMode.HighQuality);
        ArtworkImageHelper.SetDecodeWidth(img, 280);

        // 极简纯唱片封面：零文字、零暗角渐变、零平台角标，仅留 0.5px 极细封套边线
        var inner = new Grid();
        inner.Children.Add(img);
        inner.Children.Add(new Border
        {
            BorderBrush = SeamBorderBrush,
            BorderThickness = new Thickness(0.5),
            IsHitTestVisible = false
        });

        var body = new Border
        {
            CornerRadius = new CornerRadius(0),
            RenderTransformOrigin = new Point(0.5, 0.5),
            RenderTransform = bodyScale,
            CacheMode = new BitmapCache { EnableClearType = false, RenderAtScale = 1.0, SnapsToDevicePixels = false },
            Child = inner
        };
        body.SetResourceReference(Border.BackgroundProperty, "InputBgBrush");

        var root = new Grid { ClipToBounds = true };
        root.Children.Add(body);
        _worldLayer.Children.Add(root);

        return new TileVisual { Root = root, BodyBorder = body, CoverImage = img, BodyScale = bodyScale };
    }

    private static void BindTileVisual(TileVisual tv, AlbumItem album, double worldX, double worldY, double size)
    {
        tv.BoundAlbum = album;
        tv.WorldX = worldX;
        tv.WorldY = worldY;
        tv.Size = size;
        tv.Root.Width = size;
        tv.Root.Height = size;
        SetLeft(tv.Root, worldX);
        SetTop(tv.Root, worldY);

        tv.BodyScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
        tv.BodyScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
        tv.BodyScale.ScaleX = 1.0;
        tv.BodyScale.ScaleY = 1.0;

        if (!string.Equals(tv.BoundCoverUrl, album.CoverUrl, StringComparison.Ordinal))
        {
            tv.BoundCoverUrl = album.CoverUrl;
            ArtworkImageHelper.SetCoverUrl(tv.CoverImage, album.CoverUrl);
        }
    }

    private void RecycleOrDisposeTile(TileVisual tv)
    {
        tv.BoundAlbum = null;
        tv.BoundCoverUrl = null;
        tv.CoverImage.Source = null;
        if (_recyclePool.Count < MaxRecyclePoolSize)
        {
            tv.Root.Visibility = Visibility.Collapsed;
            _recyclePool.Push(tv);
            return;
        }
        tv.BodyBorder.CacheMode = null;
        _worldLayer.Children.Remove(tv.Root);
    }

    private void ClearActiveVisuals()
    {
        ClearHoverTile();
        foreach (var tv in _activeTiles.Values)
        {
            RecycleOrDisposeTile(tv);
        }
        _activeTiles.Clear();
        _lastSyncCamX = double.NaN;
        _lastSyncCamY = double.NaN;
    }

    private TileVisual? FindTileAtViewportPoint(Point pt)
    {
        var wx = pt.X + _camX;
        var wy = pt.Y + _camY;
        foreach (var tv in _activeTiles.Values)
        {
            if (wx >= tv.WorldX && wx <= tv.WorldX + tv.Size &&
                wy >= tv.WorldY && wy <= tv.WorldY + tv.Size)
            {
                return tv;
            }
        }
        return null;
    }

    private AlbumItem? FindAlbumAtViewportPoint(Point pt) => FindTileAtViewportPoint(pt)?.BoundAlbum;

    private void UpdateHoverTile(Point pt)
    {
        var hit = FindTileAtViewportPoint(pt);
        if (ReferenceEquals(hit, _hoveredTile)) return;
        ClearHoverTile();
        if (hit is null || hit.BoundAlbum is null) return;
        _hoveredTile = hit;
        AnimateTileScale(hit, 1.045, 220);
        ShowHoverCaption(hit.BoundAlbum);
    }

    private void ClearHoverTile()
    {
        if (_hoveredTile is null) return;
        AnimateTileScale(_hoveredTile, 1.0, 180);
        _hoveredTile = null;
        HideHoverCaption();
    }

    private void ShowHoverCaption(AlbumItem album)
    {
        _hoverCaptionTitle.Text = album.Name;
        _hoverCaptionSub.Text = album.SubtitleLine;
        _hoverCaptionPill.Visibility = Visibility.Visible;
        PositionHoverCaption();
        var anim = new DoubleAnimation(1.0, TimeSpan.FromMilliseconds(160)) { EasingFunction = HoverEase };
        _hoverCaptionPill.BeginAnimation(OpacityProperty, anim);
    }

    private void HideHoverCaption()
    {
        var anim = new DoubleAnimation(0.0, TimeSpan.FromMilliseconds(140)) { EasingFunction = HoverEase };
        _hoverCaptionPill.BeginAnimation(OpacityProperty, anim);
    }

    private void PositionHoverCaption()
    {
        if (ActualHeight <= 1.0) return;
        SetLeft(_hoverCaptionPill, 24.0);
        SetTop(_hoverCaptionPill, Math.Max(110.0, ActualHeight - 78.0));
    }

    private static (Border Pill, TextBlock Title, TextBlock Sub) BuildHoverCaptionPill()
    {
        var title = new TextBlock
        {
            FontSize = 13,
            FontWeight = FontWeights.SemiBold,
            Foreground = HoverTitleInk,
            MaxWidth = 320,
            TextTrimming = TextTrimming.CharacterEllipsis
        };
        var sub = new TextBlock
        {
            FontSize = 11,
            Foreground = HoverSubInk,
            MaxWidth = 320,
            Margin = new Thickness(0, 1.5, 0, 0),
            TextTrimming = TextTrimming.CharacterEllipsis
        };
        var stack = new StackPanel();
        stack.Children.Add(title);
        stack.Children.Add(sub);

        var pill = new Border
        {
            Background = HoverPillBg,
            BorderBrush = HoverPillBorder,
            BorderThickness = new Thickness(0.75),
            CornerRadius = new CornerRadius(14),
            Padding = new Thickness(14, 8, 14, 8),
            Opacity = 0.0,
            IsHitTestVisible = false,
            Child = stack
        };
        Panel.SetZIndex(pill, 16);
        return (pill, title, sub);
    }

    private static void AnimateTileScale(TileVisual tv, double target, int ms)
    {
        var anim = new DoubleAnimation(target, TimeSpan.FromMilliseconds(ms)) { EasingFunction = HoverEase };
        tv.BodyScale.BeginAnimation(ScaleTransform.ScaleXProperty, anim);
        tv.BodyScale.BeginAnimation(ScaleTransform.ScaleYProperty, anim);
    }

    private static int PickRowMultiplier(int count, int seed)
    {
        if (count <= 3) return 1;
        if (count <= 6) return 2;
        var preferred = 3 + PositiveMod((int)(MixHash(seed, 31, 7, 13) % (uint)Math.Max(1, count - 5)), count - 5);
        for (var tries = 0; tries < count; tries++)
        {
            var k = 3 + ((preferred - 3 + tries) % (count - 5));
            var dbl = (2 * k) % count;
            if (dbl != 0 && dbl != 1 && dbl != count - 1) return k;
        }
        return Math.Min(4, count - 2);
    }

    private static int FindCoprimeStep(int count, int candidate)
    {
        if (count <= 2) return 1;
        var step = Math.Clamp(PositiveMod(candidate, count), 1, count - 1);
        for (var tries = 0; tries < count; tries++)
        {
            if (Gcd(step, count) == 1) return step;
            step = (step + 1) % count;
            if (step == 0) step = 1;
        }
        return 1;
    }

    private static int Gcd(int a, int b)
    {
        while (b != 0) (a, b) = (b, a % b);
        return a;
    }

    private static int PositiveMod(long value, int mod)
    {
        var r = (int)(value % mod);
        return r < 0 ? r + mod : r;
    }

    /// 主题折射波动画期间冻结专辑墙推进与交互，清理进行中的拖拽并保持当前镜头坐标不闪跳。
    public void SetTransitionPaused(bool paused)
    {
        if (_transitionPaused == paused) return;
        _transitionPaused = paused;
        if (paused)
        {
            if (_isDragging) FlushPendingDrag();
            _isPointerDown = false;
            _isDragging = false;
            _hasPendingDrag = false;
            _pressedAlbum = null;
            if (IsMouseCaptured) ReleaseMouseCapture();
            Cursor = Cursors.Hand;
            StopRenderLoop();
            return;
        }
        _lastRenderTicks = System.Diagnostics.Stopwatch.GetTimestamp();
        UpdateAutoDriftLoop();
    }

    private static int FloorDiv(int a, int b) => (int)Math.Floor((double)a / b);

    /// 切离搜索墙或窗口隐藏时彻底卸下所有瓦片 BitmapCache 与封面位图引用，杜绝离屏显存常驻。
    internal void ReleaseOffscreenTiles()
    {
        ClearHoverTile();
        foreach (var tv in _activeTiles.Values)
        {
            tv.BoundAlbum = null;
            tv.BoundCoverUrl = null;
            tv.CoverImage.Source = null;
            tv.BodyBorder.CacheMode = null;
            _worldLayer.Children.Remove(tv.Root);
        }
        _activeTiles.Clear();
        while (_recyclePool.Count > 0)
        {
            var tv = _recyclePool.Pop();
            tv.BoundAlbum = null;
            tv.BoundCoverUrl = null;
            tv.CoverImage.Source = null;
            tv.BodyBorder.CacheMode = null;
            _worldLayer.Children.Remove(tv.Root);
        }
        _lastSyncCamX = double.NaN;
        _lastSyncCamY = double.NaN;
    }

    private static uint MixHash(int x, int y, int i, int seed)
    {
        unchecked
        {
            uint h = (uint)x * 374761393u + (uint)y * 668265263u + (uint)i * 2246822519u + (uint)seed * 3266489917u;
            h ^= h >> 13;
            h *= 1274126177u;
            h ^= h >> 16;
            return h;
        }
    }

    private static SolidColorBrush FreezeBrush(byte a, byte r, byte g, byte b)
    {
        var brush = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        brush.Freeze();
        return brush;
    }

    private static CubicEase CreateFrozenEase()
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        ease.Freeze();
        return ease;
    }
}
