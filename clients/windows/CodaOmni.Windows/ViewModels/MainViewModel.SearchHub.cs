// Windows Apple Music 风格搜索中心视图模型域：精选专辑与歌单浏览墙、全平台/资料库双域切换、最近搜索与零延迟本地检索。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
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
        !IsShowingSearchResults && SearchBrowsePlaylists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    public Visibility SearchBrowseEmptyVisibility =>
        !IsShowingSearchResults && SearchBrowseAlbums.Count == 0 && SearchBrowsePlaylists.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string SearchBrowseAlbumsTitle => IsLibrarySearchScope ? "资料库专辑" : "精选专辑";
    public string SearchBrowsePlaylistsTitle => IsLibrarySearchScope ? "我的歌单" : "精选歌单";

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

    /// 汇总当前域真实专辑封面墙与歌单墙（全部声源取聚合推荐专辑+推荐单曲所属专辑与歌单；资料库取收藏/本地专辑与我的歌单）。
    public void RefreshSearchBrowseShelves()
    {
        var pfMap = PlatformAccounts
            .GroupBy(p => p.SourceId, StringComparer.OrdinalIgnoreCase)
            .ToDictionary(g => g.Key, g => g.First(), StringComparer.OrdinalIgnoreCase);
        var showBadge = !IsLibrarySearchScope &&
                        string.Equals(SelectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

        void ApplyBadge(AlbumItem al)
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

        var albums = new List<AlbumItem>();
        var seenAlbumKeys = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        void TryAddAlbum(AlbumItem al)
        {
            if (string.IsNullOrWhiteSpace(al.Name) || string.IsNullOrWhiteSpace(al.CoverUrl)) return;
            var key = !string.IsNullOrWhiteSpace(al.Id)
                ? $"{al.SourceId}:{al.Id}"
                : $"{al.Name.Trim()}|{al.ArtistName.Trim()}";
            if (!seenAlbumKeys.Add(key)) return;
            ApplyBadge(al);
            albums.Add(al);
        }

        void AddAlbumsFromSongs(IEnumerable<SongItem> songs)
        {
            foreach (var song in songs)
            {
                if (albums.Count >= 20) break;
                if (string.IsNullOrWhiteSpace(song.CoverUrl)) continue;
                var name = string.IsNullOrWhiteSpace(song.AlbumName) ? song.Title : song.AlbumName;
                TryAddAlbum(new AlbumItem
                {
                    Id = song.AlbumId ?? string.Empty,
                    SourceId = song.SourceId,
                    SourceName = song.SourceName,
                    Name = name,
                    ArtistName = song.ArtistText,
                    CoverUrl = song.CoverUrl
                });
            }
        }

        if (IsLibrarySearchScope)
        {
            AddAlbumsFromSongs(LikedSongs.Concat(LocalTracks));
            ReconcileRows(SearchBrowseAlbums, albums.Take(15).ToList());
            ReconcileRows(SearchBrowsePlaylists, UserPlaylists.Take(15).ToList());
        }
        else
        {
            foreach (var al in RecommendAlbums)
            {
                if (albums.Count >= 20) break;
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
            if (albums.Count < 15) AddAlbumsFromSongs(RecommendTracks);
            if (albums.Count < 10) AddAlbumsFromSongs(LikedSongs.Concat(LocalTracks));

            ReconcileRows(SearchBrowseAlbums, albums.Take(15).ToList());
            ReconcileRows(SearchBrowsePlaylists, RecommendPlaylists.Take(10).ToList());
        }
        NotifySearchHubChanged();
    }

    /// 点击左侧「搜索」导航项或按 Ctrl+K：切至右侧 Apple Music 风格搜索工作区并刷新真实专辑/歌单浏览墙。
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

    /// 清空搜索框并回到右侧精选专辑浏览态，不触发随机新发现网络请求。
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

    /// 切换右上角「全部声源 / 你的资料库」搜索域，当前有检索词时即时更新结果，浏览态即时切至资料库专辑与歌单。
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
        OnPropertyChanged(nameof(SearchBrowseEmptyVisibility));
        OnPropertyChanged(nameof(SearchBrowseAlbumsTitle));
        OnPropertyChanged(nameof(SearchBrowsePlaylistsTitle));
        OnPropertyChanged(nameof(HasLibrarySearchTracksVisibility));
        OnPropertyChanged(nameof(HasLibrarySearchPlaylistsVisibility));
        OnPropertyChanged(nameof(SearchHubEmptyResultsVisibility));
        OnPropertyChanged(nameof(SearchHubStatusSummary));
    }
}
