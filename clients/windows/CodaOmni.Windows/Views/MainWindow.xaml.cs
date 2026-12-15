// Windows 原生主窗口后台逻辑：接入 Win11 DWM Mica 材质、六大页面切换、进度拖动、歌词偏移与独立桌面歌词窗控制。

using System.IO;
using System.Windows;
using System.Windows.Controls;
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
    private DesktopLyricsWindow? _lyricsWindow;

    public MainWindow()
    {
        InitializeComponent();
        DataContext = _vm;
        SourceInitialized += (_, _) => DwmGlassHelper.ApplyNativeBackdrop(this, darkMode: true);
        Loaded += async (_, _) => await OnWindowLoadedAsync();
        Closed += (_, _) => _lyricsWindow?.Close();
        PreviewKeyDown += OnWindowPreviewKeyDown;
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
            Application.Current.Shutdown(0);
            return;
        }
        await _vm.InitializeAsync();
    }

    private async Task CaptureVisualAsync(string outPath)
    {
        await Dispatcher.Yield(DispatcherPriority.ApplicationIdle);
        await Task.Delay(180);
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

    private async void OnInstallLxClick(object sender, RoutedEventArgs e) => await _vm.InstallLxScriptAsync();
    private async void OnPushSyncClick(object sender, RoutedEventArgs e) => await _vm.PushSyncAsync();
    private async void OnPullSyncClick(object sender, RoutedEventArgs e) => await _vm.PullSyncAsync();

    private void OnNavClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button btn || btn.Tag is not string page) return;
        _vm.ActivePage = page;
    }

    private void OnImportAudioClick(object sender, RoutedEventArgs e)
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

    private async void OnInstallPluginClick(object sender, RoutedEventArgs e)
    {
        var dlg = new OpenFileDialog
        {
            Title = "选择 .codaplugin 插件包",
            Filter = "Coda 插件包|*.codaplugin;*.zip"
        };
        if (dlg.ShowDialog() == true)
        {
            await _vm.InstallPluginZipAsync(dlg.FileName);
        }
    }

    private async void OnRefreshBridgeClick(object sender, RoutedEventArgs e) => await _vm.InitializeAsync();

    private async void OnSearchClick(object sender, RoutedEventArgs e)
    {
        await _vm.SearchAsync();
        _vm.ActivePage = "search";
    }

    private async void OnSongListDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (sender is ListBox lb && lb.ItemsSource is IList<SongItem> list && lb.SelectedIndex >= 0)
        {
            await _vm.PlaySongsAsync(list, lb.SelectedIndex);
        }
    }

    private void OnLyricLineDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (sender is ListBox lb && lb.SelectedItem is LyricLineItem line)
        {
            _vm.SeekToMs(line.StartMs);
        }
    }

    private void OnProgressSeekCompleted(object sender, MouseButtonEventArgs e)
    {
        if (sender is Slider slider)
        {
            _vm.SeekToMs((long)(slider.Value * 1000.0));
        }
    }

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => _vm.TogglePlayPause();

    private async void OnPrevClick(object sender, RoutedEventArgs e) => await _vm.PlayPreviousAsync();

    private async void OnNextClick(object sender, RoutedEventArgs e) => await _vm.PlayNextAsync(true);

    private void OnLikeClick(object sender, RoutedEventArgs e) => _vm.ToggleLikeCurrent();

    private void OnCycleLoopClick(object sender, RoutedEventArgs e) => _vm.CycleLoopMode();

    private void OnCycleSleepClick(object sender, RoutedEventArgs e) => _vm.CycleSleepTimer();

    private void OnLyricOffsetMinus(object sender, RoutedEventArgs e) => _vm.AdjustLyricOffset(-500);

    private void OnLyricOffsetPlus(object sender, RoutedEventArgs e) => _vm.AdjustLyricOffset(500);

    private void OnToggleDesktopLyrics(object sender, RoutedEventArgs e)
    {
        if (_lyricsWindow is { IsVisible: true })
        {
            _lyricsWindow.Hide();
            return;
        }
        _lyricsWindow ??= new DesktopLyricsWindow { DataContext = _vm };
        _lyricsWindow.Show();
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
