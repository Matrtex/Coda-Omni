// Windows 主页视图后台逻辑：处理空态云端平台勾选接入、音频导入委托与卡片点击播放。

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

    private async void OnFetchRepoClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.FetchPluginRepoAsync();
    }

    private async void OnInstallSelectedRepoClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.InstallSelectedRepoPluginsAsync();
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
}
