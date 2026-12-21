// Windows 主页视图后台逻辑：处理平台快捷切换、刷新推荐、水平轮播歌单/专辑直达、播放列表加入与音频导入。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class HomePageView : UserControl
{
    public event EventHandler? ImportAudioRequested;
    public event EventHandler? RefreshBridgeRequested;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public HomePageView()
    {
        InitializeComponent();
    }

    private void OnImportAudioClick(object sender, RoutedEventArgs e) =>
        ImportAudioRequested?.Invoke(this, EventArgs.Empty);

    private void OnRefreshBridgeClick(object sender, RoutedEventArgs e) =>
        RefreshBridgeRequested?.Invoke(this, EventArgs.Empty);

    private void OnOpenPlatformsClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) Vm.ActivePage = "plugins";
    }

    private void OnMyPlaylistsHeaderClick(object sender, RoutedEventArgs e) => Vm?.OpenHomeCollection("my-playlists");
    private void OnRecommendPlaylistsHeaderClick(object sender, RoutedEventArgs e) => Vm?.OpenHomeCollection("recommend-playlists");
    private void OnFeaturedHeaderClick(object sender, RoutedEventArgs e) => Vm?.OpenHomeCollection("featured");
    private void OnPicksHeaderClick(object sender, MouseButtonEventArgs e) => Vm?.OpenHomeCollection("picks");
    private void OnAlbumsHeaderClick(object sender, RoutedEventArgs e) => Vm?.OpenHomeCollection("albums");

    private async void OnSelectPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string sourceId })
        {
            await Vm.SelectPlatformFilterAsync(sourceId);
        }
    }

    private async void OnHomePlaylistCardClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: UserPlaylistItem playlist })
        {
            await Vm.OpenPlaylistAsync(playlist);
        }
    }

    private async void OnHomePlaylistPlayBtnClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: UserPlaylistItem playlist })
        {
            await Vm.PlayPlaylistDirectAsync(playlist);
        }
    }

    private async void OnHomeHeroPlayBtnClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var pool = Vm.RecommendTracks.Count > 0 ? Vm.RecommendTracks.ToList() : Vm.LocalTracks.ToList();
        await Vm.ToggleOrPlaySongAsync(song, pool);
    }

    private async void OnHomeAlbumCardClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: AlbumItem album })
        {
            await Vm.OpenAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
        }
    }

    private async void OnHomeSongCardClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var pool = Vm.RecommendTracks.Count > 0 ? Vm.RecommendTracks.ToList() : Vm.LocalTracks.ToList();
        var idx = pool.FindIndex(s => s.SongKey == song.SongKey);
        if (idx < 0)
        {
            pool.Insert(0, song);
            idx = 0;
        }
        await Vm.PlaySongsAsync(pool, idx);
    }

    private async void OnHomeMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.PlaySongsAsync(new[] { song }, 0);
    }

    private void OnHomeMenuPlayNextClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            Vm.PlayNextInQueue(song);
        }
    }

    private void OnHomeMenuAddQueueClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: SongItem song })
        {
            Vm.AddToPlayQueue(song);
        }
    }

    private async void OnHomeMenuArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenArtistFromSongAsync(song);
    }

    private async void OnHomeMenuAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        await Vm.OpenAlbumFromSongAsync(song);
    }
}
