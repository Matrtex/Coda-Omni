// Windows 液态玻璃侧边导航栏控件后台逻辑：负责导航切换、平台筛选、深浅主题与桌面歌词入口。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Shell;

public partial class SidebarView : UserControl
{
    public event EventHandler? ToggleThemeRequested;
    public event EventHandler? ToggleDesktopLyricsRequested;

    private MainViewModel? Vm => DataContext as MainViewModel;

    public SidebarView()
    {
        InitializeComponent();
    }

    public void UpdateActiveHighlight(string activePage, bool isLightTheme)
    {
        var activeBg = isLightTheme
            ? new SolidColorBrush(Color.FromArgb(0x18, 0x14, 0x1A, 0x28))
            : new SolidColorBrush(Color.FromArgb(0x24, 0xFF, 0xFF, 0xFF));
        foreach (var child in SidebarNavPanel.Children)
        {
            if (child is not Button btn || btn.Tag is not string tag) continue;
            var isActive = string.Equals(tag, activePage, StringComparison.Ordinal);
            btn.Background = isActive ? activeBg : Brushes.Transparent;
            btn.FontWeight = isActive ? FontWeights.SemiBold : FontWeights.Medium;
        }
    }

    private void OnNavClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string page }) Vm.ActivePage = page;
    }

    private async void OnSelectPlatformClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string sourceId })
        {
            await Vm.SelectPlatformFilterAsync(sourceId);
        }
    }

    private void OnToggleThemeClick(object sender, RoutedEventArgs e) =>
        ToggleThemeRequested?.Invoke(this, EventArgs.Empty);

    private void OnToggleDesktopLyrics(object sender, RoutedEventArgs e) =>
        ToggleDesktopLyricsRequested?.Invoke(this, EventArgs.Empty);
}
