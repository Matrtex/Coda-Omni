// Windows 设置与关于页面后台逻辑：转发主题波纹切换、音质偏好、关闭后台常驻行为、桌面歌词、检查更新与静默热更新操作。

using System.ComponentModel;
using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views.Pages;

public partial class SettingsPageView : UserControl
{
    public event EventHandler? ToggleThemeRequested;
    public event EventHandler? ToggleDesktopLyricsRequested;

    private MainViewModel? _boundVm;
    private MainViewModel? Vm => DataContext as MainViewModel;

    public SettingsPageView()
    {
        InitializeComponent();
        DataContextChanged += (_, _) => RebindVm();
        Loaded += (_, _) =>
        {
            RebindVm();
            UpdateOptionChipHighlights();
        };
    }

    private void RebindVm()
    {
        if (_boundVm is not null) _boundVm.PropertyChanged -= OnVmPropertyChanged;
        _boundVm = Vm;
        if (_boundVm is not null) _boundVm.PropertyChanged += OnVmPropertyChanged;
    }

    private void OnVmPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MainViewModel.PreferredQuality)
            or nameof(MainViewModel.CloseBehavior)
            or nameof(MainViewModel.IsLightTheme))
        {
            Dispatcher.BeginInvoke(DispatcherPriority.Loaded, UpdateOptionChipHighlights);
        }
    }

    private void UpdateOptionChipHighlights()
    {
        if (Vm is null) return;
        ApplyChipHighlight(BtnQualityLossless, Vm.PreferredQuality == "lossless");
        ApplyChipHighlight(BtnQualityHigh, Vm.PreferredQuality == "high");
        ApplyChipHighlight(BtnQualityStandard, Vm.PreferredQuality == "standard");

        ApplyChipHighlight(BtnCloseAsk, Vm.CloseBehavior == "ask");
        ApplyChipHighlight(BtnCloseMinimize, Vm.CloseBehavior == "minimize");
        ApplyChipHighlight(BtnCloseExit, Vm.CloseBehavior == "exit");
    }

    private static void ApplyChipHighlight(Button btn, bool active)
    {
        if (active)
        {
            btn.SetResourceReference(BackgroundProperty, "ChipActiveBgBrush");
            btn.SetResourceReference(BorderBrushProperty, "ChipActiveEdgeBrush");
            btn.SetResourceReference(ForegroundProperty, "ChipActiveFgBrush");
            btn.FontWeight = FontWeights.SemiBold;
        }
        else
        {
            btn.ClearValue(BackgroundProperty);
            btn.ClearValue(BorderBrushProperty);
            btn.ClearValue(ForegroundProperty);
            btn.ClearValue(FontWeightProperty);
        }
    }

    private void OnBackHomeClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) Vm.ActivePage = "home";
    }

    private void OnToggleThemeClick(object sender, RoutedEventArgs e) =>
        ToggleThemeRequested?.Invoke(this, EventArgs.Empty);

    private void OnToggleLyricsClick(object sender, RoutedEventArgs e) =>
        ToggleDesktopLyricsRequested?.Invoke(this, EventArgs.Empty);

    private void OnQualitySelectClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string q })
        {
            Vm.PreferredQuality = q;
            Vm.StatusMessage = $"已切换默认音质为：{Vm.PreferredQualityLabel}";
        }
    }

    private void OnCloseBehaviorSelectClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null && sender is Button { Tag: string mode })
        {
            Vm.CloseBehavior = mode;
            Vm.StatusMessage = $"已更新关闭行为：{Vm.CloseBehaviorLabel}";
        }
    }

    private async void OnCheckUpdateClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.CheckForUpdatesAsync();
    }

    private async void OnApplyHotUpdateClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.ApplyHotUpdateAsync();
    }

    private async void OnHotRefreshClick(object sender, RoutedEventArgs e)
    {
        if (Vm is not null) await Vm.HotRefreshRuntimeAsync();
    }

    private void OnOpenReleasePageClick(object sender, RoutedEventArgs e) =>
        Vm?.OpenReleasePage();

    private void OnOpenInstallFolderClick(object sender, RoutedEventArgs e)
    {
        if (Vm is null) return;
        try
        {
            Process.Start(new ProcessStartInfo("explorer.exe", Vm.InstallDirectoryLabel) { UseShellExecute = true });
        }
        catch
        {
            // 忽略资源管理器打开异常
        }
    }
}
