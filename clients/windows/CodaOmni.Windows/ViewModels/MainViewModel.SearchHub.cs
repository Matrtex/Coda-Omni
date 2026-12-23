// Windows Apple Music 风格搜索中心视图模型域：类别浏览、全平台/资料库双域切换、最近搜索与零延迟本地检索。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private const string WaveMotif = "M 0,18 Q 16,2 32,18 T 64,18 T 96,18";
    private const string DiscMotif = "M 40,6 A 34,34 0 1 0 40,74 A 34,34 0 1 0 40,6 M 40,28 A 12,12 0 1 1 40,52 A 12,12 0 1 1 40,28";
    private const string BarsMotif = "M 6,48 V 22 M 18,48 V 10 M 30,48 V 18 M 42,48 V 4 M 54,48 V 24";
    private const string SparkMotif = "M 32,2 L 38,24 L 60,30 L 38,36 L 32,58 L 26,36 L 4,30 L 26,24 Z";
    private const string NoteMotif = "M 22,52 A 9,7 0 1 1 22,38 A 9,7 0 1 1 22,52 M 31,45 V 12 L 56,6 V 39 A 9,7 0 1 1 47,32";

    private string _searchScope = "all";

    public string SearchScope
    {
        get => _searchScope;
        private set
        {
            if (SetField(ref _searchScope, value))
            {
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
        !IsShowingSearchResults && HotSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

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
        var items = new[]
        {
            SearchCategoryItem.Create("mandopop", "国语流行", "国语流行", "#F54372", "#C91C4B", "#FF9BB8", NoteMotif, "国语", "华语", "流行"),
            SearchCategoryItem.Create("kpop", "K-Pop", "K-Pop", "#EC407A", "#B71C5A", "#FFA6C9", SparkMotif, "K-Pop", "韩语", "韩国"),
            SearchCategoryItem.Create("global-pop", "国际流行", "欧美流行", "#F64979", "#C52052", "#FF9EC0", DiscMotif, "欧美", "国际", "Pop"),
            SearchCategoryItem.Create("cantopop", "粤语流行", "粤语经典", "#E94173", "#AD1A4D", "#FF8DB2", NoteMotif, "粤语", "港乐", "经典"),
            SearchCategoryItem.Create("hiphop", "嘻哈/说唱", "嘻哈说唱", "#5386F8", "#2B56C9", "#A8C6FF", BarsMotif, "说唱", "嘻哈", "Rap", "Hip"),
            SearchCategoryItem.Create("editorial", "华语精选", "华语热歌", "#D9385A", "#8F1836", "#FF88A3", SparkMotif, "精选", "热歌", "推荐"),
            SearchCategoryItem.Create("cpop", "C-Pop", "华语新歌", "#F04A82", "#BD215B", "#FFA4C6", WaveMotif, "新歌", "C-Pop", "华语"),
            SearchCategoryItem.Create("rnb", "R&B", "R&B 灵魂", "#8E73E8", "#573BB8", "#CDBEFF", WaveMotif, "R&B", "灵魂", "Soul", "方大同"),
            SearchCategoryItem.Create("sleep", "助眠", "深夜助眠", "#5A2468", "#2D113A", "#B374CC", WaveMotif, "助眠", "晚安", "睡眠", "深夜"),
            SearchCategoryItem.Create("rising", "瞩目之星", "新锐音乐人", "#E41D48", "#8F0C29", "#FF7A94", SparkMotif, "新锐", "宝藏", "独立"),
            SearchCategoryItem.Create("focus", "工作专注", "专注纯音乐", "#148761", "#0A523B", "#6EE7B7", BarsMotif, "专注", "学习", "纯音乐", "工作"),
            SearchCategoryItem.Create("classical", "古典音乐", "古典钢琴", "#9A5CE0", "#622DA8", "#DFC2FF", DiscMotif, "古典", "钢琴", "交响"),
            SearchCategoryItem.Create("relax", "减压", "治愈轻音乐", "#166875", "#0B3942", "#67E8F9", WaveMotif, "减压", "治愈", "轻音乐", "舒缓"),
            SearchCategoryItem.Create("hifi", "发烧无损", "Hi-Fi 试音", "#E51C3F", "#8E0D23", "#FF7B93", DiscMotif, "无损", "Hi-Fi", "空间", "发烧"),
            SearchCategoryItem.Create("charts", "热门", "热歌排行榜", "#E09F00", "#A66A00", "#FFE066", BarsMotif, "热歌", "排行", "榜单", "热门"),
            SearchCategoryItem.Create("workout", "健身", "健身燃脂", "#9BA300", "#5F6600", "#E5ED6B", BarsMotif, "健身", "跑步", "运动", "燃脂"),
            SearchCategoryItem.Create("dj", "DJ 混音精选", "DJ 电子混音", "#00B67A", "#00754E", "#6EF7C8", DiscMotif, "DJ", "电音", "混音", "Remix"),
            SearchCategoryItem.Create("folk", "民谣", "独立民谣", "#0E8E72", "#075645", "#76F0D2", NoteMotif, "民谣", "吉他", "民谣风"),
            SearchCategoryItem.Create("rock", "摇滚", "摇滚现场", "#C4AF00", "#7D6F00", "#FFF078", SparkMotif, "摇滚", "乐队", "Rock", "Live"),
            SearchCategoryItem.Create("jpop", "J-Pop", "J-Pop 动漫", "#E94480", "#A81E53", "#FF9EC4", NoteMotif, "J-Pop", "日语", "动漫", "ACG")
        };
        foreach (var item in items) SearchCategories.Add(item);
    }

    /// 用已拉取的推荐歌单、专辑与单曲封面动态滋养「类别浏览」视觉卡，保持零外部硬编码且富有音乐编辑部质感。
    public void RefreshSearchCategoryCovers()
    {
        if (SearchCategories.Count == 0) return;
        var candidates = new List<(string Text, string Url)>();
        var seenUrls = new HashSet<string>(StringComparer.Ordinal);
        void AddCandidate(string text, string? url)
        {
            if (string.IsNullOrWhiteSpace(url) || !seenUrls.Add(url.Trim())) return;
            candidates.Add((text ?? string.Empty, url.Trim()));
        }

        foreach (var pl in RecommendPlaylists) AddCandidate(pl.Name, pl.CoverUrl);
        foreach (var al in RecommendAlbums) AddCandidate($"{al.Name} {al.ArtistName}", al.CoverUrl);
        foreach (var song in RecommendTracks) AddCandidate($"{song.Title} {song.ArtistText} {song.AlbumName}", song.CoverUrl);
        if (candidates.Count == 0) return;

        var usedUrls = new HashSet<string>(StringComparer.Ordinal);
        var pending = new List<SearchCategoryItem>();
        foreach (var cat in SearchCategories)
        {
            var matched = candidates.FirstOrDefault(c =>
                !usedUrls.Contains(c.Url) &&
                cat.MatchHints.Any(h => c.Text.Contains(h, StringComparison.OrdinalIgnoreCase)));
            if (!string.IsNullOrEmpty(matched.Url))
            {
                cat.CoverUrl = matched.Url;
                usedUrls.Add(matched.Url);
            }
            else
            {
                pending.Add(cat);
            }
        }

        var fallbackIdx = 0;
        var remainingUrls = candidates.Select(c => c.Url).Where(u => !usedUrls.Contains(u)).ToList();
        if (remainingUrls.Count == 0) remainingUrls = candidates.Select(c => c.Url).ToList();
        foreach (var cat in pending)
        {
            if (remainingUrls.Count == 0) break;
            cat.CoverUrl = remainingUrls[fallbackIdx % remainingUrls.Count];
            fallbackIdx++;
        }
    }

    /// 点击左侧「搜索」导航项或按 Ctrl+K：切至右侧 Apple Music 风格搜索工作区。
    public void OpenSearchHubView()
    {
        ActivePage = "search";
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

    /// 清空搜索框并回到右侧「类别浏览」态，不触发随机新发现网络请求。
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
        OnPropertyChanged(nameof(HasLibrarySearchTracksVisibility));
        OnPropertyChanged(nameof(HasLibrarySearchPlaylistsVisibility));
        OnPropertyChanged(nameof(SearchHubEmptyResultsVisibility));
        OnPropertyChanged(nameof(SearchHubStatusSummary));
    }
}
