// 无限二维无圆角专辑墙分块拼贴与虚拟化渲染层：6×6 零空洞随机矩形生成、互质排布、懒裁剪与 GPU 位图缓存磁贴池。

using System.Collections.ObjectModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.Views.Shell;

public sealed partial class InfiniteAlbumWall
{
    private static readonly SolidColorBrush BadgeBg = FreezeBrush(0xA0, 0x0A, 0x0B, 0x10);
    private static readonly SolidColorBrush TitleInk = FreezeBrush(0xFC, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush SubInk = FreezeBrush(0xC2, 0xFF, 0xFF, 0xFF);
    private static readonly LinearGradientBrush BottomScrimBrush = CreateBottomScrim();
    private static readonly CubicEase HoverEase = CreateFrozenEase();

    /// 生成单个 6×6 区块的零空洞不规则矩形拼贴（混排 2×2、2×1、1×2、1×1，区块边界无缝咬合）。
    public static List<ChunkTile> BuildChunkLayout(int cx, int cy, int seed)
    {
        var occupied = new bool[ChunkCells, ChunkCells];
        var tiles = new List<ChunkTile>(20);
        var idx = 0;

        for (var r = 0; r < ChunkCells; r++)
        {
            for (var c = 0; c < ChunkCells; c++)
            {
                if (occupied[r, c]) continue;
                var can2C = c + 1 < ChunkCells && !occupied[r, c + 1];
                var can2R = r + 1 < ChunkCells && !occupied[r + 1, c];
                var can2x2 = can2C && can2R && !occupied[r + 1, c + 1];

                var h = MixHash(cx, cy, idx++, seed);
                var bucket = (int)(h % 100u);
                var cSpan = 1;
                var rSpan = 1;
                if (bucket < 22 && can2x2) { cSpan = 2; rSpan = 2; }
                else if (bucket < 46 && can2C) { cSpan = 2; rSpan = 1; }
                else if (bucket < 64 && can2R) { cSpan = 1; rSpan = 2; }

                for (var dr = 0; dr < rSpan; dr++)
                {
                    for (var dc = 0; dc < cSpan; dc++) occupied[r + dr, c + dc] = true;
                }
                tiles.Add(new ChunkTile(c, r, cSpan, rSpan));
            }
        }
        return tiles;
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

        var minCx = (int)Math.Floor((_camX - OverscanPx) / ChunkSpanPx);
        var maxCx = (int)Math.Floor((_camX + vw + OverscanPx) / ChunkSpanPx);
        var minCy = (int)Math.Floor((_camY - OverscanPx) / ChunkSpanPx);
        var maxCy = (int)Math.Floor((_camY + vh + OverscanPx) / ChunkSpanPx);
        var newlyDiscoveredChunks = 0;

        for (var cy = minCy; cy <= maxCy; cy++)
        {
            for (var cx = minCx; cx <= maxCx; cx++)
            {
                if (_visitedChunks.Add((cx, cy))) newlyDiscoveredChunks++;
                var layout = GetChunkLayout(cx, cy);
                var chunkOriginX = cx * ChunkSpanPx;
                var chunkOriginY = cy * ChunkSpanPx;

                for (var i = 0; i < layout.Count; i++)
                {
                    var t = layout[i];
                    var worldX = chunkOriginX + t.Col * CellStep;
                    var worldY = chunkOriginY + t.Row * CellStep;
                    var w = t.ColSpan * CellSize + (t.ColSpan - 1) * TileGap;
                    var h = t.RowSpan * CellSize + (t.RowSpan - 1) * TileGap;
                    var screenX = worldX - _camX;
                    var screenY = worldY - _camY;

                    if (screenX + w < -OverscanPx || screenX > vw + OverscanPx ||
                        screenY + h < -OverscanPx || screenY > vh + OverscanPx)
                    {
                        continue;
                    }

                    var key = new TileKey(cx, cy, i);
                    _neededScratch.Add(key);
                    if (!_activeTiles.TryGetValue(key, out var tv))
                    {
                        tv = RentTileVisual();
                        BindTileVisual(tv, ResolveAlbumForTile(key, items), worldX, worldY, w, h);
                        _activeTiles[key] = tv;
                    }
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
                if (ReferenceEquals(_hoveredTile, tv)) _hoveredTile = null;
                RecycleOrDisposeTile(tv);
            }
        }

        if (newlyDiscoveredChunks > 0)
        {
            _visitedChunkCounter += newlyDiscoveredChunks;
            if (_visitedChunkCounter >= 2)
            {
                _visitedChunkCounter = 0;
                ExploreMoreRequested?.Invoke(this, EventArgs.Empty);
            }
        }
    }

    private List<ChunkTile> GetChunkLayout(int cx, int cy)
    {
        if (!_chunkCache.TryGetValue((cx, cy), out var layout))
        {
            layout = BuildChunkLayout(cx, cy, LayoutSeed);
            if (_chunkCache.Count > 96) _chunkCache.Clear();
            _chunkCache[(cx, cy)] = layout;
        }
        return layout;
    }

    private AlbumItem ResolveAlbumForTile(TileKey key, ObservableCollection<AlbumItem> items)
    {
        if (_assignedAlbums.TryGetValue(key, out var existing)) return existing;
        var count = items.Count;
        var chunkHash = MixHash(key.Cx, key.Cy, 0x1F, LayoutSeed ^ 0x51F2A9);
        var start = (int)(chunkHash % (uint)count);
        var step = FindCoprimeStep(count, (int)((chunkHash >> 8) % (uint)Math.Max(1, count)) | 1);
        var idx = (int)(((long)start + (long)key.Index * step) % count);
        var picked = items[idx];
        if (_assignedAlbums.Count > 600) _assignedAlbums.Clear();
        _assignedAlbums[key] = picked;
        return picked;
    }

    private static int FindCoprimeStep(int count, int candidate)
    {
        if (count <= 2) return 1;
        var step = Math.Clamp(candidate % count, 1, count - 1);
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
        RenderOptions.SetBitmapScalingMode(img, BitmapScalingMode.Linear);
        ArtworkImageHelper.SetDecodeWidth(img, 240);

        var scrim = new Border { VerticalAlignment = VerticalAlignment.Bottom, Height = 62, Background = BottomScrimBrush };
        var title = new TextBlock { FontSize = 13, FontWeight = FontWeights.Bold, Foreground = TitleInk, TextTrimming = TextTrimming.CharacterEllipsis };
        var sub = new TextBlock { FontSize = 10.5, Foreground = SubInk, Margin = new Thickness(0, 1.5, 0, 0), TextTrimming = TextTrimming.CharacterEllipsis };
        var labels = new StackPanel { VerticalAlignment = VerticalAlignment.Bottom, Margin = new Thickness(10, 0, 10, 8) };
        labels.Children.Add(title);
        labels.Children.Add(sub);

        var srcText = new TextBlock { FontSize = 9.5, FontWeight = FontWeights.SemiBold, Foreground = TitleInk };
        var badge = new Border
        {
            HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Top,
            Margin = new Thickness(0, 7, 7, 0), Padding = new Thickness(6, 2, 6, 2),
            CornerRadius = new CornerRadius(0), Background = BadgeBg, Child = srcText
        };

        var inner = new Grid();
        inner.Children.Add(img);
        inner.Children.Add(scrim);
        inner.Children.Add(badge);
        inner.Children.Add(labels);

        // GPU 位图缓存单张画框：平移与悬停缩放均直接贴合已烘焙纹理，彻底零文本/渐变重栅格化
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

        return new TileVisual
        {
            Root = root, BodyBorder = body, CoverImage = img, BodyScale = bodyScale,
            TitleText = title, SubtitleText = sub, SourceBadge = badge, SourceText = srcText
        };
    }

    private static void BindTileVisual(TileVisual tv, AlbumItem album, double worldX, double worldY, double w, double h)
    {
        tv.BoundAlbum = album;
        tv.WorldX = worldX;
        tv.WorldY = worldY;
        tv.Width = w;
        tv.Height = h;
        tv.Root.Width = w;
        tv.Root.Height = h;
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
        tv.TitleText.Text = album.Name;
        tv.SubtitleText.Text = album.SubtitleLine;
        var showBadge = album.ShowSourceBadge && !string.IsNullOrWhiteSpace(album.SourceShortName);
        tv.SourceBadge.Visibility = showBadge ? Visibility.Visible : Visibility.Collapsed;
        tv.SourceText.Text = album.SourceShortName;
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

    private TileVisual? FindTileAtViewportPoint(Point pt)
    {
        var wx = pt.X + _camX;
        var wy = pt.Y + _camY;
        foreach (var tv in _activeTiles.Values)
        {
            if (wx >= tv.WorldX && wx <= tv.WorldX + tv.Width &&
                wy >= tv.WorldY && wy <= tv.WorldY + tv.Height)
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
        if (hit is null) return;
        _hoveredTile = hit;
        AnimateTileScale(hit, 1.045, 220);
    }

    private void ClearHoverTile()
    {
        if (_hoveredTile is null) return;
        AnimateTileScale(_hoveredTile, 1.0, 180);
        _hoveredTile = null;
    }

    private static void AnimateTileScale(TileVisual tv, double target, int ms)
    {
        var anim = new DoubleAnimation(target, TimeSpan.FromMilliseconds(ms)) { EasingFunction = HoverEase };
        tv.BodyScale.BeginAnimation(ScaleTransform.ScaleXProperty, anim);
        tv.BodyScale.BeginAnimation(ScaleTransform.ScaleYProperty, anim);
    }

    private static CubicEase CreateFrozenEase()
    {
        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        ease.Freeze();
        return ease;
    }

    private static LinearGradientBrush CreateBottomScrim()
    {
        var b = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        b.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0x07, 0x08, 0x0C), 0.0));
        b.GradientStops.Add(new GradientStop(Color.FromArgb(0x64, 0x07, 0x08, 0x0C), 0.45));
        b.GradientStops.Add(new GradientStop(Color.FromArgb(0xC6, 0x07, 0x08, 0x0C), 1.0));
        b.Freeze();
        return b;
    }
}
