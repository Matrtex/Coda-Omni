// Windows 电影级通顶歌手详情页后台逻辑：自适应方/横幅肖像构图保人脸、返回、简介面板展开、星标关注、播放热门单曲与最新发行直达。

using System.ComponentModel;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class ArtistDetailPageView : UserControl
{
    // 方形/竖版歌手头像左右羽化遮罩：中央完整呈现清晰人脸，左右柔化无缝融入同源模糊氛围底图
    private static readonly LinearGradientBrush PortraitHorizontalFeatherMask = CreatePortraitFeatherMask();

    private MainViewModel? Vm => DataContext as MainViewModel;

    public ArtistDetailPageView()
    {
        InitializeComponent();
        var sourceDesc = DependencyPropertyDescriptor.FromProperty(Image.SourceProperty, typeof(Image));
        sourceDesc?.AddValueChanged(ArtistHeroPortrait, OnPortraitSourceChanged);
        IsVisibleChanged += (_, _) =>
        {
            if (!IsVisible) ArtistBioPanel.Visibility = Visibility.Collapsed;
            else UpdatePortraitFraming();
        };
        Unloaded += (_, _) => sourceDesc?.RemoveValueChanged(ArtistHeroPortrait, OnPortraitSourceChanged);
    }

    private void OnPortraitSourceChanged(object? sender, EventArgs e) => UpdatePortraitFraming();

    /// 按歌手肖像真实宽高比自动切换构图：横幅大片全幅铺满；1:1 方形或竖版写真居中完整展示全脸并柔羽化左右两翼融入模糊背景。
    private void UpdatePortraitFraming()
    {
        if (ArtistHeroPortrait.Source is BitmapSource bmp && bmp.PixelWidth > 0 && bmp.PixelHeight > 0)
        {
            var aspect = (double)bmp.PixelWidth / bmp.PixelHeight;
            if (aspect >= 1.45)
            {
                ArtistHeroPortrait.Stretch = Stretch.UniformToFill;
                ArtistHeroPortrait.OpacityMask = null;
                ArtistHeroBackdrop.Visibility = Visibility.Collapsed;
                return;
            }
        }
        ArtistHeroPortrait.Stretch = Stretch.Uniform;
        ArtistHeroPortrait.OpacityMask = PortraitHorizontalFeatherMask;
        ArtistHeroBackdrop.Visibility = Visibility.Visible;
    }

    private static LinearGradientBrush CreatePortraitFeatherMask()
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 0.00));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xB8, 0, 0, 0), 0.11));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.22));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.78));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xB8, 0, 0, 0), 0.89));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 1.00));
        brush.Freeze();
        return brush;
    }

    private async void OnBackClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.NavigateBackFromDetailAsync();
    }

    private void OnToggleInfoPanelClick(object sender, RoutedEventArgs e) =>
        ArtistBioPanel.Visibility = ArtistBioPanel.Visibility == Visibility.Visible
            ? Visibility.Collapsed
            : Visibility.Visible;

    private void OnToggleFollowClick(object sender, RoutedEventArgs e) => Vm?.ToggleFollowActiveArtist();

    private async void OnPlayAllArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && Vm.ArtistHotSongs.Count > 0)
        {
            await Vm.PlaySongsAsync(Vm.ArtistHotSongs.ToList(), 0);
        }
    }

    private async void OnLatestAlbumClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm?.ArtistLatestAlbum is { } latest)
        {
            await Vm.OpenAlbumDetailAsync(latest.SourceId, latest.Id, latest.Name, latest.ArtistName);
        }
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
