// Windows 纯原生 3D Cover Flow 封面流后台逻辑：稳定槽位复用、预冻结成对倒影材质、空闲预热与 120fps 零卡顿弹簧滑轨。

using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Media.Media3D;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class CoverFlowPageView : UserControl
{
    private sealed class CoverCardItem
    {
        public string Id { get; init; } = string.Empty;
        public string Title { get; init; } = string.Empty;
        public string Subtitle { get; init; } = string.Empty;
        public string? CoverUrl { get; set; }
        public List<SongItem> Songs { get; set; } = new();
        public UserPlaylistItem? SourcePlaylist { get; init; }
        public AlbumItem? SourceAlbum { get; init; }
        public string? FallbackGlyph { get; init; }
    }

    private sealed class CoverSlot3D
    {
        public required ModelVisual3D Visual { get; init; }
        public required GeometryModel3D CoverModel { get; init; }
        public required GeometryModel3D ReflectionModel { get; init; }
        public required AxisAngleRotation3D Rotation { get; init; }
        public required ScaleTransform3D Scale { get; init; }
        public required TranslateTransform3D Translation { get; init; }
        public int BoundItemIndex { get; set; } = -1;
        public string? LoadedCoverUrl { get; set; }
    }

    private const int VisibleRadius = 5;
    private const int SlotCount = VisibleRadius * 2 + 1;
    private const double FloorY = -1.06;
    // 统一 90° 镜面台面基准：封面可视底边与柔化倒影顶边在 VisibleBottomLocalY 零断缝相接（1:1 光学纵横比、z=-0.002 杜绝 Z-fighting）
    private static readonly MeshGeometry3D CoverQuadMesh = CoverFlowTextureBuilder.CreateQuadMesh(-1.14, -1.14, 1.14, 1.14, flipV: false, z: 0.0);
    private static readonly MeshGeometry3D ReflectionQuadMesh = CoverFlowTextureBuilder.CreateQuadMesh(
        -1.14, CoverFlowTextureBuilder.ReflectionBottomLocalY, 1.14, CoverFlowTextureBuilder.VisibleBottomLocalY,
        flipV: true, z: -0.002, vMin: CoverFlowTextureBuilder.ReflectionVMin, vMax: CoverFlowTextureBuilder.ReflectionVMax);

    private const int MaxMaterialCacheEntries = 24;
    private static readonly DiffuseMaterial TransparentMaterial = CreateFrozenTransparentMaterial();
    private readonly List<CoverCardItem> _items = new();
    private readonly List<CoverSlot3D> _slots = new();
    private readonly Dictionary<string, CoverMaterialPair> _materialCache = new(StringComparer.OrdinalIgnoreCase);
    private readonly HashSet<string> _loadingUrls = new(StringComparer.OrdinalIgnoreCase);

    private MainViewModel? _boundVm;
    private MainViewModel? Vm => DataContext as MainViewModel;
    private int _activeIndex;
    private double _visualIndex;
    private int _lastOrderedCenterIdx = int.MinValue;
    private bool _isFlipped;
    private bool _animSubscribed;
    private long _lastRenderTicks;

    public CoverFlowPageView()
    {
        InitializeComponent();
        BuildSceneSlots();
        DataContextChanged += (_, _) => RebindVm();
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible)
            {
                RebindVm();
                RebuildDeck();
                EnsureRenderLoop(true);
            }
            else
            {
                EnsureRenderLoop(false);
                ReleaseOffscreenMaterials();
            }
        };
        Unloaded += (_, _) =>
        {
            EnsureRenderLoop(false);
            ReleaseOffscreenMaterials();
            if (_boundVm is not null) _boundVm.PropertyChanged -= OnVmPropertyChanged;
            _boundVm = null;
        };
    }

    private void RebindVm()
    {
        if (ReferenceEquals(_boundVm, Vm)) return;
        if (_boundVm is not null) _boundVm.PropertyChanged -= OnVmPropertyChanged;
        _boundVm = Vm;
        if (_boundVm is not null) _boundVm.PropertyChanged += OnVmPropertyChanged;
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (Vm is null) return;
        if (e.PropertyName is nameof(MainViewModel.CurrentSong) or nameof(MainViewModel.IsPlaying)
            && _isFlipped && _activeIndex >= 0 && _activeIndex < _items.Count)
        {
            Vm.SyncTrackListPlayingStates(_items[_activeIndex].Songs);
        }
        else if (e.PropertyName is nameof(MainViewModel.IsLoadingHome) or nameof(MainViewModel.IsRefreshingLibrary)
                 or nameof(MainViewModel.HasHomeContentVisibility))
        {
            if (!IsVisible) return;
            if (_items.Count == 0) RebuildDeck();
            UpdateMetaOverlay();
        }
        else if (e.PropertyName is nameof(MainViewModel.UserPlaylists) or nameof(MainViewModel.LibraryCoverUrl))
        {
            RefreshLocalPlaylistCovers();
        }
        else if (e.PropertyName == nameof(MainViewModel.IsLightTheme) && IsVisible)
        {
            RefreshFallbackSlotMaterials();
        }
    }

    /// 本地歌单增删改或自选封面变更时，立即刷新已加载 3D 卡组与槽位材质（未见时等待下次可见重建）。
    public int RefreshLocalPlaylistCovers()
    {
        if (Vm is null) return 0;
        var currentPlaylists = Vm.UserPlaylists.Take(8).ToList();
        var deckPlaylists = _items.Where(i => i.Id.StartsWith("upl-", StringComparison.Ordinal)).ToList();
        if (deckPlaylists.Count != currentPlaylists.Count
            || deckPlaylists.Zip(currentPlaylists).Any(p => p.First.Id != $"upl-{p.Second.PlaylistKey}" || p.First.Title != p.Second.Name))
        {
            if (IsVisible) RebuildDeck();
            return currentPlaylists.Count;
        }
        var updated = 0;
        for (var i = 0; i < _items.Count; i++)
        {
            var item = _items[i];
            if (item.SourcePlaylist is not { } pl) continue;
            var nextUrl = pl.DisplayCoverUrl ?? pl.Songs.FirstOrDefault()?.CoverUrl;
            if (string.Equals(item.CoverUrl, nextUrl, StringComparison.Ordinal)) continue;
            if (!string.IsNullOrEmpty(item.CoverUrl) && item.CoverUrl.StartsWith("data:image/", StringComparison.OrdinalIgnoreCase))
            {
                _materialCache.Remove(item.CoverUrl);
            }
            item.CoverUrl = nextUrl;
            updated++;
            foreach (var slot in _slots)
            {
                if (slot.BoundItemIndex == i)
                {
                    slot.LoadedCoverUrl = null;
                    BindSlotArtwork(slot, item, i);
                }
            }
        }
        if (updated > 0 && IsVisible) UpdateMetaOverlay();
        return updated;
    }
    internal string? GetDeckCoverUrl(string playlistKey) => _items.FirstOrDefault(i => i.Id == $"upl-{playlistKey}")?.CoverUrl;

    /// 供主窗口键盘左右方向键调用。
    public void StepSelection(int delta)
    {
        if (_items.Count == 0) return;
        var next = Math.Clamp(_activeIndex + delta, 0, _items.Count - 1);
        if (next == _activeIndex) return;
        if (_isFlipped) SetFlipped(false);
        _activeIndex = next;
        UpdateMetaOverlay();
        EnsureRenderLoop(true);
        PrewarmNeighbors(_activeIndex);
    }

    private void BuildSceneSlots()
    {
        CoversRootVisual.Children.Clear();
        _slots.Clear();
        for (var i = 0; i < SlotCount; i++)
        {
            var rot = new AxisAngleRotation3D(new Vector3D(0, 1, 0), 0);
            var scale = new ScaleTransform3D(1, 1, 1);
            var trans = new TranslateTransform3D(0, 0, -40);
            var grp = new Transform3DGroup();
            grp.Children.Add(scale);
            grp.Children.Add(new RotateTransform3D(rot));
            grp.Children.Add(trans);

            var coverModel = new GeometryModel3D(CoverQuadMesh, TransparentMaterial);
            var reflModel = new GeometryModel3D(ReflectionQuadMesh, TransparentMaterial);
            var modelGroup = new Model3DGroup();
            modelGroup.Children.Add(reflModel);
            modelGroup.Children.Add(coverModel);
            modelGroup.Transform = grp;

            var vis = new ModelVisual3D { Content = modelGroup };
            CoversRootVisual.Children.Add(vis);
            _slots.Add(new CoverSlot3D
            {
                Visual = vis,
                CoverModel = coverModel,
                ReflectionModel = reflModel,
                Rotation = rot,
                Scale = scale,
                Translation = trans,
            });
        }
    }

    public void RebuildDeck()
    {
        _items.Clear();
        _lastOrderedCenterIdx = int.MinValue;
        foreach (var slot in _slots)
        {
            slot.BoundItemIndex = -1;
            slot.LoadedCoverUrl = null;
            slot.Translation.OffsetZ = -40;
        }
        if (Vm is null) return;

        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void TryAdd(CoverCardItem item)
        {
            if (string.IsNullOrWhiteSpace(item.Title)) return;
            var key = $"{item.Id}:{item.Title}";
            if (seen.Add(key)) _items.Add(item);
        }

        if (Vm.LikedSongs.Count > 0)
        {
            TryAdd(new CoverCardItem
            {
                Id = "liked",
                Title = "我喜欢的音乐",
                Subtitle = $"{Vm.LikedSongs.Count} 首红心收藏",
                CoverUrl = Vm.LikedSongs.FirstOrDefault(s => !string.IsNullOrWhiteSpace(s.CoverUrl))?.CoverUrl,
                Songs = Vm.LikedSongs.ToList(),
                FallbackGlyph = "♥",
            });
        }

        foreach (var pl in Vm.UserPlaylists.Take(8))
        {
            TryAdd(new CoverCardItem
            {
                Id = $"upl-{pl.PlaylistKey}",
                Title = pl.Name,
                Subtitle = pl.SubtitleLine,
                CoverUrl = pl.DisplayCoverUrl ?? pl.Songs.FirstOrDefault()?.CoverUrl,
                Songs = pl.Songs.ToList(),
                SourcePlaylist = pl,
                FallbackGlyph = "♫",
            });
        }

        foreach (var pl in Vm.RecommendPlaylists.Take(10))
        {
            TryAdd(new CoverCardItem
            {
                Id = $"rpl-{pl.PlaylistKey}",
                Title = pl.Name,
                Subtitle = pl.CardSubtitle,
                CoverUrl = pl.CoverUrl,
                Songs = pl.Songs.ToList(),
                SourcePlaylist = pl,
                FallbackGlyph = "♪",
            });
        }

        foreach (var al in Vm.RecommendAlbums.Take(10))
        {
            TryAdd(new CoverCardItem
            {
                Id = $"alb-{al.SourceId}-{al.Id}",
                Title = al.Name,
                Subtitle = al.SubtitleLine,
                CoverUrl = al.CoverUrl,
                SourceAlbum = al,
                FallbackGlyph = "◎",
            });
        }

        if (_items.Count < 4)
        {
            foreach (var grp in Vm.RecommendTracks.Concat(Vm.LocalTracks)
                         .GroupBy(s => string.IsNullOrWhiteSpace(s.AlbumName) ? s.Title : s.AlbumName))
            {
                var tracks = grp.ToList();
                var first = tracks[0];
                TryAdd(new CoverCardItem
                {
                    Id = $"trk-{first.SongKey}",
                    Title = grp.Key,
                    Subtitle = $"{first.ArtistText} · {tracks.Count} 首",
                    CoverUrl = first.CoverUrl,
                    Songs = tracks,
                    FallbackGlyph = "♪",
                });
                if (_items.Count >= 16) break;
            }
        }

        if (_activeIndex == 0 && _items.Count >= 6) _activeIndex = 3;
        else if (_activeIndex == 0 && _items.Count >= 4) _activeIndex = 2;
        if (_activeIndex >= _items.Count) _activeIndex = Math.Max(0, _items.Count - 1);
        _visualIndex = _activeIndex;
        SetFlipped(false, instant: true);
        UpdateSlotTransforms();
        UpdateMetaOverlay();
        PrewarmNeighbors(_activeIndex);
    }

    private void EnsureRenderLoop(bool enable)
    {
        if (enable && !_animSubscribed)
        {
            _lastRenderTicks = Environment.TickCount64;
            CompositionTarget.Rendering += OnCompositionRendering;
            _animSubscribed = true;
        }
        else if (!enable && _animSubscribed)
        {
            CompositionTarget.Rendering -= OnCompositionRendering;
            _animSubscribed = false;
        }
    }

    private void OnCompositionRendering(object? sender, EventArgs e)
    {
        var now = Environment.TickCount64;
        var dt = Math.Clamp((now - _lastRenderTicks) / 1000.0, 0.004, 0.05);
        _lastRenderTicks = now;

        var diff = _activeIndex - _visualIndex;
        if (Math.Abs(diff) < 0.002)
        {
            _visualIndex = _activeIndex;
            UpdateSlotTransforms();
            EnsureRenderLoop(false);
            return;
        }
        var alpha = 1.0 - Math.Exp(-dt * 12.5);
        _visualIndex += diff * alpha;
        UpdateSlotTransforms();
    }

    /// 稳定槽位池更新：保持可见窗口内已有专辑与 3D 槽位固定绑定（切换时零材质重建），仅回收滑出视口的 1 个槽位。
    private void UpdateSlotTransforms()
    {
        if (_items.Count == 0)
        {
            foreach (var slot in _slots)
            {
                slot.Translation.OffsetZ = -40;
                slot.BoundItemIndex = -1;
            }
            return;
        }

        var centerIdx = (int)Math.Round(_visualIndex);
        var minIdx = Math.Max(0, centerIdx - VisibleRadius);
        var maxIdx = Math.Min(_items.Count - 1, centerIdx + VisibleRadius);

        // 1. 仅释放已经滚出可见窗口的槽位，保留窗口内所有已有绑定
        var boundMap = new Dictionary<int, CoverSlot3D>(SlotCount);
        var freeSlots = new List<CoverSlot3D>(SlotCount);
        foreach (var slot in _slots)
        {
            if (slot.BoundItemIndex >= minIdx && slot.BoundItemIndex <= maxIdx && !boundMap.ContainsKey(slot.BoundItemIndex))
            {
                boundMap[slot.BoundItemIndex] = slot;
            }
            else
            {
                slot.BoundItemIndex = -1;
                slot.LoadedCoverUrl = null;
                slot.Translation.OffsetZ = -40;
                freeSlots.Add(slot);
            }
        }

        // 2. 仅为新进入可见窗口的曲目分配空闲槽位（单次切换最多 1 张新卡）
        var freeCursor = 0;
        for (var itemIdx = minIdx; itemIdx <= maxIdx; itemIdx++)
        {
            if (boundMap.ContainsKey(itemIdx)) continue;
            if (freeCursor >= freeSlots.Count) break;
            var slot = freeSlots[freeCursor++];
            slot.BoundItemIndex = itemIdx;
            boundMap[itemIdx] = slot;
            BindSlotArtwork(slot, _items[itemIdx], itemIdx);
        }

        // 3. 实时更新 3D 透视坐标与倾角（纯变换零分配）
        foreach (var (itemIdx, slot) in boundMap)
        {
            var rel = itemIdx - _visualIndex;
            var absRel = Math.Abs(rel);
            var sign = rel < 0 ? -1.0 : (rel > 0 ? 1.0 : 0.0);
            var blend = Math.Min(1.0, absRel);

            var x = sign * (blend * 1.66 + Math.Max(0.0, absRel - 1.0) * 0.78);
            var z = (1.0 - blend) * 1.18 - blend * (0.52 + Math.Max(0.0, absRel - 1.0) * 0.24);
            var rotY = -sign * blend * 53.0;
            var sc = Math.Max(0.66, 1.0 - blend * 0.14 - Math.Max(0.0, absRel - 1.0) * 0.035);

            slot.Translation.OffsetX = x;
            slot.Translation.OffsetY = FloorY - sc * CoverFlowTextureBuilder.VisibleBottomLocalY;
            slot.Translation.OffsetZ = z;
            slot.Rotation.Angle = rotY;
            slot.Scale.ScaleX = sc;
            slot.Scale.ScaleY = sc;
            slot.Scale.ScaleZ = sc;
        }

        // 4. 仅在焦点跨过整张边界时由外向内调整透明边缘绘制顺序（居中唱片最后绘制）
        if (centerIdx != _lastOrderedCenterIdx)
        {
            _lastOrderedCenterIdx = centerIdx;
            ReorderVisualDepth(centerIdx);
        }
    }

    private void ReorderVisualDepth(int centerIdx)
    {
        var ordered = _slots
            .OrderByDescending(s => s.BoundItemIndex < 0 ? int.MaxValue : Math.Abs(s.BoundItemIndex - centerIdx))
            .ThenBy(s => s.BoundItemIndex)
            .ToList();
        CoversRootVisual.Children.Clear();
        foreach (var s in ordered)
        {
            CoversRootVisual.Children.Add(s.Visual);
        }
    }

    private void UpdateMetaOverlay()
    {
        if (_items.Count == 0 || _activeIndex < 0 || _activeIndex >= _items.Count)
        {
            var loading = Vm is { IsLoadingHome: true } or { IsRefreshingLibrary: true };
            CoverFlowLoadingIndicator.Visibility = loading ? Visibility.Visible : Visibility.Collapsed;
            BottomMetaPanel.Visibility = loading ? Visibility.Collapsed : Visibility.Visible;
            ActiveTitleText.Text = "暂无可浏览的唱片与歌单";
            ActiveMetaText.Text = "登录平台或导入本地无损音频后即可使用 3D 封面流";
            return;
        }
        CoverFlowLoadingIndicator.Visibility = Visibility.Collapsed;
        BottomMetaPanel.Visibility = Visibility.Visible;
        var cur = _items[_activeIndex];
        ActiveTitleText.Text = cur.Title;
        ActiveMetaText.Text = $"{cur.Subtitle} · {_activeIndex + 1} / {_items.Count}";
        BtnToggleFlip.Content = _isFlipped ? "返回封面" : "↻ 翻转曲目";
    }

    private void SetFlipped(bool flipped, bool instant = false)
    {
        _isFlipped = flipped;
        BtnToggleFlip.Content = _isFlipped ? "返回封面" : "↻ 翻转曲目";
        if (instant)
        {
            FlipTracklistCard.Visibility = flipped ? Visibility.Visible : Visibility.Collapsed;
            FlipTracklistCard.Opacity = flipped ? 1 : 0;
            FlipCardScale.ScaleX = flipped ? 1 : 0.86;
            FlipCardScale.ScaleY = flipped ? 1 : 0.94;
            return;
        }

        var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
        if (flipped)
        {
            FlipTracklistCard.Visibility = Visibility.Visible;
            FlipTracklistCard.BeginAnimation(OpacityProperty, new DoubleAnimation(1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
            FlipCardScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.72, 1.0, TimeSpan.FromMilliseconds(260)) { EasingFunction = ease });
            FlipCardScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.92, 1.0, TimeSpan.FromMilliseconds(260)) { EasingFunction = ease });
            _ = PopulateFlippedTracksAsync();
        }
        else
        {
            var fade = new DoubleAnimation(0, TimeSpan.FromMilliseconds(180)) { EasingFunction = ease };
            fade.Completed += (_, _) =>
            {
                if (!_isFlipped) FlipTracklistCard.Visibility = Visibility.Collapsed;
            };
            FlipTracklistCard.BeginAnimation(OpacityProperty, fade);
            FlipCardScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.76, TimeSpan.FromMilliseconds(180)) { EasingFunction = ease });
        }
    }

    private async Task PopulateFlippedTracksAsync()
    {
        if (Vm is null || _activeIndex < 0 || _activeIndex >= _items.Count) return;
        var item = _items[_activeIndex];
        FlipHeaderTitle.Text = item.Title;
        FlipTracksList.ItemsSource = null;

        if (item.Songs.Count == 0)
        {
            FlipEmptyHint.Visibility = Visibility.Collapsed;
            FlipLoadingIndicator.Visibility = Visibility.Visible;
            if (item.SourcePlaylist is not null)
            {
                var loaded = await Vm.ResolvePlaylistTracksAsync(item.SourcePlaylist);
                item.Songs = loaded;
            }
            else if (item.SourceAlbum is not null)
            {
                var loaded = await Vm.ResolveAlbumTracksAsync(item.SourceAlbum);
                item.Songs = loaded;
            }
        }

        if (!_isFlipped || _activeIndex < 0 || _activeIndex >= _items.Count || _items[_activeIndex] != item) return;
        FlipLoadingIndicator.Visibility = Visibility.Collapsed;
        Vm.SyncTrackListPlayingStates(item.Songs);
        FlipTracksList.ItemsSource = item.Songs;
        FlipEmptyHint.Text = "该唱片暂无可展示曲目";
        FlipEmptyHint.Visibility = item.Songs.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void OnStagePreviewMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (_isFlipped || _items.Count <= 1) return;
        StepSelection(e.Delta > 0 ? -1 : 1);
        e.Handled = true;
    }

    private void OnViewportMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (_items.Count == 0) return;
        var pt = e.GetPosition(CoverViewport);
        var hit = VisualTreeHelper.HitTest(CoverViewport, pt) as RayMeshGeometry3DHitTestResult;
        if (hit is not null)
        {
            var slot = _slots.FirstOrDefault(s => ReferenceEquals(s.CoverModel, hit.ModelHit));
            if (slot is not null && slot.BoundItemIndex >= 0 && slot.BoundItemIndex < _items.Count)
            {
                if (slot.BoundItemIndex == _activeIndex)
                {
                    SetFlipped(!_isFlipped);
                }
                else
                {
                    if (_isFlipped) SetFlipped(false);
                    _activeIndex = slot.BoundItemIndex;
                    UpdateMetaOverlay();
                    EnsureRenderLoop(true);
                    PrewarmNeighbors(_activeIndex);
                }
                return;
            }
        }
        if (pt.X < CoverViewport.ActualWidth * 0.34) StepSelection(-1);
        else if (pt.X > CoverViewport.ActualWidth * 0.66) StepSelection(1);
    }

    private void OnPrevClick(object sender, RoutedEventArgs e) => StepSelection(-1);
    private void OnNextClick(object sender, RoutedEventArgs e) => StepSelection(1);
    private void OnToggleFlipClick(object sender, RoutedEventArgs e) => SetFlipped(!_isFlipped);

    private async void OnPlayActiveClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || _activeIndex < 0 || _activeIndex >= _items.Count) return;
        var item = _items[_activeIndex];
        if (item.Songs.Count > 0)
        {
            await Vm.PlaySongsAsync(item.Songs.ToList(), 0);
            return;
        }
        if (item.SourcePlaylist is not null)
        {
            await Vm.PlayPlaylistDirectAsync(item.SourcePlaylist);
            return;
        }
        if (item.SourceAlbum is not null)
        {
            var tracks = await Vm.ResolveAlbumTracksAsync(item.SourceAlbum);
            item.Songs = tracks;
            if (tracks.Count > 0) await Vm.PlaySongsAsync(tracks, 0);
        }
    }

    private async void OnFlipTrackClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        if (_activeIndex < 0 || _activeIndex >= _items.Count) return;
        var list = _items[_activeIndex].Songs.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }
}
