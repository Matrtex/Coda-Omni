// Windows 平台与账号管理页后台逻辑：处理平台筛选、扫码登录委托、资料库同步与高级扩展管理。

using System.Windows;
using System.Windows.Controls;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class PlatformsPageView : UserControl
{
    public event EventHandler<PlatformAccountItem>? PlatformLoginRequested;
    public event EventHandler? RefreshBridgeRequested;
    public event EventHandler? InstallPluginRequested;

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

    private async void OnConnectSingleCatalogClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is FrameworkElement { DataContext: PluginRepoPluginItem item })
        {
            await Vm.ConnectSingleCatalogPlatformAsync(item);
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

    private void OnRefreshBridgeClick(object sender, RoutedEventArgs e) =>
        RefreshBridgeRequested?.Invoke(this, EventArgs.Empty);

    private void OnInstallPluginClick(object sender, RoutedEventArgs e) =>
        InstallPluginRequested?.Invoke(this, EventArgs.Empty);

    private async void OnInstallLxClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.InstallLxScriptAsync();
    }

    private async void OnPushSyncClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.PushSyncAsync();
    }

    private async void OnPullSyncClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.PullSyncAsync();
    }
}
