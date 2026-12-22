// Windows 主视图模型搜索与新发现域：单源全局搜索、随机热词探索、平台筛选与 Apple Music 风格双态页头。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly Dictionary<string, (DateTimeOffset ExpiresAt, List<string> Keywords)> _hotKeywordsCache = new(StringComparer.OrdinalIgnoreCase);

    private bool _expandAllSearchSongs;
    private string _searchKeyword = string.Empty;
    private string _activeSearchQuery = string.Empty;
    private string _searchPlatformId = "aggregate";
    private string _searchDiscoveryTopic = string.Empty;
    private bool _isLoadingSearchDiscovery;
    private bool _isSearching;
    private int _searchRequestGen;
    private int _searchSongCols = 3;
    private int _searchArtistCols = 7;
    private int _searchAlbumCols = 5;

    public IEnumerable<SongItem> SearchDisplayedSongs =>
        _expandAllSearchSongs ? SearchResults : SearchResults.Take(Math.Clamp(_searchSongCols, 2, 4) * 4);

    public IEnumerable<ArtistItem> SearchDisplayedArtists => SearchArtists.Take(Math.Clamp(_searchArtistCols, 5, 10));

    public IEnumerable<AlbumItem> SearchDisplayedAlbums => SearchAlbums.Take(Math.Clamp(_searchAlbumCols, 4, 8) * 2);

    public void UpdateSearchResponsiveColumns(int songCols, int artistCols, int albumCols)
    {
        var sc = Math.Clamp(songCols, 2, 4);
        var arc = Math.Clamp(artistCols, 5, 10);
        var alc = Math.Clamp(albumCols, 4, 8);
        var changed = false;
        if (_searchSongCols != sc) { _searchSongCols = sc; changed = true; }
        if (_searchArtistCols != arc) { _searchArtistCols = arc; changed = true; }
        if (_searchAlbumCols != alc) { _searchAlbumCols = alc; changed = true; }
        if (changed)
        {
            OnPropertyChanged(nameof(SearchDisplayedSongs));
            OnPropertyChanged(nameof(SearchDisplayedArtists));
            OnPropertyChanged(nameof(SearchDisplayedAlbums));
            OnPropertyChanged(nameof(SearchSongsToggleLabel));
        }
    }

    public string ActiveSearchQuery
    {
        get => _activeSearchQuery;
        private set
        {
            if (SetField(ref _activeSearchQuery, value))
            {
                NotifyDiscoverHeaderChanged();
            }
        }
    }

    public bool IsShowingSearchResults => !string.IsNullOrWhiteSpace(_activeSearchQuery);

    public string DiscoverPageTitle => IsShowingSearchResults
        ? $"搜索「{_activeSearchQuery}」"
        : "新发现";

    public string DiscoverPageSubtitle
    {
        get
        {
            if (_isSearching)
            {
                return IsShowingSearchResults
                    ? $"正在跨全平台检索「{_activeSearchQuery}」…"
                    : "正在拉取各平台随机热门音乐…";
            }
            if (IsShowingSearchResults)
            {
                return $"跨平台聚合 · {SearchResults.Count} 首单曲 · {SearchArtists.Count} 位歌手 · {SearchAlbums.Count} 张专辑";
            }
            return string.IsNullOrWhiteSpace(_searchDiscoveryTopic)
                ? "跨全平台随机探索单曲、歌手与专辑"
                : $"随机探索 · 热门主题「{_searchDiscoveryTopic}」";
        }
    }

    public Visibility SearchResultHeaderActionVisibility =>
        IsShowingSearchResults ? Visibility.Visible : Visibility.Collapsed;

    public Visibility DiscoverRefreshActionVisibility =>
        !IsShowingSearchResults && !string.IsNullOrWhiteSpace(_searchDiscoveryTopic)
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string SearchDiscoveryTopic
    {
        get => _searchDiscoveryTopic;
        private set
        {
            if (SetField(ref _searchDiscoveryTopic, value))
            {
                OnPropertyChanged(nameof(SearchDiscoveryLabel));
                OnPropertyChanged(nameof(HasSearchDiscoveryBannerVisibility));
                NotifyDiscoverHeaderChanged();
            }
        }
    }

    public string SearchDiscoveryLabel => string.IsNullOrWhiteSpace(_searchDiscoveryTopic)
        ? "随机探索热门音乐"
        : $"随机探索 · 热门主题「{_searchDiscoveryTopic}」";

    public Visibility HasSearchDiscoveryBannerVisibility =>
        !IsShowingSearchResults && !string.IsNullOrWhiteSpace(_searchDiscoveryTopic)
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string SearchSongsToggleLabel =>
        SearchResults.Count <= Math.Clamp(_searchSongCols, 2, 4) * 4
            ? string.Empty
            : (_expandAllSearchSongs ? "收起" : $"全部 {SearchResults.Count} 首");

    public void ToggleExpandSearchSongs()
    {
        _expandAllSearchSongs = !_expandAllSearchSongs;
        OnPropertyChanged(nameof(SearchDisplayedSongs));
        OnPropertyChanged(nameof(SearchSongsToggleLabel));
    }

    public Visibility HasHotSearchKeywordsVisibility =>
        !IsShowingSearchResults && HotSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public string SearchKeyword
    {
        get => _searchKeyword;
        set
        {
            if (SetField(ref _searchKeyword, value))
            {
                OnPropertyChanged(nameof(SearchClearBtnVisibility));
                if (string.IsNullOrWhiteSpace(value) && IsShowingSearchResults)
                {
                    ActiveSearchQuery = string.Empty;
                    _ = LoadRandomSearchDiscoveryAsync(forceRefresh: true);
                }
            }
        }
    }

    public string SearchPlatformId
    {
        get => _searchPlatformId;
        set => SetField(ref _searchPlatformId, value);
    }

    public Visibility HasSearchSongsVisibility => SearchResults.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasSearchArtistsVisibility => SearchArtists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasSearchAlbumsVisibility => SearchAlbums.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SearchClearBtnVisibility =>
        string.IsNullOrEmpty(SearchKeyword) ? Visibility.Collapsed : Visibility.Visible;

    /// 拉取指定平台实时热搜词（带 3 分钟内存缓存避免页面切换/换一批反复等待）；离线时退回本地/推荐曲目提取的随机候选词。
    public async Task RefreshHotSearchKeywordsAsync(string? sourceId = null, bool forceNetwork = false)
    {
        var sid = string.IsNullOrWhiteSpace(sourceId) ? SearchPlatformId : sourceId;
        var cacheKey = string.IsNullOrWhiteSpace(sid) ? "aggregate" : sid.Trim();
        List<string> fetched;
        if (!forceNetwork &&
            _hotKeywordsCache.TryGetValue(cacheKey, out var cached) &&
            cached.ExpiresAt > DateTimeOffset.UtcNow &&
            cached.Keywords.Count > 0)
        {
            fetched = cached.Keywords.ToList();
            ShuffleList(fetched);
        }
        else
        {
            fetched = BridgeOnline
                ? await _bridge.FetchHotSearchKeywordsAsync(cacheKey)
                : new List<string>();
            if (fetched.Count > 0)
            {
                _hotKeywordsCache[cacheKey] = (DateTimeOffset.UtcNow.AddMinutes(3), fetched.ToList());
            }
        }
        if (fetched.Count == 0)
        {
            var pool = RecommendTracks.Concat(LocalTracks)
                .SelectMany(s => new[] { s.PrimaryArtistName, s.Title })
                .Select(s => s?.Trim() ?? string.Empty)
                .Where(s => !string.IsNullOrEmpty(s) && s != "未知歌手" && s.Length <= 14)
                .Distinct(StringComparer.OrdinalIgnoreCase)
                .ToList();
            ShuffleList(pool);
            fetched = pool.Take(16).ToList();
        }
        if (fetched.Count > 0)
        {
            HotSearchKeywords.Clear();
            foreach (var kw in fetched) HotSearchKeywords.Add(kw);
        }
        OnPropertyChanged(nameof(HasHotSearchKeywordsVisibility));
    }

    /// 侧栏点击「新发现」导航：若当前处于搜索结果态则退出搜索回归随机探索，确保「新发现」与「搜索框」职责独立。
    public void OpenDiscoverView()
    {
        var wasSearching = IsShowingSearchResults || !string.IsNullOrWhiteSpace(SearchKeyword);
        ActivePage = "search";
        if (wasSearching)
        {
            ClearSearch();
        }
        else if (SearchResults.Count == 0)
        {
            _ = LoadRandomSearchDiscoveryAsync(forceRefresh: false);
        }
    }

    public void ClearSearch()
    {
        _searchKeyword = string.Empty;
        _activeSearchQuery = string.Empty;
        OnPropertyChanged(nameof(SearchKeyword));
        OnPropertyChanged(nameof(ActiveSearchQuery));
        OnPropertyChanged(nameof(SearchClearBtnVisibility));
        NotifyDiscoverHeaderChanged();
        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();
        NotifySearchResultsChanged();
        _ = LoadRandomSearchDiscoveryAsync(forceRefresh: true);
    }

    /// 新发现页未输入关键词时，从平台实时热搜随机抽取主题拉取单曲/歌手/专辑，杜绝固定死数据或空屏。
    public async Task LoadRandomSearchDiscoveryAsync(bool forceRefresh = false)
    {
        if (IsShowingSearchResults || !string.IsNullOrWhiteSpace(SearchKeyword)) return;
        if (!forceRefresh && SearchResults.Count > 0 && !string.IsNullOrWhiteSpace(SearchDiscoveryTopic)) return;
        if (_isLoadingSearchDiscovery) return;
        _isLoadingSearchDiscovery = true;
        try
        {
            if (HotSearchKeywords.Count == 0)
            {
                await RefreshHotSearchKeywordsAsync(SearchPlatformId);
            }
            var candidates = HotSearchKeywords
                .Where(k => !string.IsNullOrWhiteSpace(k) && !string.Equals(k, _searchDiscoveryTopic, StringComparison.OrdinalIgnoreCase))
                .ToList();
            if (candidates.Count == 0) candidates = HotSearchKeywords.ToList();
            if (candidates.Count == 0) return;

            var picked = candidates[Random.Shared.Next(candidates.Count)];
            SearchDiscoveryTopic = picked;
            await ExecuteSearchQueryAsync(picked, includeLocalMatches: false, shuffleResults: true);
        }
        finally
        {
            _isLoadingSearchDiscovery = false;
        }
    }

    public async Task SearchAsync()
    {
        var kw = SearchKeyword.Trim();
        if (string.IsNullOrEmpty(kw))
        {
            ActiveSearchQuery = string.Empty;
            await LoadRandomSearchDiscoveryAsync(forceRefresh: true);
            return;
        }
        SearchDiscoveryTopic = string.Empty;
        ActiveSearchQuery = kw;
        await ExecuteSearchQueryAsync(kw, includeLocalMatches: true, shuffleResults: false);
    }

    private async Task ExecuteSearchQueryAsync(string kw, bool includeLocalMatches, bool shuffleResults)
    {
        var gen = ++_searchRequestGen;
        _isSearching = true;
        NotifyDiscoverHeaderChanged();
        _expandAllSearchSongs = false;
        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();

        try
        {
            if (includeLocalMatches)
            {
                foreach (var local in LocalTracks.Where(s =>
                             s.Title.Contains(kw, StringComparison.OrdinalIgnoreCase) ||
                             s.ArtistText.Contains(kw, StringComparison.OrdinalIgnoreCase)))
                {
                    SearchResults.Add(local);
                }
            }

            if (BridgeOnline)
            {
                var srcFilter = SearchPlatformId == "aggregate" ? null : SearchPlatformId;
                var songsTask = _bridge.AggregateSearchSongsAsync(kw, srcFilter);
                var artistsTask = _bridge.AggregateSearchArtistsAsync(kw, srcFilter);
                var albumsTask = _bridge.AggregateSearchAlbumsAsync(kw, srcFilter);
                await Task.WhenAll(songsTask, artistsTask, albumsTask);
                if (_searchRequestGen != gen) return;

                var songs = songsTask.Result.ToList();
                var artists = artistsTask.Result.Take(28).ToList();
                var albums = albumsTask.Result.Take(30).ToList();
                if (shuffleResults)
                {
                    ShuffleList(songs);
                    ShuffleList(artists);
                    ShuffleList(albums);
                }
                foreach (var r in songs) SearchResults.Add(r);
                foreach (var a in artists) SearchArtists.Add(a);
                foreach (var al in albums) SearchAlbums.Add(al);
            }
            if (_searchRequestGen == gen)
            {
                StatusMessage = $"搜索“{kw}”找到 {SearchResults.Count} 首单曲、{SearchArtists.Count} 位歌手、{SearchAlbums.Count} 张专辑";
            }
        }
        finally
        {
            if (_searchRequestGen == gen)
            {
                _isSearching = false;
                NotifySearchResultsChanged();
                NotifyDiscoverHeaderChanged();
            }
        }
    }

    private static void ShuffleList<T>(IList<T> list)
    {
        for (var i = list.Count - 1; i > 0; i--)
        {
            var j = Random.Shared.Next(i + 1);
            (list[i], list[j]) = (list[j], list[i]);
        }
    }

    private void NotifyDiscoverHeaderChanged()
    {
        OnPropertyChanged(nameof(IsShowingSearchResults));
        OnPropertyChanged(nameof(DiscoverPageTitle));
        OnPropertyChanged(nameof(DiscoverPageSubtitle));
        OnPropertyChanged(nameof(SearchResultHeaderActionVisibility));
        OnPropertyChanged(nameof(DiscoverRefreshActionVisibility));
        OnPropertyChanged(nameof(HasSearchDiscoveryBannerVisibility));
        OnPropertyChanged(nameof(HasHotSearchKeywordsVisibility));
    }

    private void NotifySearchResultsChanged()
    {
        OnPropertyChanged(nameof(SearchDisplayedSongs));
        OnPropertyChanged(nameof(SearchDisplayedArtists));
        OnPropertyChanged(nameof(SearchDisplayedAlbums));
        OnPropertyChanged(nameof(SearchSongsToggleLabel));
        OnPropertyChanged(nameof(HasSearchSongsVisibility));
        OnPropertyChanged(nameof(HasSearchArtistsVisibility));
        OnPropertyChanged(nameof(HasSearchAlbumsVisibility));
        OnPropertyChanged(nameof(SearchClearBtnVisibility));
        OnPropertyChanged(nameof(HasSearchDiscoveryBannerVisibility));
    }
}
