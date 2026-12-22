// Windows 新发现与全局搜索结果页后台逻辑：单源搜索解耦、热搜横滑渐隐、液态玻璃平台筛选与直达歌手/专辑详情页。

using System.Collections.Specialized;
using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class SearchPageView : UserControl
{
    private static readonly LinearGradientBrush RightFadeMask = CreateFadeMask(leftFade: false, rightFade: true);
    private static readonly LinearGradientBrush BothFadeMask = CreateFadeMask(leftFade: true, rightFade: true);
    private static readonly LinearGradientBrush LeftFadeMask = CreateFadeMask(leftFade: true, rightFade: false);

    private MainViewModel? _boundVm;
    private MainViewModel? Vm => DataContext as MainViewModel;

    public SearchPageView()
    {
        InitializeComponent();
        DataContextChanged += (_, _) => RebindVm();
        SizeChanged += (_, e) => UpdateResponsiveLayout(e.NewSize.Width);
        IsVisibleChanged += async (_, _) =>
        {
            if (IsVisible && Vm is not null)
            {
                UpdateResponsiveLayout(ActualWidth);
                if (Vm.HotSearchKeywords.Count == 0)
                {
                    await Vm.RefreshHotSearchKeywordsAsync(Vm.SearchPlatformId);
                }
                UpdateHotSearchEdgeFade();
                if (!Vm.IsShowingSearchResults && string.IsNullOrWhiteSpace(Vm.SearchKeyword))
                {
                    await Vm.LoadRandomSearchDiscoveryAsync();
                }
            }
        };
        Loaded += (_, _) =>
        {
            RebindVm();
            UpdateResponsiveLayout(ActualWidth);
            UpdateFilterHighlights();
            UpdateHotSearchEdgeFade();
        };
        SearchPlatformTabs.ItemContainerGenerator.StatusChanged += (_, _) =>
        {
            if (SearchPlatformTabs.ItemContainerGenerator.Status ==
                System.Windows.Controls.Primitives.GeneratorStatus.ContainersGenerated)
            {
                Dispatcher.BeginInvoke(DispatcherPriority.Loaded, UpdateFilterHighlights);
            }
        };
    }

    private void UpdateResponsiveLayout(double width)
    {
        if (width <= 1.0 || Vm is null) return;
        var songCols = Services.ResponsiveGridHelper.ComputeColumns(width + 18.0, 340.0, 2, 4);
        var artistCols = Services.ResponsiveGridHelper.ComputeColumns(width + 14.0, 148.0, 5, 10);
        var albumCols = Services.ResponsiveGridHelper.ComputeColumns(width + 18.0, 202.0, 4, 8);
        Vm.UpdateSearchResponsiveColumns(songCols, artistCols, albumCols);
    }

    private void RebindVm()
    {
        if (_boundVm is not null)
        {
            _boundVm.PropertyChanged -= OnVmPropertyChanged;
            _boundVm.HotSearchKeywords.CollectionChanged -= OnHotSearchCollectionChanged;
        }
        _boundVm = Vm;
        if (_boundVm is not null)
        {
            _boundVm.PropertyChanged += OnVmPropertyChanged;
            _boundVm.HotSearchKeywords.CollectionChanged += OnHotSearchCollectionChanged;
        }
    }

    private void OnHotSearchCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
    {
        Dispatcher.BeginInvoke(DispatcherPriority.Loaded, () =>
        {
            HotSearchScroll.ScrollToHorizontalOffset(0);
            UpdateHotSearchEdgeFade();
        });
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MainViewModel.SearchPlatformId)
            or nameof(MainViewModel.IsLightTheme)
            or nameof(MainViewModel.EnabledPlatforms))
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, UpdateFilterHighlights);
        }
    }

    private void UpdateFilterHighlights()
    {
        if (Vm is null) return;
        var activeId = string.IsNullOrEmpty(Vm.SearchPlatformId) ? "aggregate" : Vm.SearchPlatformId;
        ApplyChipState(BtnFilterAll, string.Equals(activeId, "aggregate", StringComparison.OrdinalIgnoreCase));
        for (var i = 0; i < SearchPlatformTabs.Items.Count; i++)
        {
            if (SearchPlatformTabs.ItemContainerGenerator.ContainerFromIndex(i) is not ContentPresenter cp) continue;
            if (VisualTreeHelper.GetChildrenCount(cp) == 0 || VisualTreeHelper.GetChild(cp, 0) is not Button btn) continue;
            var item = SearchPlatformTabs.Items[i] as PlatformAccountItem;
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

    private void OnClearSearchClick(object sender, RoutedEventArgs e) => Vm?.ClearSearch();

    private void OnToggleExpandSongsClick(object sender, RoutedEventArgs e) => Vm?.ToggleExpandSearchSongs();

    private async void OnQuickKeywordClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not Button { Content: string kw }) return;
        Vm.SearchKeyword = kw;
        await Vm.SearchAsync();
    }

    private async void OnFilterSearchPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not Button { Tag: string sourceId }) return;
        Vm.SearchPlatformId = sourceId;
        UpdateFilterHighlights();
        var hotTask = Vm.RefreshHotSearchKeywordsAsync(sourceId);
        if (Vm.IsShowingSearchResults)
        {
            await Task.WhenAll(hotTask, Vm.SearchAsync());
        }
        else
        {
            await hotTask;
            await Vm.LoadRandomSearchDiscoveryAsync(forceRefresh: true);
        }
    }

    private void OnHotSearchPreviewMouseWheel(object sender, MouseWheelEventArgs e)
    {
        if (HotSearchScroll.ScrollableWidth > 1.0)
        {
            var step = -Math.Sign(e.Delta) * 160.0;
            var canRight = step > 0 && HotSearchScroll.HorizontalOffset < HotSearchScroll.ScrollableWidth - 1.0;
            var canLeft = step < 0 && HotSearchScroll.HorizontalOffset > 1.0;
            if (canRight || canLeft)
            {
                HotSearchScroll.ScrollToHorizontalOffset(
                    Math.Clamp(HotSearchScroll.HorizontalOffset + step, 0.0, HotSearchScroll.ScrollableWidth));
                e.Handled = true;
                return;
            }
        }
        e.Handled = true;
        var parentEvent = new MouseWheelEventArgs(e.MouseDevice, e.Timestamp, e.Delta)
        {
            RoutedEvent = MouseWheelEvent,
            Source = sender
        };
        if (Parent is UIElement parentEl) parentEl.RaiseEvent(parentEvent);
    }

    private void OnHotSearchScrollChanged(object sender, ScrollChangedEventArgs e) => UpdateHotSearchEdgeFade();

    private void UpdateHotSearchEdgeFade()
    {
        var max = HotSearchScroll.ScrollableWidth;
        if (max <= 2.0)
        {
            HotSearchScroll.OpacityMask = null;
            return;
        }
        var canLeft = HotSearchScroll.HorizontalOffset > 3.0;
        var canRight = HotSearchScroll.HorizontalOffset < max - 3.0;
        HotSearchScroll.OpacityMask = (canLeft, canRight) switch
        {
            (false, true) => RightFadeMask,
            (true, true) => BothFadeMask,
            (true, false) => LeftFadeMask,
            _ => null
        };
    }

    private static LinearGradientBrush CreateFadeMask(bool leftFade, bool rightFade)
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

    private async void OnShuffleDiscoveryClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.LoadRandomSearchDiscoveryAsync(forceRefresh: true);
    }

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
}
