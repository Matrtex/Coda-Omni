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
    private string? _reviewedSource;

    public LibraryPageView()
    {
        InitializeComponent();
        IsVisibleChanged += (_, _) => HideLegacyLikesConfirmation();
    }

    private void OnReviewLegacyLikesClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not { CanRestoreLegacyLikes: true } vm) return;
        _reviewedSource = vm.SelectedPlatformId;
        var source = vm.SelectedPlatformAccount?.Name ?? "全部平台";
        LegacyLikesExplanation.Text = $"旧版将手动收藏和云端喜欢保存在一起。恢复「{source}」的旧收藏可能包含已退出账号的歌曲，之后退出账号仍会保留在本机。";
        LegacyLikesConfirmation.Visibility = Visibility.Visible;
    }

    private void HideLegacyLikesConfirmation()
    {
        _reviewedSource = null;
        LegacyLikesConfirmation.Visibility = Visibility.Collapsed;
    }

    private void OnCancelLegacyLikesClick(object sender, RoutedEventArgs e) => HideLegacyLikesConfirmation();

    private void OnRestoreLegacyLikesClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not { CanRestoreLegacyLikes: true } vm || vm.SelectedPlatformId != _reviewedSource)
        {
            HideLegacyLikesConfirmation();
            return;
        }
        HideLegacyLikesConfirmation();
        vm.ShowToast($"已恢复 {vm.RestoreLegacyLikes()} 首旧版收藏到本机");
    }

    private void OnBackPlaylistClick(object sender, RoutedEventArgs e) => Vm?.CloseActivePlaylist();

    private async void OnSyncLikedClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.SyncLikedSongsAsync();
    }

    private async void OnPlayAllLikedClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.PlayAllLibraryTracksAsync(0);
    }

    private void OnPickCurrentPlaylistCoverClick(object sender, RoutedEventArgs e)
    {
        if (Vm?.ActivePlaylist is not { IsCloud: false } pl) return;
        var dlg = new Microsoft.Win32.OpenFileDialog
        {
            Filter = "图片文件 (*.jpg;*.jpeg;*.png;*.webp;*.bmp)|*.jpg;*.jpeg;*.png;*.webp;*.bmp",
        };
        if (dlg.ShowDialog() != true) return;
        try
        {
            var processed = CodaOmni.Windows.Services.PlaylistCoverService.ProcessLocalCoverFile(dlg.FileName);
            Vm.SetLocalPlaylistCover(pl, processed);
            Vm.ShowToast(Vm.StatusMessage);
        }
        catch (Exception ex)
        {
            Vm.ShowToast($"封面处理失败，已保留原封面：{ex.Message}");
        }
    }

    private void OnClearCurrentPlaylistCoverClick(object sender, RoutedEventArgs e)
    {
        if (Vm?.ActivePlaylist is not { IsCloud: false } pl) return;
        try
        {
            Vm.SetLocalPlaylistCover(pl, null);
            Vm.ShowToast(Vm.StatusMessage);
        }
        catch (Exception ex)
        {
            Vm.ShowToast($"移除封面失败，已保留原封面：{ex.Message}");
        }
    }

    private void OnImportPlaylistsClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        var dlg = new Microsoft.Win32.OpenFileDialog { Filter = "歌单 JSON 文件 (*.json)|*.json" };
        if (dlg.ShowDialog() != true) return;
        try
        {
            Vm.ImportLocalPlaylistsFromFile(dlg.FileName);
            Vm.ShowToast(Vm.StatusMessage);
        }
        catch (Exception ex)
        {
            Vm.ShowToast($"导入失败：{ex.Message}");
        }
    }

    private void OnExportCurrentPlaylistClick(object sender, RoutedEventArgs e)
    {
        if (Vm?.ActivePlaylist is not { IsCloud: false } pl) return;
        var dlg = new Microsoft.Win32.SaveFileDialog
        {
            Filter = "歌单 JSON 文件 (*.json)|*.json",
            FileName = $"{pl.Name}.json",
            DefaultExt = ".json",
        };
        if (dlg.ShowDialog() != true) return;
        try
        {
            Vm.ExportLocalPlaylistsToFile(dlg.FileName, pl);
            Vm.ShowToast(Vm.StatusMessage);
        }
        catch (Exception ex)
        {
            Vm.ShowToast($"导出失败：{ex.Message}");
        }
    }

    private void OnExportAllPlaylistsClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        var dlg = new Microsoft.Win32.SaveFileDialog
        {
            Filter = "歌单 JSON 文件 (*.json)|*.json",
            FileName = "coda-playlists.json",
            DefaultExt = ".json",
        };
        if (dlg.ShowDialog() != true) return;
        try
        {
            Vm.ExportLocalPlaylistsToFile(dlg.FileName);
            Vm.ShowToast(Vm.StatusMessage);
        }
        catch (Exception ex)
        {
            Vm.ShowToast($"导出失败：{ex.Message}");
        }
    }

    private async void OnLoadMoreLibraryClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.LoadMoreLibraryTracksAsync();
    }

    private async void OnLikedTrackClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: SongItem song }) return;
        var list = Vm.CurrentLibraryTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlayAllLibraryTracksAsync(Math.Max(0, idx));
    }

    private async void OnLibraryMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null || sender is not MenuItem { DataContext: SongItem song }) return;
        var list = Vm.CurrentLibraryTracks.ToList();
        var idx = list.FindIndex(s => s.SongKey == song.SongKey);
        await Vm.PlayAllLibraryTracksAsync(Math.Max(0, idx));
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
