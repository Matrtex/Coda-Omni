// Windows 听歌报告页视图后台逻辑：支持点击最近播放记录直接续播与右键队列操作。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class ReportPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public ReportPageView()
    {
        InitializeComponent();
    }

    private async void OnRecordClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is null || sender is not FrameworkElement { DataContext: ListeningRecordItem rec }) return;
        var list = Vm.RecentRecords.Select(r => r.Song).ToList();
        var idx = list.FindIndex(s => s.SongKey == rec.Song.SongKey);
        await Vm.PlaySongsAsync(list, Math.Max(0, idx));
    }

    private async void OnMenuPlayClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: ListeningRecordItem rec })
        {
            await Vm.PlaySongsAsync(new[] { rec.Song }, 0);
        }
    }

    private void OnMenuPlayNextClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: ListeningRecordItem rec })
        {
            Vm.PlayNextInQueue(rec.Song);
        }
    }

    private void OnMenuAddQueueClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: ListeningRecordItem rec })
        {
            Vm.AddToPlayQueue(rec.Song);
        }
    }

    private async void OnMenuArtistClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: ListeningRecordItem rec })
        {
            await Vm.OpenArtistFromSongAsync(rec.Song);
        }
    }

    private async void OnMenuAlbumClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is MenuItem { DataContext: ListeningRecordItem rec })
        {
            await Vm.OpenAlbumFromSongAsync(rec.Song);
        }
    }
}
