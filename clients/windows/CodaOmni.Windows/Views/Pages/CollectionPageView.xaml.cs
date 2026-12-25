// Windows 主页分类「查看全部」视图后台逻辑：支持全量歌单/专辑/曲目点击直达、卡片播放钮直播与返回导航。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class CollectionPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public CollectionPageView()
    {
        InitializeComponent();
    }

    private async void OnBackClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.NavigateBackFromDetailAsync();
    }

    private async void OnPlayAllClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.PlayAllCollectionTracksAsync(0);
    }

    private async void OnLoadMoreCollectionClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.LoadMoreCollectionItemsAsync();
    }

    private async void OnPlaylistCardClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: UserPlaylistItem playlist })
        {
            await Vm.OpenPlaylistAsync(playlist);
        }
    }

    private void OnGroupFilterChipClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: PlaylistGroupFilterChip chip })
        {
            Vm.SelectCollectionGroupFilter(chip.GroupKey);
        }
    }

    private async void OnPlaylistPlayBtnClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: UserPlaylistItem playlist })
        {
            await Vm.PlayPlaylistDirectAsync(playlist);
        }
    }

    private async void OnArtistCardClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: ArtistItem artist })
        {
            await Vm.OpenArtistDetailAsync(artist.SourceId, artist.Id, artist.Name);
        }
    }

    private async void OnAlbumCardClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: AlbumItem album })
        {
            await Vm.OpenAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
        }
    }

    private async void OnTrackRowClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.CollectionTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlayAllCollectionTracksAsync(Math.Max(0, idx));
    }

    private async void OnMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            await Vm.PlaySongsAsync(new[] { song }, 0);
        }
    }

    private void OnMenuPlayNextClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            Vm.PlayNextInQueue(song);
        }
    }

    private void OnMenuAddQueueClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            Vm.AddToPlayQueue(song);
        }
    }

    private async void OnMenuArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            await Vm.OpenArtistFromSongAsync(song);
        }
    }

    private async void OnMenuAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            await Vm.OpenAlbumFromSongAsync(song);
        }
    }
}
