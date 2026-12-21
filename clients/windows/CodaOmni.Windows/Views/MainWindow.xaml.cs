// Windows 原生主窗口外壳后台逻辑：托管 DWM Mica 材质、深浅主题字典、内置 Bridge 进程、系统媒体键与对话框调度。

using System.IO;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;
using CodaOmni.Windows.ViewModels;

namespace CodaOmni.Windows.Views;

public partial class MainWindow : Window
{
    private readonly MainViewModel _vm = new();
    private readonly BridgeProcessHost _bridgeHost = new();
    private DesktopLyricsWindow? _lyricsWindow;
    private ResourceDictionary? _lightThemeDict;

    public MainWindow()
    {
        InitializeComponent();
        DataContext = _vm;
        _vm.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(MainViewModel.ActivePage))
            {
                SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.IsLightTheme);
            }
        };
        SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.IsLightTheme);
        SourceInitialized += (_, _) => DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !_vm.IsLightTheme);
        Loaded += async (_, _) => await OnWindowLoadedAsync();
        Closed += (_, _) =>
        {
            _lyricsWindow?.Close();
            _bridgeHost.Dispose();
        };
        PreviewKeyDown += OnWindowPreviewKeyDown;
    }

    private void ApplyThemeMode(bool light)
    {
        _vm.IsLightTheme = light;
        var merged = Application.Current.Resources.MergedDictionaries;
        if (light)
        {
            _lightThemeDict ??= new ResourceDictionary
            {
                Source = new Uri("pack://application:,,,/Styles/CodaThemeLight.xaml", UriKind.Absolute)
            };
            if (!merged.Contains(_lightThemeDict)) merged.Add(_lightThemeDict);
        }
        else if (_lightThemeDict is not null)
        {
            merged.Remove(_lightThemeDict);
        }
        DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: !light);
        SidebarControl.UpdateActiveHighlight(_vm.ActivePage, _vm.IsLightTheme);
        SyncLiquidGlassBackdrop();
    }

    private async Task OnWindowLoadedAsync()
    {
        var args = Environment.GetCommandLineArgs();
        var demoIdx = Array.IndexOf(args, "--screenshot-demo");
        if (demoIdx >= 0 && demoIdx + 1 < args.Length)
        {
            var outDir = args[demoIdx + 1];
            Directory.CreateDirectory(outDir);
            ShowcaseDemoService.Populate(_vm);
            _vm.ActivePage = "home";
            await CaptureVisualAsync(Path.Combine(outDir, "win-home-dark.png"));
            _vm.ActivePage = "lyrics";
            await CaptureVisualAsync(Path.Combine(outDir, "win-lyrics-dark.png"));
            ApplyThemeMode(light: true);
            _vm.ActivePage = "home";
            await CaptureVisualAsync(Path.Combine(outDir, "win-home-light.png"));
            Application.Current.Shutdown(0);
            return;
        }
        await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
        await _vm.InitializeAsync();
    }

    private async Task CaptureVisualAsync(string outPath)
    {
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        SyncLiquidGlassBackdrop();
        await Task.Delay(180);
        SyncLiquidGlassBackdrop();
        var targetVisual = RootViewportGrid;
        var dpi = VisualTreeHelper.GetDpi(targetVisual);
        var pxW = Math.Max(1, (int)Math.Round(targetVisual.ActualWidth * dpi.DpiScaleX));
        var pxH = Math.Max(1, (int)Math.Round(targetVisual.ActualHeight * dpi.DpiScaleY));
        var rtb = new RenderTargetBitmap(pxW, pxH, dpi.PixelsPerInchX, dpi.PixelsPerInchY, PixelFormats.Pbgra32);
        rtb.Render(targetVisual);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(rtb));
        using var fs = File.Create(outPath);
        encoder.Save(fs);
    }

    private void SyncLiquidGlassBackdrop()
    {
        if (FloatingPlayerBar is not null && MainContentScroll is not null)
        {
            FloatingPlayerBar.SyncBackdrop(MainContentScroll);
        }
    }

    private void OnWorkspaceVisualChanged(object sender, RoutedEventArgs e) => SyncLiquidGlassBackdrop();
    private void OnFloatingBarVisualChanged(object? sender, EventArgs e) => SyncLiquidGlassBackdrop();
    private void OnToggleThemeRequested(object? sender, EventArgs e) => ApplyThemeMode(!_vm.IsLightTheme);

    private void OnToggleDesktopLyricsRequested(object? sender, EventArgs e)
    {
        if (_lyricsWindow is { IsVisible: true })
        {
            _lyricsWindow.Hide();
            return;
        }
        _lyricsWindow ??= new DesktopLyricsWindow { DataContext = _vm };
        _lyricsWindow.Show();
    }

    private void OnImportAudioRequested(object? sender, EventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择本地音频文件",
            Multiselect = true,
            Filter = "音频文件|*.mp3;*.flac;*.m4a;*.wav;*.aac;*.ogg|所有文件|*.*"
        };
        if (dlg.ShowDialog() == true)
        {
            _vm.ImportFiles(dlg.FileNames);
            _vm.ActivePage = "home";
        }
    }

    private async void OnInstallPluginRequested(object? sender, EventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择 .codaplugin / .qplug 插件包",
            Filter = "音乐平台插件包|*.codaplugin;*.qplug;*.zip"
        };
        if (dlg.ShowDialog() == true)
        {
            await _vm.InstallPluginZipAsync(dlg.FileName);
        }
    }

    private async void OnRefreshBridgeRequested(object? sender, EventArgs e)
    {
        await _bridgeHost.EnsureStartedAsync(_vm.BridgeUrl);
        await _vm.InitializeAsync();
    }

    private async void OnPlatformLoginRequested(object? sender, PlatformAccountItem platform)
    {
        var dlg = new PlatformAuthDialog(_vm.AuthClient, platform, _vm.IsLightTheme) { Owner = this };
        if (dlg.ShowDialog() == true)
        {
            await _vm.RefreshPlatformAccountsAsync();
            await _vm.RefreshRecommendAsync();
            var who = string.IsNullOrWhiteSpace(dlg.LoggedInNickname) ? string.Empty : $"（{dlg.LoggedInNickname}）";
            _vm.StatusMessage = $"已登录「{platform.Name}」{who}";
        }
    }

    private async void OnWindowPreviewKeyDown(object sender, KeyEventArgs e)
    {
        switch (e.Key)
        {
            case Key.MediaPlayPause:
                _vm.TogglePlayPause();
                e.Handled = true;
                break;
            case Key.MediaNextTrack:
                await _vm.PlayNextAsync(true);
                e.Handled = true;
                break;
            case Key.MediaPreviousTrack:
                await _vm.PlayPreviousAsync();
                e.Handled = true;
                break;
        }
    }

    private void OnWindowDrop(object sender, DragEventArgs e)
    {
        if (e.Data.GetDataPresent(DataFormats.FileDrop) &&
            e.Data.GetData(DataFormats.FileDrop) is string[] files)
        {
            _vm.ImportFiles(files);
            _vm.ActivePage = "home";
        }
    }
}
