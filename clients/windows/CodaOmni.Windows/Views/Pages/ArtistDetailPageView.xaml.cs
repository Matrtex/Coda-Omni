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
        SizeChanged += (_, e) => UpdateResponsiveLayout(e.NewSize.Width);
        IsVisibleChanged += (_, _) =>
        {
            if (!IsVisible) ArtistBioPanel.Visibility = Visibility.Collapsed;
            else
            {
                UpdateResponsiveLayout(ActualWidth);
                UpdatePortraitFraming();
            }
        };
        Unloaded += (_, _) => sourceDesc?.RemoveValueChanged(ArtistHeroPortrait, OnPortraitSourceChanged);
    }

    private void UpdateResponsiveLayout(double width)
    {
        if (width <= 1.0) return;
        var heroH = Math.Round(Math.Clamp(width * 0.27, 380.0, 480.0));
        if (Math.Abs(ArtistHeroBanner.Height - heroH) > 1.0)
        {
            ArtistHeroBanner.Height = heroH;
        }
        UpdatePortraitFraming();
        var songsAvail = Math.Max(300.0, width - 72.0 - 316.0);
        var songCols = Services.ResponsiveGridHelper.ComputeColumns(songsAvail, 300.0, 2, 4);
        Vm?.UpdateArtistSongsColumns(songCols);
        var albumAvail = Math.Max(300.0, width - 72.0);
        var albumCols = Services.ResponsiveGridHelper.ComputeColumns(albumAvail, 202.0, 4, 8);
        Vm?.UpdateArtistAlbumColumns(albumCols);
    }

    private void OnPortraitSourceChanged(object? sender, EventArgs e) => UpdatePortraitFraming();

    /// 按歌手肖像真实宽高比平衡画幅：横幅全幅铺满；方图/竖图以 1.36:1 居中宽画幅锚定顶部完整保人脸，仅最外侧 12.5% 羽化融入克制柔焦两翼。
    private void UpdatePortraitFraming()
    {
        var aspect = 1.0;
        if (ArtistHeroPortrait.Source is BitmapSource bmp && bmp.PixelWidth > 0 && bmp.PixelHeight > 0)
        {
            aspect = (double)bmp.PixelWidth / bmp.PixelHeight;
            if (aspect >= 1.45)
            {
                ArtistPortraitFrame.Width = double.NaN;
                ArtistPortraitFrame.HorizontalAlignment = HorizontalAlignment.Stretch;
                ArtistPortraitFrame.OpacityMask = null;
                ArtistHeroPortrait.Stretch = Stretch.UniformToFill;
                ArtistHeroBackdrop.Visibility = Visibility.Collapsed;
                return;
            }
        }
        var heroH = ArtistHeroBanner.Height > 1.0 ? ArtistHeroBanner.Height : 420.0;
        var bannerW = ActualWidth > 1.0 ? ActualWidth : 1060.0;
        // 宽屏与默认窗口下保持饱满 1.36:1 肖像主体（最高不超出视口宽），大幅收窄两侧虚化区域同时完整露出全脸
        var targetRatio = Math.Clamp(Math.Max(aspect * 1.24, 1.36), 1.08, 1.42);
        var targetW = Math.Round(Math.Min(bannerW, Math.Max(heroH * targetRatio, bannerW * 0.56)));
        ArtistPortraitFrame.HorizontalAlignment = HorizontalAlignment.Center;
        ArtistPortraitFrame.Width = targetW;
        ArtistPortraitFrame.OpacityMask = targetW >= bannerW - 4.0 ? null : PortraitHorizontalFeatherMask;
        ArtistHeroPortrait.Stretch = Stretch.UniformToFill;
        ArtistHeroBackdrop.Visibility = targetW >= bannerW - 4.0 ? Visibility.Collapsed : Visibility.Visible;
    }

    private static LinearGradientBrush CreatePortraitFeatherMask()
    {
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0.5), EndPoint = new Point(1, 0.5) };
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0x00, 0, 0, 0), 0.00));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xA8, 0, 0, 0), 0.055));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.125));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xFF, 0, 0, 0), 0.875));
        brush.GradientStops.Add(new GradientStop(Color.FromArgb(0xA8, 0, 0, 0), 0.945));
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

    private void OnArtistSongsMoreClick(object sender, RoutedEventArgs e) =>
        Vm?.OpenHomeCollection("artist-songs");

    private void OnArtistAlbumsHeaderClick(object sender, MouseButtonEventArgs e) =>
        Vm?.OpenHomeCollection("artist-albums");

    private void OnArtistAlbumsMoreClick(object sender, RoutedEventArgs e) =>
        Vm?.OpenHomeCollection("artist-albums");

    private async void OnRetryArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm?.ActiveArtist is { } ar)
            await Vm.OpenArtistDetailAsync(ar.SourceId, ar.Id, ar.Name, pushHistory: false);
    }

    private async void OnArtistAlbumClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: AlbumItem album }) return;
        await Vm.OpenAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
    }
}
