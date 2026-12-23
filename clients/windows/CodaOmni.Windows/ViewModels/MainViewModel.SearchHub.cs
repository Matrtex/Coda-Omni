// Windows Apple Music 风格搜索中心视图模型域：黑胶唱片封套类别浏览、资料库专辑浏览、全平台/资料库双域切换与零延迟本地检索。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private const string GlyphNote = "M 9,18 A 3,2.4 0 1 1 9,13.2 A 3,2.4 0 1 1 9,18 M 12,15.6 V 4.5 L 20,2.6 V 13.4 A 3,2.4 0 1 1 17,11";
    private const string GlyphWave = "M 2,12 Q 6,5 10,12 T 18,12 T 22,12";
    private const string GlyphBars = "M 4,19 V 11 M 9,19 V 5 M 14,19 V 9 M 19,19 V 3";
    private const string GlyphDisc = "M 12,3 A 9,9 0 1 0 12,21 A 9,9 0 1 0 12,3 M 12,9.2 A 2.8,2.8 0 1 1 12,14.8 A 2.8,2.8 0 1 1 12,9.2";
    private const string GlyphSpark = "M 12,2 L 14.3,9.7 L 22,12 L 14.3,14.3 L 12,22 L 9.7,14.3 L 2,12 L 9.7,9.7 Z";
    private const string GlyphMoon = "M 18.5,14.5 A 7.5,7.5 0 0 1 9.5,5.5 A 7.5,7.5 0 1 0 18.5,14.5 Z";
    private const string GlyphGrid = "M 4,4 H 10 V 10 H 4 Z M 14,4 H 20 V 10 H 14 Z M 4,14 H 10 V 20 H 4 Z M 14,14 H 20 V 20 H 14 Z";
    private const string GlyphBolt = "M 13.5,2 L 5,13 H 11.5 L 10.5,22 L 19,11 H 12.5 Z";

    private string _searchScope = "all";

    public string SearchScope
    {
        get => _searchScope;
        private set
        {
            if (SetField(ref _searchScope, value))
            {
                RefreshSearchBrowseShelves();
                NotifySearchHubChanged();
            }
        }
    }

    public bool IsLibrarySearchScope =>
        string.Equals(_searchScope, "library", StringComparison.OrdinalIgnoreCase);

    public bool IsAllSourcesSearchScope => !IsLibrarySearchScope;

    public Visibility SearchHubBrowseVisibility =>
        !IsShowingSearchResults ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubOnlineBrowseVisibility =>
        !IsShowingSearchResults && !IsLibrarySearchScope ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubLibraryBrowseVisibility =>
        !IsShowingSearchResults && IsLibrarySearchScope ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubOnlineResultsVisibility =>
        IsShowingSearchResults && !IsLibrarySearchScope ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchHubLibraryResultsVisibility =>
        IsShowingSearchResults && IsLibrarySearchScope ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasRecentSearchVisibility =>
        !IsShowingSearchResults && RecentSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasSearchHubHotKeywordsVisibility =>
        !IsShowingSearchResults && !IsLibrarySearchScope && HotSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasSearchBrowseAlbumsVisibility =>
        !IsShowingSearchResults && IsLibrarySearchScope && SearchBrowseAlbums.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility HasSearchBrowsePlaylistsVisibility =>
        !IsShowingSearchResults && IsLibrarySearchScope && SearchBrowsePlaylists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchBrowseEmptyVisibility =>
        !IsShowingSearchResults && IsLibrarySearchScope && SearchBrowseAlbums.Count == 0 && SearchBrowsePlaylists.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;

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

    private void InitializeSearchCategories()
    {
        if (SearchCategories.Count > 0) return;
        // 16 组低饱和克制唱片封套配色（4×4 优雅呼吸布局，杜绝廉价高饱和彩虹色块与错配贴纸）
        var items = new[]
        {
            SearchCategoryItem.Create("mandopop", "国语流行", "MANDOPOP", "国语流行", "POP", "#4A2230", "#22121A", "#E85D7A", GlyphNote),
            SearchCategoryItem.Create("cantopop", "粤语流行", "CANTOPOP", "粤语经典", "HK", "#462038", "#20111C", "#D96698", GlyphDisc),
            SearchCategoryItem.Create("global-pop", "国际流行", "GLOBAL POP", "欧美流行", "INTL", "#4B2628", "#231316", "#EB7A67", GlyphSpark),
            SearchCategoryItem.Create("kpop", "K-Pop", "KOREAN POP", "K-Pop", "KPOP", "#3C2146", "#1C1224", "#C875E8", GlyphSpark),
            SearchCategoryItem.Create("hiphop", "嘻哈 / 说唱", "HIP-HOP", "嘻哈说唱", "RAP", "#1E2E4D", "#111829", "#5E96F5", GlyphBars),
            SearchCategoryItem.Create("rnb", "R&B 灵魂", "R&B · SOUL", "R&B 灵魂", "R&B", "#2D254C", "#161326", "#9A84F2", GlyphWave),
            SearchCategoryItem.Create("charts", "热门排行", "TOP CHARTS", "热歌排行榜", "TOP", "#47341B", "#21180E", "#E6B04C", GlyphBars),
            SearchCategoryItem.Create("hifi", "发烧无损", "HI-FI LOSSLESS", "Hi-Fi 试音", "HI-FI", "#4A1E26", "#220F14", "#E65268", GlyphDisc),
            SearchCategoryItem.Create("focus", "工作专注", "DEEP FOCUS", "专注纯音乐", "WORK", "#1A3B32", "#0E1D19", "#4CC49D", GlyphGrid),
            SearchCategoryItem.Create("relax", "减压治愈", "CHILL & CALM", "治愈轻音乐", "CALM", "#18373F", "#0D1B20", "#54C4D6", GlyphWave),
            SearchCategoryItem.Create("sleep", "深夜助眠", "NIGHT SLEEP", "深夜助眠", "REST", "#2C1E40", "#151020", "#A67EE0", GlyphMoon),
            SearchCategoryItem.Create("classical", "古典音乐", "CLASSICAL", "古典钢琴", "OPUS", "#39264A", "#1B1324", "#BE8EE8", GlyphNote),
            SearchCategoryItem.Create("workout", "健身燃脂", "WORKOUT", "健身燃脂", "RUN", "#3B3D1A", "#1C1D0D", "#C8CF55", GlyphBolt),
            SearchCategoryItem.Create("dj", "电子 / DJ", "ELECTRONIC", "DJ 电子混音", "CLUB", "#153E36", "#0B1E1B", "#3CD4A6", GlyphDisc),
            SearchCategoryItem.Create("folk", "独立民谣", "ACOUSTIC FOLK", "独立民谣", "FOLK", "#243A32", "#121D19", "#69C4A3", GlyphNote),
            SearchCategoryItem.Create("rock", "摇滚现场", "LIVE ROCK", "摇滚现场", "ROCK", "#472C1E", "#21150F", "#E68655", GlyphBolt)
        };
        foreach (var item in items) SearchCategories.Add(item);
    }

    /// 刷新「你的资料库」域的真实 1:1 专辑封面墙与个人歌单墙。
    public void RefreshSearchBrowseShelves()
    {
        var albums = new List<AlbumItem>();
        var seenAlbumKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        foreach (var song in LikedSongs.Concat(LocalTracks))
        {
            if (albums.Count >= 16) break;
            if (string.IsNullOrWhiteSpace(song.CoverUrl)) continue;
            var name = string.IsNullOrWhiteSpace(song.AlbumName) ? song.Title : song.AlbumName;
            var key = !string.IsNullOrWhiteSpace(song.AlbumId)
                ? $"{song.SourceId}:{song.AlbumId}"
                : $"{name.Trim()}|{song.ArtistText.Trim()}";
            if (!seenAlbumKeys.Add(key)) continue;
            albums.Add(new AlbumItem
            {
                Id = song.AlbumId ?? string.Empty,
                SourceId = song.SourceId,
                SourceName = song.SourceName,
                Name = name,
                ArtistName = song.ArtistText,
                CoverUrl = song.CoverUrl
            });
        }

        ReconcileRows(SearchBrowseAlbums, albums);
        ReconcileRows(SearchBrowsePlaylists, UserPlaylists.Take(16).ToList());
        NotifySearchHubChanged();
    }

    /// 点击左侧「搜索」导航项或按 Ctrl+K：切至右侧 Apple Music 风格搜索工作区。
    public void OpenSearchHubView()
    {
        ActivePage = "search";
        RefreshSearchBrowseShelves();
        if (HotSearchKeywords.Count == 0 && BridgeOnline)
        {
            _ = RefreshHotSearchKeywordsAsync(SearchPlatformId);
        }
        NotifySearchHubChanged();
    }

    /// 从类别卡、热门词或最近搜索直接发起搜索并定位至搜索工作区。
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

    /// 清空搜索框并回到右侧类别浏览态，不触发随机新发现网络请求。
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
        RefreshSearchBrowseShelves();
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
        OnPropertyChanged(nameof(SearchHubOnlineBrowseVisibility));
        OnPropertyChanged(nameof(SearchHubLibraryBrowseVisibility));
        OnPropertyChanged(nameof(SearchHubOnlineResultsVisibility));
        OnPropertyChanged(nameof(SearchHubLibraryResultsVisibility));
        OnPropertyChanged(nameof(HasRecentSearchVisibility));
        OnPropertyChanged(nameof(HasSearchHubHotKeywordsVisibility));
        OnPropertyChanged(nameof(HasSearchBrowseAlbumsVisibility));
        OnPropertyChanged(nameof(HasSearchBrowsePlaylistsVisibility));
        OnPropertyChanged(nameof(SearchBrowseEmptyVisibility));
        OnPropertyChanged(nameof(HasLibrarySearchTracksVisibility));
        OnPropertyChanged(nameof(HasLibrarySearchPlaylistsVisibility));
        OnPropertyChanged(nameof(SearchHubEmptyResultsVisibility));
        OnPropertyChanged(nameof(SearchHubStatusSummary));
    }
}
