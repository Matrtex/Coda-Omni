// Windows Apple Music 风格独立搜索工作区后台逻辑：全幅无限二维无圆角专辑墙交互、胶囊聚焦环与在线/资料库搜索。

using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class SearchHubView : UserControl
{
    private static readonly SolidColorBrush FocusRingDark = CreateFrozenBrush(0xCC, 0x2F, 0x7C, 0xF6);
    private static readonly SolidColorBrush FocusRingLight = CreateFrozenBrush(0xD8, 0x0A, 0x84, 0xFF);
    private static readonly SolidColorBrush SegActiveDark = CreateFrozenBrush(0x2E, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush SegActiveLight = CreateFrozenBrush(0xFF, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush PillBgDark = CreateFrozenBrush(0xD8, 0x12, 0x13, 0x18);
    private static readonly SolidColorBrush PillBgLight = CreateFrozenBrush(0xE8, 0xFF, 0xFF, 0xFF);
    private static readonly SolidColorBrush ScopeTrackDark = CreateFrozenBrush(0xCC, 0x12, 0x13, 0x18);
    private static readonly SolidColorBrush ScopeTrackLight = CreateFrozenBrush(0xDC, 0xEE, 0xF0, 0xF5);
    private static readonly LinearGradientBrush TopFadeDark = CreateTopFade(0x0B, 0x0B, 0x0D);
    private static readonly LinearGradientBrush TopFadeLight = CreateTopFade(0xFA, 0xFA, 0xFB);
    private static readonly LinearGradientBrush HotRightFadeMask = CreateHorizontalEdgeMask(leftFade: false, rightFade: true);
    private static readonly LinearGradientBrush HotBothFadeMask = CreateHorizontalEdgeMask(leftFade: true, rightFade: true);
    private static readonly LinearGradientBrush HotLeftFadeMask = CreateHorizontalEdgeMask(leftFade: true, rightFade: false);

    private MainViewModel? _boundVm;
    private bool _hotPointerDown;
    private bool _hotDragging;
    private bool _suppressNextHotClick;
    private Point _hotDragStart;
    private double _hotDragStartOffset;
    private MainViewModel? Vm => DataContext as MainViewModel;

    public event RoutedEventHandler? BackdropVisualChanged;

    public SearchHubView()
    {
        InitializeComponent();
        DataContextChanged += (_, _) => RebindVm();
        SizeChanged += (_, e) => UpdateResponsiveLayout(e.NewSize.Width);
        IsVisibleChanged += (_, _) =>
        {
            if (IsVisible && Vm is not null)
            {
                UpdateResponsiveLayout(ActualWidth);
                UpdateScopeVisuals();
                UpdateFilterHighlights();
                SyncPlaceholderVisibility();
                UpdateHotKeywordsEdgeMask();
                ResultsScrollViewer?.ScrollToVerticalOffset(0);
            }
        };
        Loaded += (_, _) =>
        {
            RebindVm();
            UpdateResponsiveLayout(ActualWidth);
            UpdateScopeVisuals();
            UpdateFilterHighlights();
            SyncPlaceholderVisibility();
            UpdateHotKeywordsEdgeMask();
        };
        HubPlatformTabs.ItemContainerGenerator.StatusChanged += (_, _) =>
        {
            if (HubPlatformTabs.ItemContainerGenerator.Status ==
                System.Windows.Controls.Primitives.GeneratorStatus.ContainersGenerated)
            {
                Dispatcher.BeginInvoke(DispatcherPriority.Loaded, UpdateFilterHighlights);
            }
        };
    }

    /// 供侧栏点击「搜索」或按 Ctrl+K 时聚焦右侧居中胶囊搜索栏。
    public void FocusSearchInput()
    {
        Dispatcher.BeginInvoke(DispatcherPriority.Input, () =>
        {
            SearchHubInputBox.Focus();
            SearchHubInputBox.SelectAll();
        });
    }

    private void RebindVm()
    {
        if (_boundVm is not null) _boundVm.PropertyChanged -= OnVmPropertyChanged;
        _boundVm = Vm;
        if (_boundVm is not null) _boundVm.PropertyChanged += OnVmPropertyChanged;
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MainViewModel.SearchPlatformId)
            or nameof(MainViewModel.IsLightTheme)
            or nameof(MainViewModel.EnabledPlatforms))
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
            {
                UpdateScopeVisuals();
                UpdateFilterHighlights();
                UpdateSearchPillFocusVisual(SearchHubInputBox.IsKeyboardFocused);
            });
        }
        else if (e.PropertyName is nameof(MainViewModel.SearchScope))
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, UpdateScopeVisuals);
        }
        else if (e.PropertyName == nameof(MainViewModel.SearchKeyword))
        {
            Dispatcher.BeginInvoke(SyncPlaceholderVisibility);
        }
    }

    private void UpdateResponsiveLayout(double width)
    {
        if (width <= 1.0) return;
        var innerW = Math.Max(320.0, width - 72.0);
        if (innerW >= 840.0)
        {
            LeftSpacerCol.Width = new GridLength(1, GridUnitType.Star);
            SearchPillContainer.Width = Math.Clamp(innerW - 420.0, 380.0, 520.0);
        }
        else
        {
            LeftSpacerCol.Width = new GridLength(0);
            SearchPillContainer.Width = Math.Clamp(innerW - 210.0, 260.0, 420.0);
        }

        if (Vm is null) return;
        var songCols = Services.ResponsiveGridHelper.ComputeColumns(innerW + 18.0, 340.0, 2, 4);
        var artistCols = Services.ResponsiveGridHelper.ComputeColumns(innerW + 14.0, 148.0, 5, 10);
        var albumCols = Services.ResponsiveGridHelper.ComputeColumns(innerW + 18.0, 202.0, 4, 8);
        Vm.UpdateSearchResponsiveColumns(songCols, artistCols, albumCols);
    }

    private void UpdateScopeVisuals()
    {
        if (Vm is null) return;
        var light = Vm.IsLightTheme;
        TopWallFadeScrim.Background = light ? TopFadeLight : TopFadeDark;
        SearchPillBorder.Background = light ? PillBgLight : PillBgDark;
        ScopeSwitchBorder.Background = light ? ScopeTrackLight : ScopeTrackDark;
        var activeBg = light ? SegActiveLight : SegActiveDark;
        ApplySegmentState(BtnScopeAll, Vm.IsAllSourcesSearchScope, activeBg);
        ApplySegmentState(BtnScopeLibrary, Vm.IsLibrarySearchScope, activeBg);
    }

    private static void ApplySegmentState(Button btn, bool active, Brush activeBg)
    {
        btn.Background = active ? activeBg : Brushes.Transparent;
        btn.FontWeight = active ? FontWeights.SemiBold : FontWeights.Medium;
        btn.SetResourceReference(ForegroundProperty, active ? "TextPrimaryBrush" : "TextSecondaryBrush");
    }

    private void UpdateFilterHighlights()
    {
        if (Vm is null) return;
        var activeId = string.IsNullOrEmpty(Vm.SearchPlatformId) ? "aggregate" : Vm.SearchPlatformId;
        ApplyChipState(BtnHubFilterAll, string.Equals(activeId, "aggregate", StringComparison.OrdinalIgnoreCase));
        for (var i = 0; i < HubPlatformTabs.Items.Count; i++)
        {
            if (HubPlatformTabs.ItemContainerGenerator.ContainerFromIndex(i) is not ContentPresenter cp) continue;
            if (VisualTreeHelper.GetChildrenCount(cp) == 0 || VisualTreeHelper.GetChild(cp, 0) is not Button btn) continue;
            var item = HubPlatformTabs.Items[i] as PlatformAccountItem;
            ApplyChipState(btn, item is not null && string.Equals(item.SourceId, activeId, StringComparison.OrdinalIgnoreCase));
        }
    }

    private static void ApplyChipState(Button btn, bool active)
    {
        if (active)
        {
            btn.SetResourceReference(BackgroundProperty, "ChipActiveBgBrush");
            btn.SetResourceReference(BorderBrushProperty, "ChipActiveEdgeBrush");
            btn.SetResourceReference(ForegroundProperty, "ChipActiveFgBrush");
            btn.FontWeight = FontWeights.SemiBold;
        }
        else
        {
            btn.ClearValue(BackgroundProperty);
            btn.ClearValue(BorderBrushProperty);
            btn.ClearValue(ForegroundProperty);
            btn.ClearValue(FontWeightProperty);
        }
    }

    private void UpdateSearchPillFocusVisual(bool focused)
    {
        if (focused)
        {
            SearchPillBorder.BorderBrush = Vm?.IsLightTheme == true ? FocusRingLight : FocusRingDark;
            SearchPillBorder.BorderThickness = 1.65;
        }
        else
        {
            SearchPillBorder.SetResourceReference(Shell.IosSquircleBorder.BorderBrushProperty, "SearchBarEdgeBrush");
            SearchPillBorder.BorderThickness = 0.9;
        }
    }

    private void SyncPlaceholderVisibility() =>
        SearchPlaceholder.Visibility = string.IsNullOrEmpty(SearchHubInputBox.Text) ? Visibility.Visible : Visibility.Collapsed;

    private void OnSearchInputGotFocus(object sender, KeyboardFocusChangedEventArgs e) => UpdateSearchPillFocusVisual(true);
    private void OnSearchInputLostFocus(object sender, KeyboardFocusChangedEventArgs e) => UpdateSearchPillFocusVisual(false);
    private void OnSearchInputTextChanged(object sender, TextChangedEventArgs e) => SyncPlaceholderVisibility();

    private async void OnSearchInputKeyDown(object sender, KeyEventArgs e)
    {
        if (Vm is null) return;
        if (e.Key == Key.Enter)
        {
            await Vm.SearchAsync();
            ResultsScrollViewer?.ScrollToVerticalOffset(0);
            e.Handled = true;
            return;
        }
        if (e.Key == Key.Escape && (!string.IsNullOrEmpty(Vm.SearchKeyword) || Vm.IsShowingSearchResults))
        {
            Vm.ClearSearchHub();
            e.Handled = true;
        }
    }

    private void OnClearSearchClick(object sender, RoutedEventArgs e)
    {
        Vm?.ClearSearchHub();
        FocusSearchInput();
    }

    private async void OnScopeSegmentClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not Button { Tag: string scope }) return;
        await Vm.SetSearchScopeAsync(scope);
        UpdateScopeVisuals();
    }

    private async void OnShuffleBrowseAlbumsClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.ShuffleSearchBrowseAlbumsAsync();
    }

    private async void OnWallAlbumClicked(object? sender, AlbumItem album)
    {
        if (Vm is null) return;
        if (!string.IsNullOrWhiteSpace(album.Id) && !string.Equals(album.SourceId, "local", StringComparison.OrdinalIgnoreCase))
        {
            await Vm.OpenAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
        }
        else
        {
            await Vm.OpenSearchWithKeywordAsync(album.Name);
        }
    }

    private void OnWallExploreMoreRequested(object? sender, EventArgs e)
    {
        if (Vm is not null) _ = Vm.LoadMoreSearchBrowseAlbumsAsync();
    }

    private void OnResultsScrollChanged(object sender, ScrollChangedEventArgs e) =>
        BackdropVisualChanged?.Invoke(sender, e);

    private async void OnQuickKeywordClick(object sender, RoutedEventArgs e)
    {
        if (_suppressNextHotClick)
        {
            _suppressNextHotClick = false;
            return;
        }
        if (Vm is null || sender is not Button { Content: string kw }) return;
        await Vm.OpenSearchWithKeywordAsync(kw);
    }

    private void OnHotKeywordsPreviewMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (HotKeywordsScrollViewer.ScrollableWidth <= 1.0) return;
        var next = Math.Clamp(
            HotKeywordsScrollViewer.HorizontalOffset - Math.Sign(e.Delta) * 140.0,
            0.0,
            HotKeywordsScrollViewer.ScrollableWidth);
        HotKeywordsScrollViewer.ScrollToHorizontalOffset(next);
        UpdateHotKeywordsEdgeMask();
        e.Handled = true;
    }

    private void OnHotKeywordsPreviewMouseDown(object sender, MouseButtonEventArgs e)
    {
        if (HotKeywordsScrollViewer.ScrollableWidth <= 1.0) return;
        _hotPointerDown = true;
        _hotDragging = false;
        _suppressNextHotClick = false;
        _hotDragStart = e.GetPosition(HotKeywordsScrollViewer);
        _hotDragStartOffset = HotKeywordsScrollViewer.HorizontalOffset;
    }

    private void OnHotKeywordsPreviewMouseMove(object sender, MouseEventArgs e)
    {
        if (!_hotPointerDown || e.LeftButton != MouseButtonState.Pressed) return;
        var cur = e.GetPosition(HotKeywordsScrollViewer);
        var dx = cur.X - _hotDragStart.X;
        var dy = cur.Y - _hotDragStart.Y;
        if (!_hotDragging)
        {
            if (Math.Abs(dx) > 6.0 && Math.Abs(dx) >= Math.Abs(dy))
            {
                _hotDragging = true;
                HotKeywordsScrollViewer.CaptureMouse();
            }
            else
            {
                return;
            }
        }
        var target = Math.Clamp(_hotDragStartOffset - dx, 0.0, HotKeywordsScrollViewer.ScrollableWidth);
        HotKeywordsScrollViewer.ScrollToHorizontalOffset(target);
        UpdateHotKeywordsEdgeMask();
        e.Handled = true;
    }

    private void OnHotKeywordsPreviewMouseUp(object sender, MouseButtonEventArgs e)
    {
        if (!_hotPointerDown) return;
        var wasDragging = _hotDragging;
        _hotPointerDown = false;
        _hotDragging = false;
        if (HotKeywordsScrollViewer.IsMouseCaptured) HotKeywordsScrollViewer.ReleaseMouseCapture();
        if (wasDragging)
        {
            _suppressNextHotClick = true;
            e.Handled = true;
        }
    }

    private void OnHotKeywordsLostMouseCapture(object sender, MouseEventArgs e)
    {
        _hotPointerDown = false;
        _hotDragging = false;
    }

    private void OnHotKeywordsScrollChanged(object sender, ScrollChangedEventArgs e) => UpdateHotKeywordsEdgeMask();
    private void OnHotKeywordsSizeChanged(object sender, SizeChangedEventArgs e) => UpdateHotKeywordsEdgeMask();

    private void UpdateHotKeywordsEdgeMask()
    {
        if (HotKeywordsScrollViewer is null) return;
        var scrollable = HotKeywordsScrollViewer.ScrollableWidth;
        if (scrollable <= 1.0)
        {
            HotKeywordsScrollViewer.OpacityMask = null;
            return;
        }
        var offset = HotKeywordsScrollViewer.HorizontalOffset;
        var canLeft = offset > 1.5;
        var canRight = offset < scrollable - 1.5;
        HotKeywordsScrollViewer.OpacityMask = (canLeft, canRight) switch
        {
            (false, true) => HotRightFadeMask,
            (true, true) => HotBothFadeMask,
            (true, false) => HotLeftFadeMask,
            _ => null
        };
    }

    private async void OnFilterSearchPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not Button { Tag: string sourceId }) return;
        Vm.SearchPlatformId = sourceId;
        UpdateFilterHighlights();
        if (Vm.IsShowingSearchResults)
        {
            await Vm.SearchAsync();
        }
    }

    private void OnToggleExpandSongsClick(object sender, RoutedEventArgs e) => Vm?.ToggleExpandSearchSongs();
    private void OnSearchSongsHeaderClick(object sender, MouseButtonEventArgs e) => Vm?.OpenHomeCollection("search-songs");
    private void OnSearchArtistsHeaderClick(object sender, MouseButtonEventArgs e) => Vm?.OpenHomeCollection("search-artists");
    private void OnSearchAlbumsHeaderClick(object sender, MouseButtonEventArgs e) => Vm?.OpenHomeCollection("search-albums");

    private async void OnSearchTrackClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.SearchResults.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private async void OnLibraryTrackClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.LibrarySearchTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private async void OnLibraryPlaylistClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: UserPlaylistItem pl })
        {
            await Vm.OpenPlaylistAsync(pl);
        }
    }

    private async void OnSearchArtistClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: ArtistItem artist }) return;
        await Vm.OpenArtistDetailAsync(artist.SourceId, artist.Id, artist.Name);
    }

    private async void OnSearchAlbumClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: AlbumItem album }) return;
        await Vm.OpenAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
    }

    private async void OnTrackMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        var list = Vm.SearchResults.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private void OnTrackMenuPlayNextClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.PlayNextInQueue(song);
    }

    private void OnTrackMenuAddQueueClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.AddToPlayQueue(song);
    }

    private async void OnTrackMenuArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenArtistFromSongAsync(song);
    }

    private async void OnTrackMenuAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenAlbumFromSongAsync(song);
    }

    private static SolidColorBrush CreateFrozenBrush(byte a, byte r, byte g, byte b)
    {
        var bsh = new SolidColorBrush(Color.FromArgb(a, r, g, b));
        bsh.Freeze();
        return bsh;
    }

    private static LinearGradientBrush CreateTopFade(byte r, byte g, byte b)
    {
        var grad = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        grad.GradientStops.Add(new GradientStop(Color.FromArgb(0xEE, r, g, b), 0.00));
        grad.GradientStops.Add(new GradientStop(Color.FromArgb(0xBC, r, g, b), 0.56));
        grad.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, r, g, b), 1.00));
        grad.Freeze();
        return grad;
    }

    private static LinearGradientBrush CreateHorizontalEdgeMask(bool leftFade, bool rightFade)
    {
        var grad = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
        if (leftFade)
        {
            grad.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 0.00));
            grad.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.055));
        }
        else
        {
            grad.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.00));
        }

        if (rightFade)
        {
            grad.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.925));
            grad.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 1.00));
        }
        else
        {
            grad.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 1.00));
        }
        grad.Freeze();
        return grad;
    }
}
