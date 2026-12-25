// Windows 主视图模型歌手与专辑详情域：支持歌手主页（头像、别名、统计、3列热门单曲与专辑）、专辑详情及返回历史栈。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private sealed record DetailBackEntry(string Page, ArtistItem? Artist = null, AlbumItem? Album = null);
    private sealed record CachedArtistDetail(DateTimeOffset ExpiresAt, ArtistItem Artist, List<SongItem> HotSongs, List<AlbumItem> Albums);
    private sealed record CachedAlbumDetail(DateTimeOffset ExpiresAt, AlbumItem Album, List<SongItem> Tracks);

    private static readonly TimeSpan DetailCacheTtl = TimeSpan.FromMinutes(5);

    private readonly Stack<DetailBackEntry> _detailBackStack = new();
    private readonly HashSet<string> _followedArtists = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, CachedArtistDetail> _artistDetailCache = new(StringComparer.OrdinalIgnoreCase);
    private readonly Dictionary<string, CachedAlbumDetail> _albumDetailCache = new(StringComparer.OrdinalIgnoreCase);

    private ArtistItem? _activeArtist;
    private AlbumItem? _activeAlbum;
    private string _activeCollectionTitle = string.Empty;
    private string _activeCollectionSubtitle = string.Empty;
    private string _activeCollectionKind = "tracks";
    private string _selectedCollectionGroupKey = "all";
    private bool _isLoadingDetail;
    private int _artistSongsColumns = 3;
    private int _artistAlbumColumns = 5;
    private int _artistLoadGen;
    private int _albumLoadGen;

    public ArtistItem? ActiveArtist
    {
        get => _activeArtist;
        private set
        {
            if (SetField(ref _activeArtist, value))
            {
                NotifyArtistDetailChanged();
            }
        }
    }

    public AlbumItem? ActiveAlbum
    {
        get => _activeAlbum;
        private set
        {
            if (SetField(ref _activeAlbum, value))
            {
                NotifyAlbumDetailChanged();
            }
        }
    }

    public bool IsLoadingDetail
    {
        get => _isLoadingDetail;
        private set
        {
            if (SetField(ref _isLoadingDetail, value))
            {
                OnPropertyChanged(nameof(DetailLoadingVisibility));
            }
        }
    }

    public Visibility DetailLoadingVisibility => IsLoadingDetail ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasArtistAliasVisibility =>
        !string.IsNullOrWhiteSpace(ActiveArtist?.AliasLine) ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasArtistSongsVisibility =>
        ArtistHotSongs.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility HasArtistAlbumsVisibility =>
        ArtistAlbums.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public AlbumItem? ArtistLatestAlbum => ArtistAlbums.FirstOrDefault();
    public Visibility HasArtistLatestAlbumVisibility =>
        ArtistLatestAlbum is not null ? Visibility.Visible : Visibility.Collapsed;
    public IEnumerable<SongItem> ArtistTopSongsPreview => ArtistHotSongs.Take(Math.Clamp(_artistSongsColumns, 2, 4) * 3);
    public IEnumerable<AlbumItem> ArtistAlbumsPreview => ArtistAlbums.Take(Math.Clamp(_artistAlbumColumns, 4, 8) * 2);
    public int ArtistTotalSongsCount => Math.Max(ActiveArtist?.MusicSize ?? 0, ArtistHotSongs.Count);
    public int ArtistTotalAlbumsCount => Math.Max(ActiveArtist?.AlbumSize ?? 0, ArtistAlbums.Count);
    public string ArtistSongsMoreLabel =>
        ArtistTotalSongsCount > ArtistTopSongsPreview.Count()
            ? $"全部 {ArtistTotalSongsCount} 首"
            : (ArtistTotalSongsCount > 0 ? $"{ArtistTotalSongsCount} 首" : string.Empty);
    public string ArtistAlbumsMoreLabel =>
        ArtistTotalAlbumsCount > ArtistAlbumsPreview.Count()
            ? $"全部 {ArtistTotalAlbumsCount} 张专辑"
            : (ArtistTotalAlbumsCount > 0 ? $"{ArtistTotalAlbumsCount} 张" : string.Empty);
    public Visibility ArtistEmptyStateVisibility =>
        !IsLoadingDetail && ActiveArtist is not null && ArtistHotSongs.Count == 0 && ArtistAlbums.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility HasAlbumTracksVisibility =>
        DisplayedAlbumTracks.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
    public Visibility AlbumEmptyStateVisibility =>
        !IsLoadingDetail && ActiveAlbum is not null && DisplayedAlbumTracks.Count == 0
            ? Visibility.Visible
            : Visibility.Collapsed;

    public void UpdateArtistSongsColumns(int columns)
    {
        var clamped = Math.Clamp(columns, 2, 4);
        if (_artistSongsColumns == clamped) return;
        _artistSongsColumns = clamped;
        OnPropertyChanged(nameof(ArtistTopSongsPreview));
        OnPropertyChanged(nameof(ArtistSongsMoreLabel));
    }

    public void UpdateArtistAlbumColumns(int columns)
    {
        var clamped = Math.Clamp(columns, 4, 8);
        if (_artistAlbumColumns == clamped) return;
        _artistAlbumColumns = clamped;
        OnPropertyChanged(nameof(ArtistAlbumsPreview));
        OnPropertyChanged(nameof(ArtistAlbumsMoreLabel));
    }
    public string FollowArtistIconKey => IsActiveArtistFollowed ? "starFill" : "starOutline";
    public string ArtistBioText =>
        !string.IsNullOrWhiteSpace(ActiveArtist?.BriefDesc)
            ? ActiveArtist.BriefDesc.Trim()
            : (ActiveArtist is null ? string.Empty : $"{ActiveArtist.Name} · {ActiveArtist.StatsLine}");
    public Visibility HasAlbumDescVisibility =>
        !string.IsNullOrWhiteSpace(ActiveAlbum?.Description) ? Visibility.Visible : Visibility.Collapsed;

    public string ActiveCollectionTitle
    {
        get => _activeCollectionTitle;
        private set => SetField(ref _activeCollectionTitle, value);
    }

    public string ActiveCollectionSubtitle
    {
        get => _activeCollectionSubtitle;
        private set => SetField(ref _activeCollectionSubtitle, value);
    }

    public Visibility CollectionGroupedPlaylistsVisibility =>
        _activeCollectionKind == "grouped-playlists" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionPlaylistsVisibility =>
        _activeCollectionKind == "playlists" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionArtistsVisibility =>
        _activeCollectionKind == "artists" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionAlbumsVisibility =>
        _activeCollectionKind == "albums" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionTracksVisibility =>
        _activeCollectionKind == "tracks" ? Visibility.Visible : Visibility.Collapsed;

    /// 从主页、侧边栏或搜索发现点击任意带「>」的分区标题进入完整浏览视图。
    public void OpenHomeCollection(string sectionKey)
    {
        PushCurrentDetailHistory();
        ClearCollectionRemotePaging();
        CollectionPlaylists.Clear();
        CollectionPlaylistGroups.Clear();
        CollectionGroupFilters.Clear();
        CollectionArtists.Clear();
        CollectionAlbums.Clear();
        CollectionTracks.Clear();
        DisplayedCollectionTracks.Clear();
        DisplayedCollectionAlbums.Clear();
        var topicLabel = !string.IsNullOrWhiteSpace(ActiveSearchQuery)
            ? ActiveSearchQuery.Trim()
            : SearchDiscoveryTopic;

        switch (sectionKey)
        {
            case "my-playlists":
                _activeCollectionKind = "grouped-playlists";
                _selectedCollectionGroupKey = "all";
                ActiveCollectionTitle = "我的歌单";
                RefreshCollectionPlaylistGroups();
                break;
            case "recommend-playlists":
                _activeCollectionKind = "playlists";
                ActiveCollectionTitle = RecommendPlaylistsTitle;
                foreach (var pl in RecommendPlaylists) CollectionPlaylists.Add(pl);
                ActiveCollectionSubtitle = $"共 {CollectionPlaylists.Count} 个精选推荐歌单";
                break;
            case "albums" when RecommendAlbums.Count > 0:
                _activeCollectionKind = "albums";
                ActiveCollectionTitle = "热门唱片与发现";
                foreach (var al in RecommendAlbums) CollectionAlbums.Add(al);
                ActiveCollectionSubtitle = $"共 {CollectionAlbums.Count} 张热门新碟与唱片";
                break;
            case "featured":
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = "为你精选";
                foreach (var t in RecommendTracks.Concat(LocalTracks)) CollectionTracks.Add(t);
                ActiveCollectionSubtitle = $"共 {CollectionTracks.Count} 首编辑与每日专属精选曲目";
                break;
            case "albums":
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = "热门唱片与发现";
                foreach (var t in RecentAlbumTracks) CollectionTracks.Add(t);
                ActiveCollectionSubtitle = $"共 {CollectionTracks.Count} 首热门发现曲目";
                break;
            case "search-artists":
                _activeCollectionKind = "artists";
                ActiveCollectionTitle = string.IsNullOrWhiteSpace(topicLabel) ? "热门歌手" : $"「{topicLabel}」相关歌手";
                foreach (var ar in SearchArtists) CollectionArtists.Add(ar);
                ActiveCollectionSubtitle = $"共 {CollectionArtists.Count} 位相关歌手";
                break;
            case "search-albums":
                _activeCollectionKind = "albums";
                ActiveCollectionTitle = string.IsNullOrWhiteSpace(topicLabel) ? "热门专辑" : $"「{topicLabel}」相关专辑";
                foreach (var al in SearchAlbums) CollectionAlbums.Add(al);
                ActiveCollectionSubtitle = $"共 {CollectionAlbums.Count} 张相关专辑";
                break;
            case "search-songs":
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = string.IsNullOrWhiteSpace(topicLabel) ? "热门单曲" : $"「{topicLabel}」全部单曲";
                foreach (var t in SearchResults) CollectionTracks.Add(t);
                ActiveCollectionSubtitle = $"共 {CollectionTracks.Count} 首单曲";
                break;
            case "artist-songs":
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = ActiveArtist is null ? "热门单曲" : $"{ActiveArtist.Name} · 热门单曲";
                foreach (var t in ArtistHotSongs) CollectionTracks.Add(t);
                ConfigureArtistCollectionPaging("artist_songs", ActiveArtist, CollectionTracks.Count, ArtistTotalSongsCount);
                ActiveCollectionSubtitle = ArtistTotalSongsCount > CollectionTracks.Count
                    ? $"共 {ArtistTotalSongsCount} 首热门作品 · 已加载 {CollectionTracks.Count} 首"
                    : $"共 {CollectionTracks.Count} 首热门作品";
                break;
            case "artist-albums":
                _activeCollectionKind = "albums";
                ActiveCollectionTitle = ActiveArtist is null ? "全部专辑" : $"{ActiveArtist.Name} · 全部专辑";
                foreach (var al in ArtistAlbums) CollectionAlbums.Add(al);
                ConfigureArtistCollectionPaging("artist_albums", ActiveArtist, CollectionAlbums.Count, ArtistTotalAlbumsCount);
                ActiveCollectionSubtitle = ArtistTotalAlbumsCount > CollectionAlbums.Count
                    ? $"共 {ArtistTotalAlbumsCount} 张发行专辑 · 已加载 {CollectionAlbums.Count} 张"
                    : $"共 {CollectionAlbums.Count} 张发行专辑";
                break;
            default:
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = "为你挑选";
                var pool = RecommendTracks.Count > 0 ? RecommendTracks : LocalTracks;
                foreach (var t in pool) CollectionTracks.Add(t);
                ActiveCollectionSubtitle = $"共 {CollectionTracks.Count} 首为你挑选的曲目";
                break;
        }

        SyncDisplayedCollectionItems(reset: true);
        OnPropertyChanged(nameof(CollectionGroupedPlaylistsVisibility));
        OnPropertyChanged(nameof(CollectionPlaylistsVisibility));
        OnPropertyChanged(nameof(CollectionArtistsVisibility));
        OnPropertyChanged(nameof(CollectionAlbumsVisibility));
        OnPropertyChanged(nameof(CollectionTracksVisibility));
        ActivePage = "collection";
        if (_activeCollectionKind == "tracks" && CollectionTracks.Count == 0 && _collectionRemoteHasMore)
            _ = LoadMoreCollectionItemsAsync();
        else if (_activeCollectionKind == "albums" && CollectionAlbums.Count == 0 && _collectionRemoteHasMore)
            _ = LoadMoreCollectionItemsAsync();
    }

    public void SelectCollectionGroupFilter(string groupKey)
    {
        _selectedCollectionGroupKey = string.IsNullOrWhiteSpace(groupKey) ? "all" : groupKey;
        RefreshCollectionPlaylistGroups();
    }

    internal void RefreshCollectionPlaylistGroups()
    {
        CollectionGroupFilters.Clear();
        CollectionPlaylistGroups.Clear();

        CollectionGroupFilters.Add(new PlaylistGroupFilterChip
        {
            GroupKey = "all",
            Label = "全部",
            Count = UserPlaylists.Count,
            IsSelected = string.Equals(_selectedCollectionGroupKey, "all", StringComparison.OrdinalIgnoreCase),
        });

        foreach (var g in GroupedUserPlaylists)
        {
            CollectionGroupFilters.Add(new PlaylistGroupFilterChip
            {
                GroupKey = g.GroupKey,
                Label = g.DisplayTitle,
                Count = g.Count,
                IsSelected = string.Equals(_selectedCollectionGroupKey, g.GroupKey, StringComparison.OrdinalIgnoreCase),
            });
            if (string.Equals(_selectedCollectionGroupKey, "all", StringComparison.OrdinalIgnoreCase) ||
                string.Equals(_selectedCollectionGroupKey, g.GroupKey, StringComparison.OrdinalIgnoreCase))
            {
                CollectionPlaylistGroups.Add(g);
            }
        }

        if (CollectionPlaylistGroups.Count == 0 && GroupedUserPlaylists.Count > 0)
        {
            _selectedCollectionGroupKey = "all";
            foreach (var g in GroupedUserPlaylists) CollectionPlaylistGroups.Add(g);
            if (CollectionGroupFilters.Count > 0) CollectionGroupFilters[0].IsSelected = true;
        }

        var shownCount = CollectionPlaylistGroups.Sum(g => g.Count);
        ActiveCollectionSubtitle = GroupedUserPlaylists.Count > 1
            ? $"共 {shownCount} 个歌单 · 按平台与创建/收藏划分为 {GroupedUserPlaylists.Count} 个分组"
            : $"共 {shownCount} 个个人与收藏歌单";
    }

    public bool IsActiveArtistFollowed =>
        ActiveArtist is not null && _followedArtists.Contains($"{ActiveArtist.SourceId}:{ActiveArtist.Name}");

    public string FollowArtistGlyph => IsActiveArtistFollowed ? "✓" : "+";

    public void ToggleFollowActiveArtist()
    {
        if (ActiveArtist is null) return;
        var key = $"{ActiveArtist.SourceId}:{ActiveArtist.Name}";
        if (!_followedArtists.Add(key))
        {
            _followedArtists.Remove(key);
            StatusMessage = $"已取消关注「{ActiveArtist.Name}」";
        }
        else
        {
            StatusMessage = $"已关注歌手「{ActiveArtist.Name}」";
        }
        OnPropertyChanged(nameof(IsActiveArtistFollowed));
        OnPropertyChanged(nameof(FollowArtistGlyph));
        OnPropertyChanged(nameof(FollowArtistIconKey));
    }

    public async Task OpenArtistDetailAsync(
        string sourceId,
        string? artistId,
        string artistName,
        bool pushHistory = true)
    {
        if (string.IsNullOrWhiteSpace(artistName) && string.IsNullOrWhiteSpace(artistId)) return;
        if (pushHistory && ActivePage != "lyrics")
        {
            PushCurrentDetailHistory();
        }
        var placeholder = new ArtistItem
        {
            Id = artistId ?? string.Empty,
            SourceId = sourceId ?? string.Empty,
            Name = artistName,
        };
        var cacheKey = $"{placeholder.SourceId}|{placeholder.Id}|{artistName.Trim()}";
        var gen = ++_artistLoadGen;
        if (_artistDetailCache.TryGetValue(cacheKey, out var cached) && cached.ExpiresAt > DateTimeOffset.UtcNow)
        {
            ActiveArtist = cached.Artist;
            ArtistHotSongs.Clear();
            foreach (var s in cached.HotSongs) ArtistHotSongs.Add(s);
            ArtistAlbums.Clear();
            foreach (var al in cached.Albums) ArtistAlbums.Add(al);
            IsLoadingDetail = false;
            ActivePage = "artist";
            NotifyArtistDetailChanged();
            return;
        }

        ActiveArtist = placeholder;
        ArtistHotSongs.Clear();
        ArtistAlbums.Clear();
        ActivePage = "artist";
        NotifyArtistDetailChanged();

        IsLoadingDetail = true;
        try
        {
            var res = await _bridge.FetchArtistDetailAsync(placeholder.SourceId, placeholder.Id, artistName);
            if (_artistLoadGen != gen) return;
            if (res.HasValue)
            {
                // 保留平台返回的完整首批歌曲与专辑，首屏仅按预览数量展示。
                var topSongs = res.Value.HotSongs.ToList();
                var topAlbums = res.Value.Albums.ToList();
                if (_artistDetailCache.Count > 48) _artistDetailCache.Clear();
                _artistDetailCache[cacheKey] = new CachedArtistDetail(
                    DateTimeOffset.UtcNow + DetailCacheTtl,
                    res.Value.Artist,
                    topSongs,
                    topAlbums);
                ActiveArtist = res.Value.Artist;
                ArtistHotSongs.Clear();
                foreach (var s in topSongs) ArtistHotSongs.Add(s);
                ArtistAlbums.Clear();
                foreach (var al in topAlbums) ArtistAlbums.Add(al);
            }
        }
        finally
        {
            if (_artistLoadGen == gen)
            {
                IsLoadingDetail = false;
                NotifyArtistDetailChanged();
            }
        }
    }

    public async Task OpenAlbumDetailAsync(
        string sourceId,
        string? albumId,
        string albumName,
        string? artistName = null,
        bool pushHistory = true)
    {
        if (string.IsNullOrWhiteSpace(albumName) && string.IsNullOrWhiteSpace(albumId)) return;
        if (pushHistory && ActivePage != "lyrics")
        {
            PushCurrentDetailHistory();
        }
        var placeholder = new AlbumItem
        {
            Id = albumId ?? string.Empty,
            SourceId = sourceId ?? string.Empty,
            Name = albumName,
            ArtistName = string.IsNullOrWhiteSpace(artistName) ? "未知歌手" : artistName,
        };
        var cacheKey = $"{placeholder.SourceId}|{placeholder.Id}|{albumName.Trim()}|{artistName?.Trim()}";
        var gen = ++_albumLoadGen;
        if (_albumDetailCache.TryGetValue(cacheKey, out var cached) && cached.ExpiresAt > DateTimeOffset.UtcNow)
        {
            ActiveAlbum = cached.Album;
            AlbumTracks.Clear();
            foreach (var t in cached.Tracks) AlbumTracks.Add(t);
            SyncDisplayedAlbumTracks(reset: true);
            IsLoadingDetail = false;
            ActivePage = "album";
            NotifyAlbumDetailChanged();
            return;
        }

        ActiveAlbum = placeholder;
        AlbumTracks.Clear();
        SyncDisplayedAlbumTracks(reset: true);
        ActivePage = "album";
        NotifyAlbumDetailChanged();

        IsLoadingDetail = true;
        try
        {
            var res = await _bridge.FetchAlbumDetailAsync(placeholder.SourceId, placeholder.Id, albumName, artistName);
            if (_albumLoadGen != gen) return;
            if (res.HasValue)
            {
                if (_albumDetailCache.Count > 48) _albumDetailCache.Clear();
                _albumDetailCache[cacheKey] = new CachedAlbumDetail(
                    DateTimeOffset.UtcNow + DetailCacheTtl,
                    res.Value.Album,
                    res.Value.Tracks);
                ActiveAlbum = res.Value.Album;
                AlbumTracks.Clear();
                foreach (var t in res.Value.Tracks) AlbumTracks.Add(t);
                SyncDisplayedAlbumTracks(reset: true);
            }
        }
        finally
        {
            if (_albumLoadGen == gen)
            {
                IsLoadingDetail = false;
                NotifyAlbumDetailChanged();
            }
        }
    }

    public Task OpenArtistFromSongAsync(SongItem song) =>
        OpenArtistDetailAsync(song.SourceId, song.ArtistId, song.PrimaryArtistName);

    public Task OpenAlbumFromSongAsync(SongItem song) =>
        OpenAlbumDetailAsync(song.SourceId, song.AlbumId, song.AlbumName, song.PrimaryArtistName);

    /// 供 3D Cover Flow 翻转查看曲目时按需解析云端歌单曲目。
    public async Task<List<SongItem>> ResolvePlaylistTracksAsync(UserPlaylistItem playlist)
    {
        if (playlist.HasCompleteTracks) return playlist.Songs.ToList();
        if (!playlist.IsCloud) return new List<SongItem>();
        try
        {
            var tracks = await _bridge.Auth.FetchPlaylistTracksAsync(playlist.SourceId, playlist.Id);
            if (tracks.Count >= playlist.Songs.Count) playlist.Songs = tracks;
            return playlist.Songs;
        }
        catch (Exception ex) when (IsRefreshFailure(ex))
        {
            return playlist.Songs.ToList();
        }
    }

    /// 供 3D Cover Flow 翻转查看或播放推荐专辑时按需解析曲目。
    public async Task<List<SongItem>> ResolveAlbumTracksAsync(AlbumItem album)
    {
        try
        {
            var res = await _bridge.FetchAlbumDetailAsync(album.SourceId, album.Id, album.Name, album.ArtistName);
            return res.HasValue ? res.Value.Tracks : new List<SongItem>();
        }
        catch
        {
            return new List<SongItem>();
        }
    }

    public async Task NavigateBackFromDetailAsync()
    {
        if (_detailBackStack.Count == 0)
        {
            ActivePage = "home";
            return;
        }
        var prev = _detailBackStack.Pop();
        if (prev.Page == "artist" && prev.Artist is not null)
        {
            await OpenArtistDetailAsync(prev.Artist.SourceId, prev.Artist.Id, prev.Artist.Name, pushHistory: false);
            return;
        }
        if (prev.Page == "album" && prev.Album is not null)
        {
            await OpenAlbumDetailAsync(prev.Album.SourceId, prev.Album.Id, prev.Album.Name, prev.Album.ArtistName, pushHistory: false);
            return;
        }
        ActivePage = string.IsNullOrWhiteSpace(prev.Page) ? "home" : prev.Page;
    }

    private void PushCurrentDetailHistory()
    {
        if (ActivePage == "artist" && ActiveArtist is not null)
        {
            _detailBackStack.Push(new DetailBackEntry("artist", Artist: ActiveArtist));
        }
        else if (ActivePage == "album" && ActiveAlbum is not null)
        {
            _detailBackStack.Push(new DetailBackEntry("album", Album: ActiveAlbum));
        }
        else if (!string.IsNullOrWhiteSpace(ActivePage))
        {
            _detailBackStack.Push(new DetailBackEntry(ActivePage));
        }
    }

    private void NotifyArtistDetailChanged()
    {
        OnPropertyChanged(nameof(HasArtistAliasVisibility));
        OnPropertyChanged(nameof(HasArtistSongsVisibility));
        OnPropertyChanged(nameof(HasArtistAlbumsVisibility));
        OnPropertyChanged(nameof(ArtistLatestAlbum));
        OnPropertyChanged(nameof(HasArtistLatestAlbumVisibility));
        OnPropertyChanged(nameof(ArtistTopSongsPreview));
        OnPropertyChanged(nameof(ArtistAlbumsPreview));
        OnPropertyChanged(nameof(ArtistTotalSongsCount));
        OnPropertyChanged(nameof(ArtistTotalAlbumsCount));
        OnPropertyChanged(nameof(ArtistSongsMoreLabel));
        OnPropertyChanged(nameof(ArtistAlbumsMoreLabel));
        OnPropertyChanged(nameof(ArtistEmptyStateVisibility));
        OnPropertyChanged(nameof(ArtistBioText));
        OnPropertyChanged(nameof(IsActiveArtistFollowed));
        OnPropertyChanged(nameof(FollowArtistGlyph));
        OnPropertyChanged(nameof(FollowArtistIconKey));
    }

    private void NotifyAlbumDetailChanged()
    {
        OnPropertyChanged(nameof(HasAlbumDescVisibility));
        NotifyAlbumPaginationState();
    }
}
