// Windows 资料库与个人歌单统一视图后台逻辑：一键播放全部与双列单曲点击立即播放。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class LibraryPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public LibraryPageView()
    {
        InitializeComponent();
    }

    private void OnBackPlaylistClick(object sender, RoutedEventArgs e) => Vm?.CloseActivePlaylist();

    private async void OnSyncLikedClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.SyncLikedSongsAsync();
    }

    private async void OnPlayAllLikedClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        var list = Vm.CurrentLibraryTracks.ToList();
        if (list.Count > 0)
        {
            await Vm.PlaySongsAsync(list, 0);
        }
    }

    private async void OnLikedTrackClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.CurrentLibraryTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private async void OnLibraryMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        var list = Vm.CurrentLibraryTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private void OnLibraryMenuPlayNextClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.PlayNextInQueue(song);
    }

    private void OnLibraryMenuAddQueueClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.AddToPlayQueue(song);
    }

    private async void OnLibraryMenuArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenArtistFromSongAsync(song);
    }

    private async void OnLibraryMenuAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenAlbumFromSongAsync(song);
    }
}
