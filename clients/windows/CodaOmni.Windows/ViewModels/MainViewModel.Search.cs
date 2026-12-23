// Windows 主视图模型搜索与新发现域：单源全局搜索、随机热词探索、平台筛选与 Apple Music 风格双态页头。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly Dictionary<string, (DateTimeOffset ExpiresAt, List<string> Keywords)> _hotKeywordsCache = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, (DateTimeOffset ExpiresAt, List<SongItem> Songs, List<ArtistItem> Artists, List<AlbumItem> Albums)> _searchResultCache = new(StringComparer.OrdinalIgnoreCase);
    private CancellationTokenSource? _searchCts;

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
            var scopeLabel = string.Equals(SearchPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase)
                ? "跨平台聚合"
                : (PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, SearchPlatformId, StringComparison.OrdinalIgnoreCase))?.Name ?? SearchPlatformId);
            if (_isSearching)
            {
                if (IsShowingSearchResults)
                {
                    return SearchResults.Count > 0
                        ? $"{scopeLabel} · 已加载 {SearchResults.Count} 首单曲，持续补全中…"
                        : $"正在检索「{_activeSearchQuery}」({scopeLabel})…";
                }
                return "正在拉取各平台随机热门音乐…";
            }
            if (IsShowingSearchResults)
            {
                return $"{scopeLabel} · {SearchResults.Count} 首单曲 · {SearchArtists.Count} 位歌手 · {SearchAlbums.Count} 张专辑";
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

    private static string BuildSearchCacheKey(string platformId, string kw) =>
        $"{(string.IsNullOrWhiteSpace(platformId) ? "aggregate" : platformId.Trim().ToLowerInvariant())}::{kw.Trim().ToLowerInvariant()}";

    private void CacheSearchSlice(string platformId, string kw, List<SongItem> songs, List<ArtistItem> artists, List<AlbumItem> albums)
    {
        if (songs.Count == 0 && artists.Count == 0 && albums.Count == 0) return;
        if (_searchResultCache.Count >= 64)
        {
            var now = DateTimeOffset.UtcNow;
            foreach (var expired in _searchResultCache.Where(kv => kv.Value.ExpiresAt <= now).Select(kv => kv.Key).ToList())
            {
                _searchResultCache.Remove(expired);
            }
            if (_searchResultCache.Count >= 64) _searchResultCache.Clear();
        }
        _searchResultCache[BuildSearchCacheKey(platformId, kw)] = (
            DateTimeOffset.UtcNow.AddSeconds(120),
            songs.ToList(),
            artists.ToList(),
            albums.ToList()
        );
    }

    private async Task ExecuteSearchQueryAsync(string kw, bool includeLocalMatches, bool shuffleResults)
    {
        var gen = ++_searchRequestGen;
        _searchCts?.Cancel();
        _searchCts?.Dispose();
        _searchCts = new CancellationTokenSource();
        var ct = _searchCts.Token;

        var platformKey = string.IsNullOrWhiteSpace(SearchPlatformId) ? "aggregate" : SearchPlatformId.Trim();
        var isAggregate = string.Equals(platformKey, "aggregate", StringComparison.OrdinalIgnoreCase);

        _expandAllSearchSongs = false;
        var localHits = includeLocalMatches
            ? LocalTracks.Where(s =>
                s.Title.Contains(kw, StringComparison.OrdinalIgnoreCase) ||
                s.ArtistText.Contains(kw, StringComparison.OrdinalIgnoreCase)).ToList()
            : new List<SongItem>();

        // 命中本地 120s 内存缓存（含「综合」自动回填到各单平台的切片）时 0ms 秒切，彻底消除「一直在搜索中」
        if (!shuffleResults
            && _searchResultCache.TryGetValue(BuildSearchCacheKey(platformKey, kw), out var cached)
            && cached.ExpiresAt > DateTimeOffset.UtcNow)
        {
            _isSearching = false;
            ApplySearchResultLists(localHits.Concat(cached.Songs), cached.Artists, cached.Albums);
            StatusMessage = $"搜索“{kw}”找到 {SearchResults.Count} 首单曲、{SearchArtists.Count} 位歌手、{SearchAlbums.Count} 张专辑";
            NotifyDiscoverHeaderChanged();
            return;
        }

        _isSearching = true;
        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();
        foreach (var local in localHits) SearchResults.Add(local);
        NotifySearchResultsChanged();
        NotifyDiscoverHeaderChanged();

        try
        {
            if (BridgeOnline)
            {
                var srcFilter = isAggregate ? null : platformKey;
                var allSongs = new List<SongItem>();
                var allArtists = new List<ArtistItem>();
                var allAlbums = new List<AlbumItem>();
                var seenArtists = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                var seenAlbums = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

                // 优先采用 NDJSON 流式增量并发协议：谁先回来谁立刻上屏，同时按平台 order 权重稳定交错，高权重源（如 Apple Music）实时升至前排
                var streamed = false;
                try
                {
                    var orderLookup = PlatformAccounts
                        .Select((p, idx) => (Id: p.SourceId, Rank: p.Order * 1000 + idx))
                        .GroupBy(x => x.Id, StringComparer.OrdinalIgnoreCase)
                        .ToDictionary(g => g.Key, g => g.First().Rank, StringComparer.OrdinalIgnoreCase);
                    var songBuckets = new Dictionary<string, List<SongItem>>(StringComparer.OrdinalIgnoreCase);
                    var artistBuckets = new Dictionary<string, List<ArtistItem>>(StringComparer.OrdinalIgnoreCase);
                    var albumBuckets = new Dictionary<string, List<AlbumItem>>(StringComparer.OrdinalIgnoreCase);

                    List<T> InterleaveOrdered<T>(Dictionary<string, List<T>> map)
                    {
                        var ordered = map
                            .OrderBy(kv => orderLookup.TryGetValue(kv.Key, out var r) ? r : 100_000)
                            .Select(kv => kv.Value)
                            .Where(list => list.Count > 0)
                            .ToList();
                        var maxLen = ordered.Count == 0 ? 0 : ordered.Max(l => l.Count);
                        var merged = new List<T>();
                        for (var idx = 0; idx < maxLen; idx++)
                        {
                            foreach (var bucket in ordered)
                            {
                                if (idx < bucket.Count) merged.Add(bucket[idx]);
                            }
                        }
                        return merged;
                    }

                    streamed = await _bridge.StreamAggregateSearchBundleAsync(
                        kw,
                        srcFilter,
                        (bucketSrcId, bucketSongs, bucketArtists, bucketAlbums) =>
                        {
                            if (_searchRequestGen != gen || ct.IsCancellationRequested) return;
                            CacheSearchSlice(bucketSrcId, kw, bucketSongs, bucketArtists, bucketAlbums);

                            if (shuffleResults)
                            {
                                ShuffleList(bucketSongs);
                                ShuffleList(bucketArtists);
                                ShuffleList(bucketAlbums);
                            }

                            if (bucketSongs.Count > 0) songBuckets[bucketSrcId] = bucketSongs;
                            if (bucketArtists.Count > 0) artistBuckets[bucketSrcId] = bucketArtists;
                            if (bucketAlbums.Count > 0) albumBuckets[bucketSrcId] = bucketAlbums;

                            allSongs = InterleaveOrdered(songBuckets);
                            seenArtists.Clear();
                            allArtists = InterleaveOrdered(artistBuckets)
                                .Where(a => seenArtists.Add($"{a.SourceId}:{a.Id}:{a.Name}"))
                                .Take(28)
                                .ToList();
                            seenAlbums.Clear();
                            allAlbums = InterleaveOrdered(albumBuckets)
                                .Where(al => seenAlbums.Add($"{al.SourceId}:{al.Id}"))
                                .Take(30)
                                .ToList();

                            ApplySearchResultLists(localHits.Concat(allSongs), allArtists, allAlbums);
                        },
                        ct);
                }
                catch (OperationCanceledException)
                {
                    return;
                }
                catch
                {
                    streamed = false;
                }

                if (_searchRequestGen != gen || ct.IsCancellationRequested) return;

                if (!streamed)
                {
                    var songsTask = _bridge.AggregateSearchSongsAsync(kw, srcFilter);
                    var artistsTask = _bridge.AggregateSearchArtistsAsync(kw, srcFilter);
                    var albumsTask = _bridge.AggregateSearchAlbumsAsync(kw, srcFilter);
                    await Task.WhenAll(songsTask, artistsTask, albumsTask);
                    if (_searchRequestGen != gen || ct.IsCancellationRequested) return;

                    allSongs = songsTask.Result.ToList();
                    allArtists = artistsTask.Result.Take(28).ToList();
                    allAlbums = albumsTask.Result.Take(30).ToList();
                    if (shuffleResults)
                    {
                        ShuffleList(allSongs);
                        ShuffleList(allArtists);
                        ShuffleList(allAlbums);
                    }
                    ApplySearchResultLists(localHits.Concat(allSongs), allArtists, allAlbums);
                }

                if (!shuffleResults)
                {
                    CacheSearchSlice(platformKey, kw, allSongs, allArtists, allAlbums);
                }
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

    private void ApplySearchResultLists(IEnumerable<SongItem> songs, IEnumerable<ArtistItem> artists, IEnumerable<AlbumItem> albums)
    {
        var showBadge = string.Equals(SearchPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);
        var pfMap = PlatformAccounts
            .GroupBy(p => p.SourceId, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);

        (string? Icon, string ShortName, string Brand) ResolveBadge(string sourceId, string sourceName)
        {
            if (string.Equals(sourceId, "local", StringComparison.OrdinalIgnoreCase))
            {
                return (null, "本地", "#8E8E93");
            }
            if (pfMap.TryGetValue(sourceId, out var pf))
            {
                var label = string.IsNullOrWhiteSpace(pf.ShortName) ? pf.Name : pf.ShortName;
                return (pf.IconUrl, label, pf.BrandColor);
            }
            return (null, string.IsNullOrWhiteSpace(sourceName) ? sourceId : sourceName, "#8E8E93");
        }

        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();
        foreach (var s in songs)
        {
            var b = ResolveBadge(s.SourceId, s.SourceName);
            s.SourceIconUrl = b.Icon;
            s.SourceShortName = b.ShortName;
            s.SourceBrandColor = b.Brand;
            s.ShowSourceBadge = showBadge;
            SearchResults.Add(s);
        }
        foreach (var a in artists)
        {
            var b = ResolveBadge(a.SourceId, a.SourceName);
            a.SourceIconUrl = b.Icon;
            a.SourceShortName = b.ShortName;
            a.SourceBrandColor = b.Brand;
            a.ShowSourceBadge = showBadge;
            SearchArtists.Add(a);
        }
        foreach (var al in albums)
        {
            var b = ResolveBadge(al.SourceId, al.SourceName);
            al.SourceIconUrl = b.Icon;
            al.SourceShortName = b.ShortName;
            al.SourceBrandColor = b.Brand;
            al.ShowSourceBadge = showBadge;
            SearchAlbums.Add(al);
        }
        NotifySearchResultsChanged();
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
