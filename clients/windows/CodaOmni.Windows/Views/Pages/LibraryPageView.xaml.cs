// Windows 资料库（我喜欢的音乐）页后台逻辑：双击曲目列表立即开始播放。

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

    private async void OnSongListDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (Vm is not null && sender is ListBox lb && lb.ItemsSource is IList<SongItem> list && lb.SelectedIndex >= 0)
        {
            await Vm.PlaySongsAsync(list, lb.SelectedIndex);
        }
    }
}
