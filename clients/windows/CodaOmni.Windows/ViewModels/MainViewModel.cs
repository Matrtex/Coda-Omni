// Windows 原生主窗口视图模型核心：统筹页面导航状态、内置多平台推荐初始化、加载态与 INotifyPropertyChanged 基础设施。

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
    private string _previousPage = "home";
    private string _statusMessage = string.Empty;
    private string _bridgeUrl = "http://127.0.0.1:4318";
    private string _lxScriptInput = string.Empty;
    private bool _bridgeOnline;
    private bool _isLoadingHome;

    public event PropertyChangedEventHandler? PropertyChanged;

    public BridgeAuthClient AuthClient => _bridge.Auth;

    public ObservableCollection<SongItem> LocalTracks { get; } = new();
    public ObservableCollection<SongItem> RecommendTracks { get; } = new();
    public ObservableCollection<UserPlaylistItem> RecommendPlaylists { get; } = new();
    public ObservableCollection<AlbumItem> RecommendAlbums { get; } = new();
    public ObservableCollection<SongItem> LikedSongs { get; } = new();
    public ObservableCollection<UserPlaylistItem> UserPlaylists { get; } = new();
    public ObservableCollection<PlaylistGroupItem> GroupedUserPlaylists { get; } = new();
    public ObservableCollection<SongItem> ActivePlaylistTracks { get; } = new();
    public ObservableCollection<SongItem> SearchResults { get; } = new();
    public ObservableCollection<ArtistItem> SearchArtists { get; } = new();
    public ObservableCollection<AlbumItem> SearchAlbums { get; } = new();
    public ObservableCollection<string> HotSearchKeywords { get; } = new();
    public ObservableCollection<SongItem> ArtistHotSongs { get; } = new();
    public ObservableCollection<AlbumItem> ArtistAlbums { get; } = new();
    public ObservableCollection<SongItem> AlbumTracks { get; } = new();
    public ObservableCollection<UserPlaylistItem> CollectionPlaylists { get; } = new();
    public ObservableCollection<PlaylistGroupItem> CollectionPlaylistGroups { get; } = new();
    public ObservableCollection<PlaylistGroupFilterChip> CollectionGroupFilters { get; } = new();
    public ObservableCollection<ArtistItem> CollectionArtists { get; } = new();
    public ObservableCollection<AlbumItem> CollectionAlbums { get; } = new();
    public ObservableCollection<SongItem> CollectionTracks { get; } = new();
    public ObservableCollection<PluginSummary> Plugins { get; } = new();
    public ObservableCollection<LyricLineItem> LyricLines { get; } = new();
    public ObservableCollection<CommentItem> Comments { get; } = new();
    public ObservableCollection<SongItem> PlayQueue { get; } = new();
    public ObservableCollection<ListeningRecordItem> RecentRecords { get; } = new();

    public IEnumerable<SongItem> FeaturedTracks => RecommendTracks.Take(12);

    public IEnumerable<SongItem> PickTracks => RecommendTracks.Count > 6
        ? RecommendTracks.Skip(4).Take(12)
        : RecommendTracks.Take(12);

    public IEnumerable<SongItem> RecentAlbumTracks
    {
        get
        {
            if (RecommendTracks.Count > 14) return RecommendTracks.Skip(14).Take(16);
            if (LocalTracks.Count >= 5) return LocalTracks.Take(16);
            return RecommendTracks.Concat(LocalTracks).Take(16);
        }
    }

    public Visibility HasRecommendPlaylistsVisibility =>
        RecommendPlaylists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public string RecommendPlaylistsTitle =>
        RecommendPlaylists.Any(p => p.IsPersonalized) ? "为你专属推荐歌单" : "推荐歌单";

    public string RecommendPlaylistsCountText =>
        RecommendPlaylists.Count > 0 ? RecommendPlaylists.Count.ToString() : string.Empty;

    public Visibility HasRecommendAlbumsVisibility =>
        RecommendAlbums.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public string RecommendAlbumsCountText =>
        RecommendAlbums.Count > 0 ? RecommendAlbums.Count.ToString() : string.Empty;

    public Visibility ShowFallbackRecentTracksVisibility =>
        (RecommendAlbums.Count == 0 && (RecommendTracks.Count > 0 || LocalTracks.Count > 0))
            ? Visibility.Visible
            : Visibility.Collapsed;

    public List<ListeningRecordItem> History { get; private set; } = new();

    public string ActivePage
    {
        get => _activePage;
        set
        {
            if (value != "lyrics" && _activePage != "lyrics" && !string.IsNullOrEmpty(_activePage))
            {
                _previousPage = _activePage;
            }
            else if (value == "lyrics" && _activePage != "lyrics" && !string.IsNullOrEmpty(_activePage))
            {
                _previousPage = _activePage;
            }
            if (SetField(ref _activePage, value))
            {
                OnPropertyChanged(nameof(HomeVisibility));
                OnPropertyChanged(nameof(SearchVisibility));
                OnPropertyChanged(nameof(CoverFlowVisibility));
                OnPropertyChanged(nameof(LikedVisibility));
                OnPropertyChanged(nameof(LyricsVisibility));
                OnPropertyChanged(nameof(FloatingBarVisibility));
                OnPropertyChanged(nameof(NotLyricsVisibility));
                OnPropertyChanged(nameof(ReportVisibility));
                OnPropertyChanged(nameof(PluginsVisibility));
                OnPropertyChanged(nameof(SettingsVisibility));
                OnPropertyChanged(nameof(ArtistDetailVisibility));
                OnPropertyChanged(nameof(AlbumDetailVisibility));
                OnPropertyChanged(nameof(CollectionVisibility));
            }
        }
    }

    public void CloseNowPlaying()
    {
        if (ActivePage == "lyrics")
        {
            ActivePage = string.IsNullOrEmpty(_previousPage) || _previousPage == "lyrics" ? "home" : _previousPage;
        }
    }

    public Visibility HomeVisibility => ActivePage == "home" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SearchVisibility => ActivePage == "search" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CoverFlowVisibility => ActivePage == "coverflow" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LikedVisibility => ActivePage is "liked" or "playlist" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LyricsVisibility => ActivePage == "lyrics" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility FloatingBarVisibility => ActivePage == "lyrics" ? Visibility.Collapsed : Visibility.Visible;
    public Visibility NotLyricsVisibility => ActivePage == "lyrics" ? Visibility.Collapsed : Visibility.Visible;
    public Visibility ReportVisibility => ActivePage == "report" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility PluginsVisibility => ActivePage == "plugins" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SettingsVisibility => ActivePage == "settings" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility ArtistDetailVisibility => ActivePage == "artist" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility AlbumDetailVisibility => ActivePage == "album" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionVisibility => ActivePage == "collection" ? Visibility.Visible : Visibility.Collapsed;

    public bool IsLoadingHome
    {
        get => _isLoadingHome;
        private set
        {
            if (SetField(ref _isLoadingHome, value))
            {
                OnPropertyChanged(nameof(LoadingHomeVisibility));
                OnPropertyChanged(nameof(EmptyHomeVisibility));
            }
        }
    }

    public Visibility LoadingHomeVisibility =>
        (IsLoadingHome && RecommendTracks.Count == 0 && LocalTracks.Count == 0) ? Visibility.Visible : Visibility.Collapsed;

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
        LoadPersistedSettings();
        foreach (var s in _library.LoadLikedSongs()) LikedSongs.Add(s);
        LoadLocalPlaylistsInitial();
        History = _library.LoadHistory();
        RefreshRecentRecords();
        InitializePlaybackBindings();
    }

    public async Task InitializeAsync()
    {
        IsLoadingHome = true;
        try
        {
            _bridge.BaseUrl = BridgeUrl;
            BridgeOnline = await _bridge.CheckHealthAsync();
            if (BridgeOnline)
            {
                await Task.WhenAll(
                    LoadProxyConfigAsync(),
                    RefreshPlatformAccountsAsync(),
                    RefreshPluginsAsync(),
                    RefreshRecommendAsync());
                _ = RefreshHotSearchKeywordsAsync(SearchPlatformId);
                StatusMessage = string.Empty;
            }
            else
            {
                StatusMessage = "离线本地模式 · 可拖入本地无损音乐播放";
            }
        }
        finally
        {
            IsLoadingHome = false;
            NotifyHomeContentChanged();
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
