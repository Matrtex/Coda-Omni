// Windows 原生主窗口后台逻辑：接入 Win11 DWM Mica 材质、拖放导入音频与独立桌面歌词窗控制。

using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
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
        Loaded += async (_, _) => await _vm.InitializeAsync();
        Closed += (_, _) => _lyricsWindow?.Close();
    }

    private void OnNavClick(object sender, RoutedEventArgs e)
    {
        if (sender is not Button btn || btn.Tag is not string page) return;
        _vm.ActivePage = page;
        TracksListBox.ItemsSource = page switch
        {
            "search" => _vm.SearchResults,
            "liked" => _vm.LikedSongs,
            _ => _vm.LocalTracks
        };
        if (page == "report")
        {
            var r = _vm.Report;
            _vm.StatusMessage = $"近 30 天听歌报告：累计 {r.TotalMinutes} 分钟 · {r.TotalPlays} 次播放 · {r.UniqueSongs} 首不同曲目 · 偏爱 {r.PeakHour:D2}:00";
        }
        else if (page == "plugins")
        {
            _vm.StatusMessage = $"已安装 {_vm.Plugins.Count} 个 .codaplugin 插件（纯净宿主，不内置任何平台插件）";
        }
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
            TracksListBox.ItemsSource = _vm.LocalTracks;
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
        TracksListBox.ItemsSource = _vm.SearchResults;
    }

    private async void OnTrackDoubleClick(object sender, MouseButtonEventArgs e)
    {
        if (TracksListBox.ItemsSource is IList<SongItem> list && TracksListBox.SelectedIndex >= 0)
        {
            await _vm.PlaySongsAsync(list, TracksListBox.SelectedIndex);
        }
    }

    private void OnTogglePlayClick(object sender, RoutedEventArgs e) => _vm.TogglePlayPause();

    private async void OnPrevClick(object sender, RoutedEventArgs e) => await _vm.PlayPreviousAsync();

    private async void OnNextClick(object sender, RoutedEventArgs e) => await _vm.PlayNextAsync(true);

    private void OnLikeClick(object sender, RoutedEventArgs e) => _vm.ToggleLikeCurrent();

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
            TracksListBox.ItemsSource = _vm.LocalTracks;
        }
    }
}
