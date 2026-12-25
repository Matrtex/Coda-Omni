// Windows 专辑详情页后台逻辑：返回上一页、点击歌手跳转歌手主页、播放/随机全部与编号单曲点播。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class AlbumDetailPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public AlbumDetailPageView()
    {
        InitializeComponent();
    }

    private async void OnBackClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.NavigateBackFromDetailAsync();
    }

    private async void OnOpenAlbumArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm?.ActiveAlbum is not { } al) return;
        await Vm.OpenArtistDetailAsync(al.SourceId, al.ArtistId, al.ArtistName);
    }

    private async void OnPlayAllAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && Vm.AlbumTracks.Count > 0)
        {
            await Vm.PlaySongsAsync(Vm.AlbumTracks.ToList(), 0);
        }
    }

    private async void OnShuffleAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || Vm.AlbumTracks.Count == 0) return;
        var shuffled = Vm.AlbumTracks.OrderBy(_ => Random.Shared.Next()).ToList();
        await Vm.PlaySongsAsync(shuffled, 0);
    }

    private async void OnAlbumTrackClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.AlbumTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private async void OnAlbumMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        var list = Vm.AlbumTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private void OnAlbumMenuPlayNextClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.PlayNextInQueue(song);
    }

    private void OnAlbumMenuAddQueueClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song }) Vm.AddToPlayQueue(song);
    }

    private async void OnLoadMoreAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.LoadMoreAlbumTracksAsync();
    }
}
