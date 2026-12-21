// Windows 主视图模型资料库域：本地音频导入、聚合搜索、红心收藏、云端与本地歌单、听歌报告与跨端快照。

using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly List<UserPlaylistItem> _cloudPlaylists = new();
    private readonly List<UserPlaylistItem> _localPlaylists = new();
    private UserPlaylistItem? _activePlaylist;
    private bool _isLoadingPlaylist;
    private bool _expandAllSearchSongs;
    private string _searchKeyword = string.Empty;
    private string _searchPlatformId = "aggregate";
    private string _searchDiscoveryTopic = string.Empty;
    private bool _isLoadingSearchDiscovery;

    public IEnumerable<SongItem> SearchDisplayedSongs =>
        _expandAllSearchSongs ? SearchResults : SearchResults.Take(12);

    public IEnumerable<ArtistItem> SearchDisplayedArtists => SearchArtists.Take(7);

    public IEnumerable<AlbumItem> SearchDisplayedAlbums => SearchAlbums.Take(10);

    public string SearchDiscoveryTopic
    {
        get => _searchDiscoveryTopic;
        private set
        {
            if (SetField(ref _searchDiscoveryTopic, value))
            {
                OnPropertyChanged(nameof(SearchDiscoveryLabel));
                OnPropertyChanged(nameof(HasSearchDiscoveryBannerVisibility));
            }
        }
    }

    public string SearchDiscoveryLabel => string.IsNullOrWhiteSpace(_searchDiscoveryTopic)
        ? "随机探索热门音乐"
        : $"随机探索 · 热门主题「{_searchDiscoveryTopic}」";

    public Visibility HasSearchDiscoveryBannerVisibility =>
        string.IsNullOrWhiteSpace(SearchKeyword) && !string.IsNullOrWhiteSpace(_searchDiscoveryTopic)
            ? Visibility.Visible
            : Visibility.Collapsed;

    public string SearchSongsToggleLabel =>
        SearchResults.Count <= 12
            ? string.Empty
            : (_expandAllSearchSongs ? "收起" : $"全部 {SearchResults.Count} 首");

    public void ToggleExpandSearchSongs()
    {
        _expandAllSearchSongs = !_expandAllSearchSongs;
        OnPropertyChanged(nameof(SearchDisplayedSongs));
        OnPropertyChanged(nameof(SearchSongsToggleLabel));
    }

    public Visibility HasHotSearchKeywordsVisibility =>
        HotSearchKeywords.Count > 0 ? Visibility.Visible : Visibility.Collapsed;

    /// 拉取指定平台实时热搜词（服务端随机打乱）；离线时退回本地/推荐曲目提取的随机候选词，绝不写死固定艺人名单。
    public async Task RefreshHotSearchKeywordsAsync(string? sourceId = null)
    {
        var sid = string.IsNullOrWhiteSpace(sourceId) ? SearchPlatformId : sourceId;
        var fetched = BridgeOnline
            ? await _bridge.FetchHotSearchKeywordsAsync(sid)
            : new List<string>();
        if (fetched.Count == 0)
        {
            var pool = RecommendTracks.Concat(LocalTracks)
                .SelectMany(s => new[] { s.PrimaryArtistName, s.Title })
                .Select(s => s?.Trim() ?? string.Empty)
                .Where(s => !string.IsNullOrEmpty(s) && s != "未知歌手" && s.Length <= 14)
                .Distinct(StringComparer.OrdinalIgnoreCase)
                .ToList();
            for (var i = pool.Count - 1; i > 0; i--)
            {
                var j = Random.Shared.Next(i + 1);
                (pool[i], pool[j]) = (pool[j], pool[i]);
            }
            fetched = pool.Take(16).ToList();
        }
        HotSearchKeywords.Clear();
        foreach (var kw in fetched) HotSearchKeywords.Add(kw);
        OnPropertyChanged(nameof(HasHotSearchKeywordsVisibility));
    }

    public string SearchKeyword
    {
        get => _searchKeyword;
        set
        {
            if (SetField(ref _searchKeyword, value))
            {
                OnPropertyChanged(nameof(SearchClearBtnVisibility));
                OnPropertyChanged(nameof(HasSearchDiscoveryBannerVisibility));
            }
        }
    }

    public string SearchPlatformId
    {
        get => _searchPlatformId;
        set => SetField(ref _searchPlatformId, value);
    }

    public UserPlaylistItem? ActivePlaylist
    {
        get => _activePlaylist;
        set
        {
            if (SetField(ref _activePlaylist, value))
            {
                NotifyLibraryViewChanged();
            }
        }
    }

    public bool IsLoadingPlaylist
    {
        get => _isLoadingPlaylist;
        private set
        {
            if (SetField(ref _isLoadingPlaylist, value))
            {
                OnPropertyChanged(nameof(PlaylistLoadingVisibility));
                OnPropertyChanged(nameof(PlaylistEmptyVisibility));
            }
        }
    }

    public ReportSummary Report => LocalLibraryService.BuildReport(History, 30);

    public bool IsCurrentSongLiked =>
        CurrentSong is not null && LikedSongs.Any(s => s.SongKey == CurrentSong.SongKey);

    public string LikedCountLabel => $"{LikedSongs.Count} 首喜欢的曲目";
    public string LikedCountBadgeText => LikedSongs.Count > 0 ? LikedSongs.Count.ToString() : string.Empty;

    public IEnumerable<UserPlaylistItem> HomeQuickPlaylists => UserPlaylists.Take(16);
    public string UserPlaylistsCountText => UserPlaylists.Count > 0 ? UserPlaylists.Count.ToString() : string.Empty;
    public Visibility HasUserPlaylistsVisibility => UserPlaylists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasCloudLibraryLoginVisibility =>
        (SelectedPlatformId == "aggregate"
            ? PlatformAccounts.Any(p => p.LoggedIn && p.HasLibrary)
            : PlatformAccounts.Any(p => p.SourceId == SelectedPlatformId && p.LoggedIn && p.HasLibrary))
            ? Visibility.Visible
            : Visibility.Collapsed;

    public PlatformAccountItem? SelectedPlatformAccount =>
        SelectedPlatformId == "aggregate"
            ? null
            : PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, SelectedPlatformId, StringComparison.OrdinalIgnoreCase));

    public Visibility ShowPlaylistSyncHintVisibility
    {
        get
        {
            if (SelectedPlatformId == "aggregate")
            {
                return !PlatformAccounts.Any(p => p.LoggedIn && p.HasLibrary) ? Visibility.Visible : Visibility.Collapsed;
            }
            var acc = SelectedPlatformAccount;
            if (acc is not null && !acc.LoggedIn && acc.Supported)
            {
                return Visibility.Visible;
            }
            return UserPlaylists.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    public string PlaylistSyncHintTitle => SelectedPlatformAccount is { } acc
        ? $"同步 {acc.Name} 歌单"
        : "同步你的云端歌单";

    public string PlaylistSyncHintDesc => SelectedPlatformAccount is { } acc
        ? (acc.Supported
            ? $"登录 {acc.Name} 账号，你的个人歌单与收藏将自动同步并呈现在这里"
            : $"{acc.Name} 暂不支持云端歌单同步，你仍可随时新建本地歌单或切回「全部」查看已同步歌单")
        : "登录网易云、QQ 音乐等平台账号，个人歌单与收藏将自动呈现在这里";

    public string PlaylistSyncHintButtonLabel => SelectedPlatformAccount is { Supported: true } acc
        ? $"连接 {acc.ShortName}"
        : "管理账号";

    public string LibraryHeaderTitle => ActivePlaylist is null ? "我喜欢的音乐" : ActivePlaylist.Name;
    public string LibraryHeaderSubtitle => ActivePlaylist is null ? LikedCountLabel : ActivePlaylist.SubtitleLine;
    public string? LibraryCoverUrl => ActivePlaylist?.CoverUrl;
    public IEnumerable<SongItem> CurrentLibraryTracks => ActivePlaylist is null ? LikedSongs : ActivePlaylistTracks;
    public Visibility IsLikedHeaderVisibility => ActivePlaylist is null ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasPlaylistBackVisibility => ActivePlaylist is not null ? Visibility.Visible : Visibility.Collapsed;
    public Visibility IsPlaylistCoverVisibility =>
        ActivePlaylist is not null && !string.IsNullOrWhiteSpace(ActivePlaylist.CoverUrl)
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility IsPlaylistFallbackVisibility =>
        ActivePlaylist is not null && string.IsNullOrWhiteSpace(ActivePlaylist.CoverUrl)
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility PlaylistLoadingVisibility => IsLoadingPlaylist ? Visibility.Visible : Visibility.Collapsed;
    public Visibility PlaylistEmptyVisibility =>
        !IsLoadingPlaylist && (ActivePlaylist is null ? LikedSongs.Count == 0 : ActivePlaylistTracks.Count == 0)
            ? Visibility.Visible
            : Visibility.Collapsed;

    private void LoadLocalPlaylistsInitial()
    {
        _localPlaylists.Clear();
        _localPlaylists.AddRange(_library.LoadLocalPlaylists());
        RebuildUserPlaylists();
    }

    private void RebuildUserPlaylists()
    {
        UserPlaylists.Clear();
        var isAggregate = string.IsNullOrEmpty(SelectedPlatformId)
            || string.Equals(SelectedPlatformId, "aggregate", StringComparison.OrdinalIgnoreCase);

        foreach (var pl in _cloudPlaylists)
        {
            if (isAggregate || string.Equals(pl.SourceId, SelectedPlatformId, StringComparison.OrdinalIgnoreCase))
            {
                UserPlaylists.Add(pl);
            }
        }
        if (isAggregate)
        {
            foreach (var pl in _localPlaylists) UserPlaylists.Add(pl);
        }

        OnPropertyChanged(nameof(HomeQuickPlaylists));
        OnPropertyChanged(nameof(UserPlaylistsCountText));
        OnPropertyChanged(nameof(HasUserPlaylistsVisibility));
        OnPropertyChanged(nameof(ShowPlaylistSyncHintVisibility));
        OnPropertyChanged(nameof(HasCloudLibraryLoginVisibility));
        OnPropertyChanged(nameof(PlaylistSyncHintTitle));
        OnPropertyChanged(nameof(PlaylistSyncHintDesc));
        OnPropertyChanged(nameof(PlaylistSyncHintButtonLabel));
    }

    private void MergeCloudPlaylists(string sourceId, IEnumerable<UserPlaylistItem> items)
    {
        _cloudPlaylists.RemoveAll(p => string.Equals(p.SourceId, sourceId, StringComparison.OrdinalIgnoreCase));
        _cloudPlaylists.AddRange(items);
        RebuildUserPlaylists();
    }

    public async Task RefreshCloudPlaylistsAsync()
    {
        var loggedLibrarySources = PlatformAccounts
            .Where(p => p.Enabled && p.LoggedIn && p.HasLibrary)
            .Select(p => p.SourceId)
            .ToList();
        _cloudPlaylists.RemoveAll(p => !loggedLibrarySources.Contains(p.SourceId, StringComparer.OrdinalIgnoreCase));
        foreach (var srcId in loggedLibrarySources)
        {
            try
            {
                var (playlists, _) = await _bridge.Auth.FetchLibraryAsync(srcId);
                _cloudPlaylists.RemoveAll(p => string.Equals(p.SourceId, srcId, StringComparison.OrdinalIgnoreCase));
                _cloudPlaylists.AddRange(playlists);
            }
            catch
            {
                // 忽略单平台云端歌单刷新超时，保留本地体验
            }
        }
        RebuildUserPlaylists();
    }

    public void OpenLikedView()
    {
        ActivePlaylist = null;
        ActivePage = "liked";
        NotifyLibraryViewChanged();
    }

    public async Task OpenPlaylistAsync(UserPlaylistItem playlist)
    {
        ActivePlaylist = playlist;
        ActivePage = "playlist";
        ActivePlaylistTracks.Clear();
        NotifyLibraryViewChanged();

        if (!playlist.IsCloud)
        {
            foreach (var s in playlist.Songs) ActivePlaylistTracks.Add(s);
            NotifyLibraryViewChanged();
            return;
        }

        if (playlist.Songs.Count > 0)
        {
            foreach (var s in playlist.Songs) ActivePlaylistTracks.Add(s);
            NotifyLibraryViewChanged();
            return;
        }

        IsLoadingPlaylist = true;
        try
        {
            var tracks = await _bridge.Auth.FetchPlaylistTracksAsync(playlist.SourceId, playlist.Id);
            playlist.Songs = tracks;
            if (ActivePlaylist?.PlaylistKey == playlist.PlaylistKey)
            {
                ActivePlaylistTracks.Clear();
                foreach (var s in tracks) ActivePlaylistTracks.Add(s);
            }
        }
        finally
        {
            IsLoadingPlaylist = false;
            NotifyLibraryViewChanged();
        }
    }

    public UserPlaylistItem? CreateLocalPlaylist(string rawName)
    {
        var name = rawName.Trim();
        if (string.IsNullOrWhiteSpace(name)) return null;
        var item = new UserPlaylistItem
        {
            Id = $"local-{Guid.NewGuid():N}",
            SourceId = "local",
            SourceName = "本地歌单",
            Name = name,
            IsCloud = false,
            Songs = new List<SongItem>(),
        };
        _localPlaylists.Insert(0, item);
        _library.SaveLocalPlaylists(_localPlaylists);
        RebuildUserPlaylists();
        StatusMessage = $"已创建本地歌单「{name}」";
        return item;
    }

    public void CloseActivePlaylist()
    {
        ActivePlaylist = null;
        ActivePage = string.IsNullOrEmpty(_previousPage) || _previousPage is "playlist" or "lyrics"
            ? "home"
            : _previousPage;
        NotifyLibraryViewChanged();
    }

    private void NotifyLibraryViewChanged()
    {
        OnPropertyChanged(nameof(LibraryHeaderTitle));
        OnPropertyChanged(nameof(LibraryHeaderSubtitle));
        OnPropertyChanged(nameof(LibraryCoverUrl));
        OnPropertyChanged(nameof(CurrentLibraryTracks));
        OnPropertyChanged(nameof(IsLikedHeaderVisibility));
        OnPropertyChanged(nameof(HasPlaylistBackVisibility));
        OnPropertyChanged(nameof(IsPlaylistCoverVisibility));
        OnPropertyChanged(nameof(IsPlaylistFallbackVisibility));
        OnPropertyChanged(nameof(PlaylistEmptyVisibility));
        OnPropertyChanged(nameof(LikedCountLabel));
        OnPropertyChanged(nameof(LikedCountBadgeText));
    }

    public void ImportFiles(IEnumerable<string> paths)
    {
        var imported = LocalLibraryService.ImportAudioFiles(paths);
        foreach (var item in imported) LocalTracks.Insert(0, item);
        NotifyHomeContentChanged();
        StatusMessage = imported.Count > 0 ? $"已导入 {imported.Count} 首本地音频" : "未识别到支持的音频文件";
    }

    public Visibility HasSearchSongsVisibility => SearchResults.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasSearchArtistsVisibility => SearchArtists.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasSearchAlbumsVisibility => SearchAlbums.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility SearchClearBtnVisibility =>
        string.IsNullOrEmpty(SearchKeyword) ? Visibility.Collapsed : Visibility.Visible;

    public void ClearSearch()
    {
        SearchKeyword = string.Empty;
        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();
        NotifySearchResultsChanged();
        _ = LoadRandomSearchDiscoveryAsync(forceRefresh: true);
    }

    /// 搜索发现页未输入关键词时，从平台实时热搜随机抽取主题拉取单曲/歌手/专辑，杜绝固定死数据或空屏。
    public async Task LoadRandomSearchDiscoveryAsync(bool forceRefresh = false)
    {
        if (!string.IsNullOrWhiteSpace(SearchKeyword)) return;
        if (!forceRefresh && SearchResults.Count > 0 && !string.IsNullOrWhiteSpace(SearchDiscoveryTopic)) return;
        if (_isLoadingSearchDiscovery) return;
        _isLoadingSearchDiscovery = true;
        try
        {
            if (HotSearchKeywords.Count == 0 || forceRefresh)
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
            await LoadRandomSearchDiscoveryAsync(forceRefresh: true);
            return;
        }
        SearchDiscoveryTopic = string.Empty;
        await ExecuteSearchQueryAsync(kw, includeLocalMatches: true, shuffleResults: false);
    }

    private async Task ExecuteSearchQueryAsync(string kw, bool includeLocalMatches, bool shuffleResults)
    {
        _expandAllSearchSongs = false;
        SearchResults.Clear();
        SearchArtists.Clear();
        SearchAlbums.Clear();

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
        NotifySearchResultsChanged();
        StatusMessage = $"搜索“{kw}”找到 {SearchResults.Count} 首单曲、{SearchArtists.Count} 位歌手、{SearchAlbums.Count} 张专辑";
    }

    private static void ShuffleList<T>(IList<T> list)
    {
        for (var i = list.Count - 1; i > 0; i--)
        {
            var j = Random.Shared.Next(i + 1);
            (list[i], list[j]) = (list[j], list[i]);
        }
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

    public void ToggleLikeCurrent()
    {
        if (CurrentSong is null)
        {
            NotifyEmptyTrackInteraction();
            return;
        }
        var existing = LikedSongs.FirstOrDefault(s => s.SongKey == CurrentSong.SongKey);
        if (existing is not null)
        {
            LikedSongs.Remove(existing);
            StatusMessage = $"已取消喜欢：{CurrentSong.Title}";
        }
        else
        {
            LikedSongs.Insert(0, CurrentSong);
            StatusMessage = $"已添加到我喜欢：{CurrentSong.Title}";
        }
        _library.SaveLikedSongs(LikedSongs);
        OnPropertyChanged(nameof(IsCurrentSongLiked));
        OnPropertyChanged(nameof(LikedCountLabel));
        OnPropertyChanged(nameof(LikedCountBadgeText));
        OnPropertyChanged(nameof(PlaylistEmptyVisibility));
    }

    public async Task PushSyncAsync()
    {
        var ok = await _bridge.PushSyncSnapshotAsync(LikedSongs);
        StatusMessage = ok ? $"已推送 {LikedSongs.Count} 首喜欢曲目到跨端快照" : "跨端同步推送失败";
    }

    public async Task PullSyncAsync()
    {
        var pulled = await _bridge.PullSyncLikedSongsAsync();
        var keys = LikedSongs.Select(s => s.SongKey).ToHashSet();
        var added = 0;
        foreach (var s in pulled.Where(s => keys.Add(s.SongKey)))
        {
            LikedSongs.Insert(0, s);
            added++;
        }
        if (added > 0) _library.SaveLikedSongs(LikedSongs);
        StatusMessage = $"已从跨端快照合并 {added} 首我喜欢的曲目";
    }

    public void ApplyDemoShowcase(
        IList<SongItem> tracks,
        List<LyricLineItem> lyrics,
        IList<CommentItem> comments,
        IList<PluginSummary> plugins)
    {
        LocalTracks.Clear();
        RecommendTracks.Clear();
        LikedSongs.Clear();
        Comments.Clear();
        Plugins.Clear();
        foreach (var song in tracks)
        {
            LocalTracks.Add(song);
            RecommendTracks.Add(song);
        }
        foreach (var fav in tracks.Take(3)) LikedSongs.Add(fav);
        foreach (var c in comments) Comments.Add(c);
        foreach (var p in plugins) Plugins.Add(p);

        BridgeOnline = true;
        CurrentSong = tracks.FirstOrDefault();
        DurationMs = CurrentSong?.DurationMs ?? 224_000;
        PositionMs = 22_500;
        IsPlaying = true;
        QualityLabel = "母带 · 24bit";
        History = tracks.Select((song, idx) => new ListeningRecordItem
        {
            SongKey = song.SongKey,
            Song = song,
            PlayedAt = DateTimeOffset.UtcNow.AddMinutes(-idx * 25).ToUnixTimeMilliseconds(),
            ListenedMs = 185_000 + idx * 14_000,
            Completed = true
        }).ToList();
        RefreshRecentRecords();
        OnPropertyChanged(nameof(FeaturedTracks));
        OnPropertyChanged(nameof(RecentAlbumTracks));
        OnPropertyChanged(nameof(Report));
        NotifyHomeContentChanged();
        ApplyParsedLyrics(lyrics);
        UpdateActiveLyric(PositionMs);
        StatusMessage = "演示模式 · Windows 原生 WPF + DWM Mica";
    }

    private void RefreshRecentRecords()
    {
        RecentRecords.Clear();
        foreach (var item in History.Take(30)) RecentRecords.Add(item);
    }
}
