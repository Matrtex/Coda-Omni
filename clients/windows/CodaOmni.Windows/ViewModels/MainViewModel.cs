// Windows 原生主窗口视图模型核心：统筹页面导航状态、Bridge 连接初始化与 INotifyPropertyChanged 基础设施。

using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Windows;
using System.Windows.Threading;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel : INotifyPropertyChanged
{
    private readonly BridgeClient _bridge = new();
    private readonly LocalLibraryService _library = new();
    private readonly NativeAudioEngine _audio = new();
    private readonly DispatcherTimer _sleepTimer = new();

    private string _activePage = "home";
    private string _statusMessage = "就绪 · 拖入本地音频或连接自托管 Bridge 开始聆听";
    private string _bridgeUrl = "http://127.0.0.1:4318";
    private string _lxScriptInput = string.Empty;
    private bool _bridgeOnline;

    public event PropertyChangedEventHandler? PropertyChanged;

    public BridgeAuthClient AuthClient => _bridge.Auth;

    public ObservableCollection<SongItem> LocalTracks { get; } = new();
    public ObservableCollection<SongItem> RecommendTracks { get; } = new();
    public IEnumerable<SongItem> FeaturedTracks => RecommendTracks.Take(4);
    public IEnumerable<SongItem> RecentAlbumTracks => LocalTracks.Take(5);
    public ObservableCollection<SongItem> LikedSongs { get; } = new();
    public ObservableCollection<SongItem> SearchResults { get; } = new();
    public ObservableCollection<PluginSummary> Plugins { get; } = new();
    public ObservableCollection<LyricLineItem> LyricLines { get; } = new();
    public ObservableCollection<CommentItem> Comments { get; } = new();
    public ObservableCollection<ListeningRecordItem> RecentRecords { get; } = new();

    public List<ListeningRecordItem> History { get; private set; } = new();

    public string ActivePage
    {
        get => _activePage;
        set
        {
            if (SetField(ref _activePage, value))
            {
                OnPropertyChanged(nameof(HomeVisibility));
                OnPropertyChanged(nameof(SearchVisibility));
                OnPropertyChanged(nameof(LikedVisibility));
                OnPropertyChanged(nameof(LyricsVisibility));
                OnPropertyChanged(nameof(ReportVisibility));
                OnPropertyChanged(nameof(PluginsVisibility));
            }
        }
    }

    public Visibility HomeVisibility => ActivePage == "home" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SearchVisibility => ActivePage == "search" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LikedVisibility => ActivePage == "liked" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LyricsVisibility => ActivePage == "lyrics" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ReportVisibility => ActivePage == "report" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility PluginsVisibility => ActivePage == "plugins" ? Visibility.Visible : Visibility.Collapsed;

    public string BridgeUrl
    {
        get => _bridgeUrl;
        set
        {
            if (SetField(ref _bridgeUrl, value)) _bridge.BaseUrl = value;
        }
    }

    public string LxScriptInput
    {
        get => _lxScriptInput;
        set => SetField(ref _lxScriptInput, value);
    }

    public string StatusMessage
    {
        get => _statusMessage;
        set => SetField(ref _statusMessage, value);
    }

    public bool BridgeOnline
    {
        get => _bridgeOnline;
        set => SetField(ref _bridgeOnline, value);
    }

    public MainViewModel()
    {
        foreach (var s in _library.LoadLikedSongs()) LikedSongs.Add(s);
        History = _library.LoadHistory();
        RefreshRecentRecords();
        InitializePlaybackBindings();
    }

    public async Task InitializeAsync()
    {
        _bridge.BaseUrl = BridgeUrl;
        BridgeOnline = await _bridge.CheckHealthAsync();
        if (BridgeOnline)
        {
            await RefreshPluginsAsync();
            await RefreshPlatformAccountsAsync();
            await RefreshRecommendAsync();
            NotifyHomeContentChanged();
            StatusMessage = $"已连接桥接引擎 ({BridgeUrl}) · 已接入 {PlatformAccounts.Count} 个平台";
        }
        else
        {
            NotifyHomeContentChanged();
            StatusMessage = "离线本地模式（可直接拖入本地音频，或将 coda-bridge.exe 放在同目录自动启动）";
        }
    }

    private bool SetField<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return false;
        field = value;
        OnPropertyChanged(name);
        return true;
    }

    private void OnPropertyChanged([CallerMemberName] string? name = null) =>
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
}
