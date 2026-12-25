// Windows Apple Music 风格搜索中心视图模型域：无限不规则矩形拼接专辑墙、全平台/资料库双域切换、最近搜索与零延迟本地检索。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private const int MaxInfiniteBrowseAlbums = 240;

    private static readonly string[] InfiniteAlbumDiscoverySeeds =
    [
        "爵士", "独立摇滚", "古典", "R&B", "灵魂乐", "民谣", "电子", "粤语", "蓝调", "原声",
        "都市流行", "后摇", "嘻哈", "氛围音乐", "英伦摇滚", "放克", "器乐", "摇滚专辑"
    ];

    private string _searchScope = "all";
    private readonly List<AlbumItem> _extraDiscoveredAlbums = new();
    private readonly HashSet<string> _browseAlbumKeys = new(StringComparer.OrdinalIgnoreCase);
    private readonly HashSet<string> _browseCoverKeys = new(StringComparer.OrdinalIgnoreCase);
    private bool _isLoadingMoreBrowseAlbums;
    private int _browseMosaicSeed;
    private int _infiniteSeedCursor;
    private DateTimeOffset _lastInfiniteFetchAt = DateTimeOffset.MinValue;

    public int BrowseMosaicSeed
    {
        get => _browseMosaicSeed;
        private set => SetField(ref _browseMosaicSeed, value);
    }

    public bool IsLoadingMoreBrowseAlbums
    {
        get => _isLoadingMoreBrowseAlbums;
        private set
        {
            if (SetField(ref _isLoadingMoreBrowseAlbums, value))
            {
                OnPropertyChanged(nameof(LoadingMoreBrowseAlbumsVisibility));
                OnPropertyChanged(nameof(LoadMoreBrowseAlbumsButtonVisibility));
                OnPropertyChanged(nameof(SearchBrowseLoadingVisibility));
                OnPropertyChanged(nameof(SearchBrowseEmptyVisibility));
            }
        }
    }

    public Visibility LoadingMoreBrowseAlbumsVisibility =>
        !IsShowingSearchResults && !IsLibrarySearchScope && _isLoadingMoreBrowseAlbums
            ? Visibility.Visible
            : Visibility.Collapsed;

    public Visibility LoadMoreBrowseAlbumsButtonVisibility =>
        !IsShowingSearchResults && !IsLibrarySearchScope && !_isLoadingMoreBrowseAlbums &&
        BridgeOnline && SearchBrowseAlbums.Count > 0 && SearchBrowseAlbums.Count < MaxInfiniteBrowseAlbums
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string SearchScope
    {
        get => _searchScope;
        private set
        {
            if (SetField(ref _searchScope, value))
            {
                RefreshSearchBrowseShelves(shuffle: true);
                NotifySearchHubChanged();
            }
        }
    }

    public bool IsLibrarySearchScope =>
        string.Equals(_searchScope, "library", StringComparison.OrdinalIgnoreCase);

    public bool IsAllSourcesSearchScope => !IsLibrarySearchScope;

    public Visibility SearchHubBrowseVisibility =>
        !IsShowingSearchResults ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubOnlineResultsVisibility =>
        IsShowingSearchResults && !IsLibrarySearchScope ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubLibraryResultsVisibility =>
        IsShowingSearchResults && IsLibrarySearchScope ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasRecentSearchVisibility =>
        !IsShowingSearchResults && RecentSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasSearchHubHotKeywordsVisibility =>
        !IsShowingSearchResults && !IsLibrarySearchScope && HotSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasSearchBrowseAlbumsVisibility =>
        !IsShowingSearchResults && SearchBrowseAlbums.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasSearchBrowsePlaylistsVisibility =>
        !IsShowingSearchResults && IsLibrarySearchScope && SearchBrowsePlaylists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchBrowseEmptyVisibility =>
        !IsShowingSearchResults && !IsLoadingHome && !IsLoadingMoreBrowseAlbums
        && SearchBrowseAlbums.Count == 0 && SearchBrowsePlaylists.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility SearchBrowseLoadingVisibility =>
        !IsShowingSearchResults && SearchBrowseAlbums.Count == 0 && SearchBrowsePlaylists.Count == 0
        && (IsLoadingHome || IsLoadingMoreBrowseAlbums)
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility SearchHubResultsLoadingVisibility =>
        IsShowingSearchResults && !IsLibrarySearchScope && _isSearching
        && SearchResults.Count == 0 && SearchArtists.Count == 0 && SearchAlbums.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string SearchBrowseAlbumsTitle => IsLibrarySearchScope ? "资料库专辑墙" : "随机专辑";

    public Visibility HasLibrarySearchTracksVisibility =>
        LibrarySearchTracks.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasLibrarySearchPlaylistsVisibility =>
        LibrarySearchPlaylists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubEmptyResultsVisibility
    {
        get
        {
            if (!IsShowingSearchResults || _isSearching) return Visibility.Collapsed;
            var hasAny = IsLibrarySearchScope
                ? (LibrarySearchTracks.Count > 0 || LibrarySearchPlaylists.Count > 0)
                : (SearchResults.Count > 0 || SearchArtists.Count > 0 || SearchAlbums.Count > 0);
            return hasAny ? Visibility.Collapsed : Visibility.Visible;
        }
    }

    public string SearchHubStatusSummary
    {
        get
        {
            if (!IsShowingSearchResults) return string.Empty;
            if (IsLibrarySearchScope)
            {
                return $"你的资料库 · {LibrarySearchTracks.Count} 首曲目 · {LibrarySearchPlaylists.Count} 个歌单";
            }
            return DiscoverPageSubtitle;
        }
    }

    private static string BuildBrowseAlbumKey(AlbumItem al) =>
        !string.IsNullOrWhiteSpace(al.Id)
            ? $"{al.SourceId}:{al.Id}"
            : $"{al.Name.Trim()}|{al.ArtistName.Trim()}";

    private void ApplyBrowseAlbumBadge(
        AlbumItem al,
        Dictionary<string, PlatformAccountItem> pfMap,
        bool showBadge)
    {
        if (string.Equals(al.SourceId, "local", StringComparison.OrdinalIgnoreCase))
        {
            al.SourceIconUrl = null;
            al.SourceShortName = "本地";
            al.SourceBrandColor = "#8E8E93";
        }
        else if (pfMap.TryGetValue(al.SourceId, out var pf))
        {
            al.SourceIconUrl = pf.IconUrl;
            al.SourceShortName = string.IsNullOrWhiteSpace(pf.ShortName) ? pf.Name : pf.ShortName;
            al.SourceBrandColor = pf.BrandColor;
        }
        else
        {
            al.SourceIconUrl = null;
            al.SourceShortName = string.IsNullOrWhiteSpace(al.SourceName) ? al.SourceId : al.SourceName;
            al.SourceBrandColor = "#8E8E93";
        }
        al.ShowSourceBadge = showBadge;
    }

    /// 构建当前域的纯净真实音乐专辑池（严格剔除个人歌单、UGC 合集、电台与重复封面）；支持无抖动追加与一键换一批。
    public void RefreshSearchBrowseShelves(bool shuffle = false)
    {
        var pfMap = PlatformAccounts
            .GroupBy(p => p.SourceId, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);
        var showBadge = !IsLibrarySearchScope &&
                        string.Equals(SelectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

        var pool = new List<AlbumItem>();
        var seenKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var seenCovers = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        void TryAddAlbum(AlbumItem al)
        {
            if (!Services.AlbumWallFilter.IsRealMusicAlbum(al)) return;
            var key = BuildBrowseAlbumKey(al);
            var coverKey = Services.AlbumWallFilter.NormalizeCoverKey(al.CoverUrl);
            if (!seenKeys.Add(key)) return;
            if (!string.IsNullOrEmpty(coverKey) && !seenCovers.Add(coverKey)) return;
            ApplyBrowseAlbumBadge(al, pfMap, showBadge);
            pool.Add(al);
        }

        void AddAlbumsFromSongs(IEnumerable<SongItem> songs)
        {
            foreach (var song in songs)
            {
                if (Services.AlbumWallFilter.TryCreateRealAlbumFromSong(song, out var extracted))
                {
                    TryAddAlbum(extracted);
                }
            }
        }

        if (IsLibrarySearchScope)
        {
            AddAlbumsFromSongs(LikedSongs.Concat(LocalTracks));
            if (shuffle || SearchBrowseAlbums.Count == 0)
            {
                ShuffleList(pool);
                if (shuffle) BrowseMosaicSeed++;
                var initial = pool.Take(48).ToList();
                ResetBrowseDedupeSets(initial);
                ReconcileRows(SearchBrowseAlbums, initial);
            }
            else
            {
                AppendUniqueBrowseAlbums(pool, maxAppend: 24);
            }
            SearchBrowsePlaylists.Clear();
            NotifySearchHubChanged();
            return;
        }

        foreach (var al in RecommendAlbums.Concat(_extraDiscoveredAlbums))
        {
            TryAddAlbum(new AlbumItem
            {
                Id = al.Id,
                SourceId = al.SourceId,
                SourceName = al.SourceName,
                Name = al.Name,
                ArtistName = al.ArtistName,
                CoverUrl = al.CoverUrl,
                PublishDate = al.PublishDate,
                TrackCount = al.TrackCount
            });
        }
        if (pool.Count < 24) AddAlbumsFromSongs(RecommendTracks);
        if (pool.Count < 16) AddAlbumsFromSongs(LikedSongs.Concat(LocalTracks));

        if (shuffle || SearchBrowseAlbums.Count == 0)
        {
            ShuffleList(pool);
            if (shuffle) BrowseMosaicSeed++;
            var initial = pool.Take(64).ToList();
            ResetBrowseDedupeSets(initial);
            ReconcileRows(SearchBrowseAlbums, initial);
        }
        else
        {
            // 仅向尾部无抖动增量追加新专辑，已有唱片墙排版纹丝不动
            AppendUniqueBrowseAlbums(pool, maxAppend: 24);
        }
        SearchBrowsePlaylists.Clear();
        NotifySearchHubChanged();
    }

    private void ResetBrowseDedupeSets(IEnumerable<AlbumItem> items)
    {
        _browseAlbumKeys.Clear();
        _browseCoverKeys.Clear();
        foreach (var al in items)
        {
            _browseAlbumKeys.Add(BuildBrowseAlbumKey(al));
            var ck = Services.AlbumWallFilter.NormalizeCoverKey(al.CoverUrl);
            if (!string.IsNullOrEmpty(ck)) _browseCoverKeys.Add(ck);
        }
    }

    private int AppendUniqueBrowseAlbums(IEnumerable<AlbumItem> candidates, int maxAppend)
    {
        var added = 0;
        foreach (var al in candidates)
        {
            if (SearchBrowseAlbums.Count >= MaxInfiniteBrowseAlbums || added >= maxAppend) break;
            if (!Services.AlbumWallFilter.IsRealMusicAlbum(al)) continue;
            var key = BuildBrowseAlbumKey(al);
            var coverKey = Services.AlbumWallFilter.NormalizeCoverKey(al.CoverUrl);
            if (!_browseAlbumKeys.Add(key)) continue;
            if (!string.IsNullOrEmpty(coverKey) && !_browseCoverKeys.Add(coverKey)) continue;
            SearchBrowseAlbums.Add(al);
            added++;
        }
        return added;
    }

    /// 滚动触底无限追加更多随机专辑（先消耗未展示池，再自动轮询热搜词与发现主题向在线插件拉取新专辑并拼接到尾部）。
    public async Task LoadMoreSearchBrowseAlbumsAsync(bool forceNetwork = false)
    {
        if (IsShowingSearchResults || IsLibrarySearchScope || !BridgeOnline) return;
        if (_isLoadingMoreBrowseAlbums || SearchBrowseAlbums.Count >= MaxInfiniteBrowseAlbums) return;
        if (!forceNetwork && (DateTimeOffset.UtcNow - _lastInfiniteFetchAt).TotalMilliseconds < 900) return;

        IsLoadingMoreBrowseAlbums = true;
        _lastInfiniteFetchAt = DateTimeOffset.UtcNow;
        try
        {
            var pfMap = PlatformAccounts
                .GroupBy(p => p.SourceId, StringComparer.OrdinalIgnoreCase)
                .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);
            var showBadge = string.Equals(SelectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

            var seedPool = HotSearchKeywords.Count > 0
                ? HotSearchKeywords.Concat(InfiniteAlbumDiscoverySeeds).Distinct(StringComparer.OrdinalIgnoreCase).ToList()
                : InfiniteAlbumDiscoverySeeds.ToList();
            var picked = seedPool[_infiniteSeedCursor++ % seedPool.Count];
            var srcFilter = string.Equals(SearchPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase)
                ? null
                : SearchPlatformId;

            var fetched = await _bridge.AggregateSearchAlbumsAsync(picked, srcFilter);
            if (IsShowingSearchResults || IsLibrarySearchScope) return;
            var clean = Services.AlbumWallFilter.FilterRealAlbums(fetched);
            ShuffleList(clean);
            foreach (var al in clean) ApplyBrowseAlbumBadge(al, pfMap, showBadge);
            _extraDiscoveredAlbums.AddRange(clean.Take(24));
            if (_extraDiscoveredAlbums.Count > 160)
            {
                _extraDiscoveredAlbums.RemoveRange(0, _extraDiscoveredAlbums.Count - 160);
            }
            AppendUniqueBrowseAlbums(clean, maxAppend: 18);
            NotifySearchHubChanged();
        }
        catch (Exception ex) when (IsRefreshFailure(ex)) { }
        finally
        {
            IsLoadingMoreBrowseAlbums = false;
        }
    }

    /// 「换一批」随机重排拼贴种子与专辑顺序，并在线补拉一批新鲜专辑。
    public async Task ShuffleSearchBrowseAlbumsAsync()
    {
        RefreshSearchBrowseShelves(shuffle: true);
        if (!IsLibrarySearchScope && BridgeOnline)
        {
            await LoadMoreSearchBrowseAlbumsAsync(forceNetwork: true);
        }
    }

    /// 点击左侧「搜索」导航项或按 Ctrl+K：切至右侧 Apple Music 风格搜索工作区并展示无限拼贴专辑墙。
    public void OpenSearchHubView()
    {
        ActivePage = "search";
        RefreshSearchBrowseShelves(shuffle: SearchBrowseAlbums.Count == 0);
        if (HotSearchKeywords.Count == 0 && BridgeOnline)
        {
            _ = RefreshHotSearchKeywordsAsync(SearchPlatformId);
        }
        if (!IsLibrarySearchScope && BridgeOnline && SearchBrowseAlbums.Count < 24)
        {
            _ = LoadMoreSearchBrowseAlbumsAsync(forceNetwork: true);
        }
        NotifySearchHubChanged();
    }

    /// 从热门词或最近搜索直接发起搜索并定位至搜索工作区。
    public async Task OpenSearchWithKeywordAsync(string keyword)
    {
        var kw = keyword?.Trim() ?? string.Empty;
        if (string.IsNullOrEmpty(kw))
        {
            OpenSearchHubView();
            return;
        }
        ActivePage = "search";
        _searchKeyword = kw;
        OnPropertyChanged(nameof(SearchKeyword));
        OnPropertyChanged(nameof(SearchClearBtnVisibility));
        await SearchAsync();
    }

    /// 清空搜索框并回到右侧无限拼贴专辑浏览态，不触发新发现页随机搜索。
    public void ClearSearchHub()
    {
        CancelActiveSearch();
        _searchKeyword = string.Empty;
        _activeSearchQuery = string.Empty;
        OnPropertyChanged(nameof(SearchKeyword));
        OnPropertyChanged(nameof(ActiveSearchQuery));
        OnPropertyChanged(nameof(SearchClearBtnVisibility));
        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();
        LibrarySearchTracks.Clear();
        LibrarySearchPlaylists.Clear();
        RefreshSearchBrowseShelves(shuffle: false);
        NotifyDiscoverHeaderChanged();
        NotifySearchResultsChanged();
        NotifySearchHubChanged();
    }

    /// 切换右上角「全部声源 / 你的资料库」搜索域，当前有检索词时即时更新结果。
    public async Task SetSearchScopeAsync(string scope)
    {
        var normalized = string.Equals(scope, "library", StringComparison.OrdinalIgnoreCase) ? "library" : "all";
        if (string.Equals(_searchScope, normalized, StringComparison.OrdinalIgnoreCase)) return;
        SearchScope = normalized;
        if (!IsShowingSearchResults) return;
        if (IsLibrarySearchScope)
        {
            ExecuteLibrarySearch(_activeSearchQuery);
        }
        else
        {
            await ExecuteSearchQueryAsync(_activeSearchQuery, includeLocalMatches: true, shuffleResults: false);
        }
        NotifySearchHubChanged();
    }

    private void RecordRecentSearch(string kw)
    {
        var trimmed = kw.Trim();
        if (string.IsNullOrEmpty(trimmed)) return;
        for (var i = RecentSearchKeywords.Count - 1; i >= 0; i--)
        {
            if (string.Equals(RecentSearchKeywords[i], trimmed, StringComparison.OrdinalIgnoreCase))
            {
                RecentSearchKeywords.RemoveAt(i);
            }
        }
        RecentSearchKeywords.Insert(0, trimmed);
        while (RecentSearchKeywords.Count > 10)
        {
            RecentSearchKeywords.RemoveAt(RecentSearchKeywords.Count - 1);
        }
        OnPropertyChanged(nameof(HasRecentSearchVisibility));
    }

    public void ClearRecentSearches()
    {
        RecentSearchKeywords.Clear();
        OnPropertyChanged(nameof(HasRecentSearchVisibility));
    }

    /// 零延迟检索本地曲库、我喜欢的音乐与个人歌单（对应 Apple Music「你的资料库」搜索域）。
    private void ExecuteLibrarySearch(string kw)
    {
        var q = kw.Trim();
        if (string.IsNullOrEmpty(q))
        {
            LibrarySearchTracks.Clear();
            LibrarySearchPlaylists.Clear();
            NotifySearchHubChanged();
            return;
        }
        var seenSongs = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        var matchedTracks = new List<SongItem>();
        foreach (var song in LikedSongs.Concat(LocalTracks))
        {
            if (!seenSongs.Add(song.SongKey)) continue;
            if (song.Title.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                song.ArtistText.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                song.AlbumName.Contains(q, StringComparison.OrdinalIgnoreCase))
            {
                matchedTracks.Add(song);
            }
        }
        SyncTrackListPlayingStates(matchedTracks);
        var matchedPlaylists = UserPlaylists
            .Where(pl => pl.Name.Contains(q, StringComparison.OrdinalIgnoreCase) ||
                         pl.SourceName.Contains(q, StringComparison.OrdinalIgnoreCase))
            .ToList();

        ReconcileRows(LibrarySearchTracks, matchedTracks);
        ReconcileRows(LibrarySearchPlaylists, matchedPlaylists);
        NotifySearchHubChanged();
    }

    private void NotifySearchHubChanged()
    {
        OnPropertyChanged(nameof(IsLibrarySearchScope));
        OnPropertyChanged(nameof(IsAllSourcesSearchScope));
        OnPropertyChanged(nameof(SearchHubBrowseVisibility));
        OnPropertyChanged(nameof(SearchHubOnlineResultsVisibility));
        OnPropertyChanged(nameof(SearchHubLibraryResultsVisibility));
        OnPropertyChanged(nameof(HasRecentSearchVisibility));
        OnPropertyChanged(nameof(HasSearchHubHotKeywordsVisibility));
        OnPropertyChanged(nameof(HasSearchBrowseAlbumsVisibility));
        OnPropertyChanged(nameof(HasSearchBrowsePlaylistsVisibility));
        OnPropertyChanged(nameof(SearchBrowseLoadingVisibility));
        OnPropertyChanged(nameof(SearchBrowseEmptyVisibility));
        OnPropertyChanged(nameof(SearchHubResultsLoadingVisibility));
        OnPropertyChanged(nameof(SearchBrowseAlbumsTitle));
        OnPropertyChanged(nameof(LoadingMoreBrowseAlbumsVisibility));
        OnPropertyChanged(nameof(LoadMoreBrowseAlbumsButtonVisibility));
        OnPropertyChanged(nameof(HasLibrarySearchTracksVisibility));
        OnPropertyChanged(nameof(HasLibrarySearchPlaylistsVisibility));
        OnPropertyChanged(nameof(SearchHubEmptyResultsVisibility));
        OnPropertyChanged(nameof(SearchHubStatusSummary));
    }
}
