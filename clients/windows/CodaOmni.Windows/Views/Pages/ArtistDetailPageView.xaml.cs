// Windows 歌手详情页后台逻辑：返回上一页、关注歌手、播放/随机全部热门单曲与点击专辑进入专辑详情。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class ArtistDetailPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public ArtistDetailPageView()
    {
        InitializeComponent();
    }

    private async void OnBackClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.NavigateBackFromDetailAsync();
    }

    private void OnToggleFollowClick(object sender, RoutedEventArgs e) => Vm?.ToggleFollowActiveArtist();

    private async void OnPlayAllArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && Vm.ArtistHotSongs.Count > 0)
        {
            await Vm.PlaySongsAsync(Vm.ArtistHotSongs.ToList(), 0);
        }
    }

    private async void OnShuffleArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || Vm.ArtistHotSongs.Count == 0) return;
        var shuffled = Vm.ArtistHotSongs.OrderBy(_ => Random.Shared.Next()).ToList();
        await Vm.PlaySongsAsync(shuffled, 0);
    }

    private async void OnArtistSongClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.ArtistHotSongs.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private async void OnArtistSongPlayMenuClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        var list = Vm.ArtistHotSongs.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private void OnArtistSongPlayNextMenuClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.PlayNextInQueue(song);
    }

    private void OnArtistSongAddQueueMenuClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.AddToPlayQueue(song);
    }

    private async void OnArtistSongAlbumMenuClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenAlbumFromSongAsync(song);
    }

    private void OnArtistSongsHeaderClick(object sender, MouseButtonEventArgs e) =>
        Vm?.OpenHomeCollection("artist-songs");

    private void OnArtistAlbumsHeaderClick(object sender, MouseButtonEventArgs e) =>
        Vm?.OpenHomeCollection("artist-albums");

    private async void OnArtistAlbumClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: AlbumItem album }) return;
        await Vm.OpenAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
    }
}
