// Windows 平台与账号管理页后台逻辑：处理内置平台开关、浏览筛选、扫码登录委托、歌单同步与本地音频导入。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class PlatformsPageView : UserControl
{
    public event EventHandler<PlatformAccountItem>? PlatformLoginRequested;
    public event EventHandler? ImportAudioRequested;
    public event EventHandler? RefreshBridgeRequested;
    public event EventHandler? InstallPluginRequested;
    public event EventHandler? InstallLxFileRequested;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public PlatformsPageView()
    {
        InitializeComponent();
    }

    private async void OnSelectPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string sourceId })
        {
            await Vm.SelectPlatformFilterAsync(sourceId);
        }
    }

    private void OnOpenPlatformLoginClick(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { DataContext: PlatformAccountItem platform })
        {
            PlatformLoginRequested?.Invoke(this, platform);
        }
    }

    private async void OnTogglePlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: PlatformAccountItem platform })
        {
            await Vm.TogglePlatformAsync(platform);
        }
    }

    private async void OnSyncPlatformLibraryClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: PlatformAccountItem platform })
        {
            await Vm.SyncPlatformLibraryAsync(platform);
        }
    }

    private async void OnLogoutPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: PlatformAccountItem platform })
        {
            await Vm.LogoutPlatformAsync(platform);
        }
    }

    private void OnToggleAdvancedClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) Vm.ShowAdvancedExtensions = !Vm.ShowAdvancedExtensions;
    }

    private async void OnFetchRepoClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.FetchPluginRepoAsync();
    }

    private async void OnRepoUrlKeyDown(object sender, KeyEventArgs e)
    {
        if (e.Key == Key.Enter && Vm is not null)
        {
            await Vm.FetchPluginRepoAsync();
        }
    }

    private void OnImportAudioClick(object sender, RoutedEventArgs e) =>
        ImportAudioRequested?.Invoke(this, EventArgs.Empty);

    private void OnRefreshBridgeClick(object sender, RoutedEventArgs e) =>
        RefreshBridgeRequested?.Invoke(this, EventArgs.Empty);

    private void OnInstallPluginClick(object sender, RoutedEventArgs e) =>
        InstallPluginRequested?.Invoke(this, EventArgs.Empty);

    private void OnInstallLxFileClick(object sender, RoutedEventArgs e) =>
        InstallLxFileRequested?.Invoke(this, EventArgs.Empty);

    private async void OnPushSyncClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.PushSyncAsync();
    }

    private async void OnPullSyncClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.PullSyncAsync();
    }
}
