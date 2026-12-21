// Windows 聚合搜索页后台逻辑：触发跨平台检索与双击列表播放。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class SearchPageView : UserControl
{
    private MainViewModel? Vm => DataContext as MainViewModel;

    public SearchPageView()
    {
        InitializeComponent();
    }

    private async void OnSearchClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        await Vm.SearchAsync();
        Vm.ActivePage = "search";
    }

    private async void OnSongListDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is ListBox lb && lb.ItemsSource is IList<SongItem> list && lb.SelectedIndex >= 0)
        {
            await Vm.PlaySongsAsync(list, lb.SelectedIndex);
        }
    }
}
