// Windows 全列表增量渲染与滚动分页调度：避免千首级列表一次建树卡顿，并严格隔离歌单/专辑/歌手单源分页状态。

using System.Collections.ObjectModel;
using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private const int ListInitialPageSize = 50;
    private const int ListPageStep = 50;
    private const int AlbumGridInitialSize = 30;
    private const int AlbumGridPageStep = 30;

    private int _libraryVisibleLimit = ListInitialPageSize;
    private int _albumVisibleLimit = ListInitialPageSize;
    private int _collectionVisibleLimit = ListInitialPageSize;

    private int _activePlaylistTotal;
    private int _activePlaylistNextOffset;
    private bool _activePlaylistHasMore;

    private string _collectionRemoteKind = string.Empty;
    private string _collectionRemoteSourceId = string.Empty;
    private string _collectionRemoteEntityId = string.Empty;
    private string _collectionRemoteEntityName = string.Empty;
    private int _collectionRemoteTotal;
    private int _collectionRemoteNextOffset;
    private bool _collectionRemoteHasMore;
    private bool _isLoadingCollectionInitial;
    private bool _isLoadingMoreLibrary;
    private bool _isLoadingMoreAlbum;
    private bool _isLoadingMoreCollection;

    private int _libraryPageGen;
    private int _collectionPageGen;
    private CancellationTokenSource? _queueHydrateCts;

    public ObservableCollection<SongItem> DisplayedLibraryTracks { get; } = new();
    public ObservableCollection<SongItem> DisplayedAlbumTracks { get; } = new();
    public ObservableCollection<SongItem> DisplayedCollectionTracks { get; } = new();
    public ObservableCollection<AlbumItem> DisplayedCollectionAlbums { get; } = new();

    public bool IsLoadingMoreLibrary
    {
        get => _isLoadingMoreLibrary;
        private set
        {
            if (SetField(ref _isLoadingMoreLibrary, value)) NotifyLibraryPaginationState();
        }
    }

    public bool IsLoadingMoreAlbum
    {
        get => _isLoadingMoreAlbum;
        private set
        {
            if (SetField(ref _isLoadingMoreAlbum, value)) NotifyAlbumPaginationState();
        }
    }

    public bool IsLoadingCollectionInitial
    {
        get => _isLoadingCollectionInitial;
        private set
        {
            if (SetField(ref _isLoadingCollectionInitial, value)) NotifyCollectionPaginationState();
        }
    }

    public bool IsLoadingMoreCollection
    {
        get => _isLoadingMoreCollection;
        private set
        {
            if (SetField(ref _isLoadingMoreCollection, value)) NotifyCollectionPaginationState();
        }
    }

    public bool HasMoreLibraryTracks
    {
        get
        {
            if (ActivePlaylist is not null)
            {
                return DisplayedLibraryTracks.Count < ActivePlaylistTracks.Count || _activePlaylistHasMore;
            }
            return DisplayedLibraryTracks.Count < LikedSongs.Count
                || _cloudLibraries.Values.Any(c => SelectedSource(c.SourceId) && c.HasMore);
        }
    }

    public bool HasMoreAlbumTracks => DisplayedAlbumTracks.Count < AlbumTracks.Count;

    public bool HasMoreCollectionItems
    {
        get
        {
            if (_activeCollectionKind == "tracks")
            {
                return DisplayedCollectionTracks.Count < CollectionTracks.Count || _collectionRemoteHasMore;
            }
            if (_activeCollectionKind == "albums")
            {
                return DisplayedCollectionAlbums.Count < CollectionAlbums.Count || _collectionRemoteHasMore;
            }
            return false;
        }
    }

    public Visibility LibraryLoadMoreLoadingVisibility =>
        IsLoadingMoreLibrary ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LibraryLoadMoreButtonVisibility =>
        !IsLoadingMoreLibrary && !IsLoadingPlaylist && HasMoreLibraryTracks ? Visibility.Visible : Visibility.Collapsed;
    public Visibility LibraryAllLoadedVisibility =>
        !IsLoadingMoreLibrary && !IsLoadingPlaylist && !HasMoreLibraryTracks && DisplayedLibraryTracks.Count > 0
            ? Visibility.Visible
            : Visibility.Collapsed;
    public string LibraryFooterSummary
    {
        get
        {
            var total = ActivePlaylist is null
                ? Math.Max(TotalLikedCount, DisplayedLibraryTracks.Count)
                : Math.Max(_activePlaylistTotal, Math.Max(ActivePlaylist.TrackCount, DisplayedLibraryTracks.Count));
            return $"已全部加载 · 共 {total} 首";
        }
    }

    public Visibility AlbumLoadMoreLoadingVisibility =>
        IsLoadingMoreAlbum ? Visibility.Visible : Visibility.Collapsed;
    public Visibility AlbumLoadMoreButtonVisibility =>
        !IsLoadingMoreAlbum && !IsLoadingDetail && HasMoreAlbumTracks ? Visibility.Visible : Visibility.Collapsed;

    public Visibility CollectionLoadingVisibility =>
        (_activeCollectionKind == "grouped-playlists" && IsRefreshingLibrary && CollectionPlaylistGroups.Count == 0)
        || IsLoadingCollectionInitial
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility CollectionEmptyVisibility =>
        CollectionLoadingVisibility != Visibility.Visible
        && ((_activeCollectionKind == "tracks" && DisplayedCollectionTracks.Count == 0)
            || (_activeCollectionKind == "albums" && DisplayedCollectionAlbums.Count == 0)
            || (_activeCollectionKind == "playlists" && CollectionPlaylists.Count == 0)
            || (_activeCollectionKind == "artists" && CollectionArtists.Count == 0)
            || (_activeCollectionKind == "grouped-playlists" && CollectionPlaylistGroups.Count == 0))
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility CollectionLoadMoreLoadingVisibility =>
        IsLoadingMoreCollection ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionLoadMoreButtonVisibility =>
        !IsLoadingMoreCollection && !IsLoadingCollectionInitial && HasMoreCollectionItems
            ? Visibility.Visible
            : Visibility.Collapsed;
    public Visibility CollectionAllLoadedVisibility =>
        !IsLoadingMoreCollection && !IsLoadingCollectionInitial && !HasMoreCollectionItems
        && ((_activeCollectionKind == "tracks" && DisplayedCollectionTracks.Count > 0)
            || (_activeCollectionKind == "albums" && DisplayedCollectionAlbums.Count > 0))
            ? Visibility.Visible
            : Visibility.Collapsed;
    public string CollectionFooterSummary
    {
        get
        {
            if (_activeCollectionKind == "albums")
            {
                var total = Math.Max(_collectionRemoteTotal, DisplayedCollectionAlbums.Count);
                return $"已全部加载 · 共 {total} 张";
            }
            var trackTotal = Math.Max(_collectionRemoteTotal, DisplayedCollectionTracks.Count);
            return $"已全部加载 · 共 {trackTotal} 首";
        }
    }

    /// 滚动接近底部时由主窗口统一触发，按当前活动页做本地窗口扩容与远端增量分页。
    public Task HandleMainScrollNearBottomAsync() => ActivePage switch
    {
        "liked" or "playlist" => LoadMoreLibraryTracksAsync(),
        "album" => LoadMoreAlbumTracksAsync(),
        "collection" => LoadMoreCollectionItemsAsync(),
        _ => Task.CompletedTask,
    };

    private void SyncDisplayedLibraryTracks(bool reset)
    {
        if (reset)
        {
            _libraryVisibleLimit = ListInitialPageSize;
            DisplayedLibraryTracks.Clear();
        }
        var source = ActivePlaylist is null ? LikedSongs : ActivePlaylistTracks;
        var targetCount = Math.Min(_libraryVisibleLimit, source.Count);
        SyncWindowPrefix(DisplayedLibraryTracks, source, targetCount, reset);
        NotifyLibraryPaginationState();
    }

    private void SyncDisplayedAlbumTracks(bool reset)
    {
        if (reset)
        {
            _albumVisibleLimit = ListInitialPageSize;
            DisplayedAlbumTracks.Clear();
        }
        var targetCount = Math.Min(_albumVisibleLimit, AlbumTracks.Count);
        SyncWindowPrefix(DisplayedAlbumTracks, AlbumTracks, targetCount, reset);
        NotifyAlbumPaginationState();
    }

    private void SyncDisplayedCollectionItems(bool reset)
    {
        if (_activeCollectionKind == "tracks")
        {
            if (reset)
            {
                _collectionVisibleLimit = ListInitialPageSize;
                DisplayedCollectionTracks.Clear();
            }
            var targetCount = Math.Min(_collectionVisibleLimit, CollectionTracks.Count);
            SyncWindowPrefix(DisplayedCollectionTracks, CollectionTracks, targetCount, reset);
        }
        else if (_activeCollectionKind == "albums")
        {
            if (reset)
            {
                _collectionVisibleLimit = AlbumGridInitialSize;
                DisplayedCollectionAlbums.Clear();
            }
            var targetCount = Math.Min(_collectionVisibleLimit, CollectionAlbums.Count);
            SyncWindowPrefix(DisplayedCollectionAlbums, CollectionAlbums, targetCount, reset);
        }
        NotifyCollectionPaginationState();
    }

    private static void SyncWindowPrefix<T>(ObservableCollection<T> target, IList<T> source, int targetCount, bool reset)
    {
        if (!reset && target.Count == targetCount) return;
        // 仅在数据重排或缩减时全量对齐，正常追加只执行 Add 避免销毁已有视觉树。
        var needReset = reset || target.Count > targetCount;
        if (!needReset)
        {
            for (var i = 0; i < target.Count; i++)
            {
                if (!EqualityComparer<T>.Default.Equals(target[i], source[i]))
                {
                    needReset = true;
                    break;
                }
            }
        }
        if (needReset)
        {
            target.Clear();
            for (var i = 0; i < targetCount; i++) target.Add(source[i]);
            return;
        }
        for (var i = target.Count; i < targetCount; i++) target.Add(source[i]);
    }

    public async Task LoadMoreLibraryTracksAsync()
    {
        if (IsLoadingMoreLibrary || IsLoadingPlaylist || !HasMoreLibraryTracks) return;
        var source = ActivePlaylist is null ? LikedSongs : ActivePlaylistTracks;
        _libraryVisibleLimit += ListPageStep;
        SyncDisplayedLibraryTracks(reset: false);

        var remainingBuffered = source.Count - DisplayedLibraryTracks.Count;
        if (remainingBuffered >= 20) return;

        if (ActivePlaylist is { IsCloud: true } playlist)
        {
            if (!_activePlaylistHasMore) return;
            var gen = _libraryPageGen;
            IsLoadingMoreLibrary = true;
            try
            {
                var page = await _bridge.FetchDetailPageSongsAsync(
                    playlist.SourceId, "playlist", playlist.Id, playlist.Name, null,
                    _activePlaylistNextOffset, ListPageStep);
                if (gen != _libraryPageGen || ActivePlaylist != playlist || page is null) return;
                _activePlaylistNextOffset = page.NextOffset;
                _activePlaylistTotal = Math.Max(_activePlaylistTotal, page.Total);
                _activePlaylistHasMore = page.HasMore;
                AppendUniqueSongs(ActivePlaylistTracks, page.Items);
                playlist.Songs = ActivePlaylistTracks.ToList();
                if (_activePlaylistTotal > playlist.TrackCount) playlist.TrackCount = _activePlaylistTotal;
                SyncTrackListPlayingStates(ActivePlaylistTracks);
                SyncDisplayedLibraryTracks(reset: false);
                NotifyLibraryViewChanged();
            }
            finally
            {
                if (gen == _libraryPageGen) IsLoadingMoreLibrary = false;
            }
            return;
        }

        if (ActivePlaylist is null && _cloudLibraries.Values.Any(c => SelectedSource(c.SourceId) && c.HasMore))
        {
            var gen = _libraryPageGen;
            IsLoadingMoreLibrary = true;
            try
            {
                await LoadMoreCloudLikedSongsAsync();
                if (gen != _libraryPageGen || ActivePlaylist is not null) return;
                SyncDisplayedLibraryTracks(reset: false);
            }
            finally
            {
                if (gen == _libraryPageGen) IsLoadingMoreLibrary = false;
            }
        }
    }

    public Task LoadMoreAlbumTracksAsync()
    {
        if (IsLoadingMoreAlbum || !HasMoreAlbumTracks) return Task.CompletedTask;
        IsLoadingMoreAlbum = true;
        try
        {
            _albumVisibleLimit += ListPageStep;
            SyncDisplayedAlbumTracks(reset: false);
        }
        finally
        {
            IsLoadingMoreAlbum = false;
        }
        return Task.CompletedTask;
    }

    private void ClearCollectionRemotePaging()
    {
        _collectionPageGen++;
        _collectionRemoteKind = string.Empty;
        _collectionRemoteSourceId = string.Empty;
        _collectionRemoteEntityId = string.Empty;
        _collectionRemoteEntityName = string.Empty;
        _collectionRemoteTotal = 0;
        _collectionRemoteNextOffset = 0;
        _collectionRemoteHasMore = false;
        IsLoadingCollectionInitial = false;
        IsLoadingMoreCollection = false;
    }

    private void ConfigureArtistCollectionPaging(string remoteKind, ArtistItem? artist, int loadedCount, int totalCount)
    {
        ClearCollectionRemotePaging();
        if (artist is null || string.IsNullOrWhiteSpace(artist.SourceId) || string.IsNullOrWhiteSpace(artist.Name))
            return;
        _collectionRemoteKind = remoteKind;
        _collectionRemoteSourceId = artist.SourceId;
        _collectionRemoteEntityId = artist.Id;
        _collectionRemoteEntityName = artist.Name;
        _collectionRemoteTotal = Math.Max(totalCount, loadedCount);
        _collectionRemoteNextOffset = loadedCount;
        _collectionRemoteHasMore = totalCount > loadedCount;
        NotifyCollectionPaginationState();
    }

    public async Task LoadMoreCollectionItemsAsync()
    {
        if (IsLoadingMoreCollection || IsLoadingCollectionInitial || !HasMoreCollectionItems) return;
        if (_activeCollectionKind == "tracks")
        {
            _collectionVisibleLimit += ListPageStep;
            SyncDisplayedCollectionItems(reset: false);
            if (CollectionTracks.Count - DisplayedCollectionTracks.Count >= 20 || !_collectionRemoteHasMore) return;
            var gen = _collectionPageGen;
            IsLoadingMoreCollection = true;
            try
            {
                var page = await _bridge.FetchDetailPageSongsAsync(
                    _collectionRemoteSourceId, _collectionRemoteKind,
                    _collectionRemoteEntityId, _collectionRemoteEntityName, null,
                    _collectionRemoteNextOffset, ListPageStep);
                if (gen != _collectionPageGen || page is null) return;
                _collectionRemoteNextOffset = page.NextOffset;
                _collectionRemoteTotal = Math.Max(_collectionRemoteTotal, page.Total);
                _collectionRemoteHasMore = page.HasMore;
                AppendUniqueSongs(CollectionTracks, page.Items);
                SyncTrackListPlayingStates(CollectionTracks);
                ActiveCollectionSubtitle = $"共 {Math.Max(_collectionRemoteTotal, CollectionTracks.Count)} 首热门作品 · 已加载 {CollectionTracks.Count} 首";
                SyncDisplayedCollectionItems(reset: false);
            }
            finally
            {
                if (gen == _collectionPageGen) IsLoadingMoreCollection = false;
            }
        }
        else if (_activeCollectionKind == "albums")
        {
            _collectionVisibleLimit += AlbumGridPageStep;
            SyncDisplayedCollectionItems(reset: false);
            if (CollectionAlbums.Count - DisplayedCollectionAlbums.Count >= 12 || !_collectionRemoteHasMore) return;
            var gen = _collectionPageGen;
            IsLoadingMoreCollection = true;
            try
            {
                var page = await _bridge.FetchDetailPageAlbumsAsync(
                    _collectionRemoteSourceId, _collectionRemoteEntityId, _collectionRemoteEntityName,
                    _collectionRemoteNextOffset, AlbumGridPageStep);
                if (gen != _collectionPageGen || page is null) return;
                _collectionRemoteNextOffset = page.NextOffset;
                _collectionRemoteTotal = Math.Max(_collectionRemoteTotal, page.Total);
                _collectionRemoteHasMore = page.HasMore;
                AppendUniqueAlbums(CollectionAlbums, page.Items);
                ActiveCollectionSubtitle = $"共 {Math.Max(_collectionRemoteTotal, CollectionAlbums.Count)} 张发行专辑 · 已加载 {CollectionAlbums.Count} 张";
                SyncDisplayedCollectionItems(reset: false);
            }
            finally
            {
                if (gen == _collectionPageGen) IsLoadingMoreCollection = false;
            }
        }
    }

    /// 先以已加载曲目零等待起播，再在后台静默补全剩余分页到播放队列末尾。
    public async Task PlayAllLibraryTracksAsync(int startIndex = 0)
    {
        var source = (ActivePlaylist is null ? LikedSongs : ActivePlaylistTracks).ToList();
        if (source.Count == 0) return;
        CancelQueueHydration();
        await PlaySongsAsync(source, Math.Clamp(startIndex, 0, source.Count - 1));
        if (ActivePlaylist is { IsCloud: true } playlist && _activePlaylistHasMore)
        {
            var cts = _queueHydrateCts = new CancellationTokenSource();
            var nextOff = _activePlaylistNextOffset;
            _ = HydratePlaylistQueueAsync(playlist, nextOff, cts.Token);
        }
        else if (ActivePlaylist is null && _cloudLibraries.Values.Any(c => SelectedSource(c.SourceId) && c.HasMore))
        {
            var cts = _queueHydrateCts = new CancellationTokenSource();
            _ = HydrateLikedQueueAsync(cts.Token);
        }
    }

    public async Task PlayAllCollectionTracksAsync(int startIndex = 0)
    {
        var source = CollectionTracks.ToList();
        if (source.Count == 0) return;
        CancelQueueHydration();
        await PlaySongsAsync(source, Math.Clamp(startIndex, 0, source.Count - 1));
        if (_collectionRemoteKind == "artist_songs" && _collectionRemoteHasMore)
        {
            var cts = _queueHydrateCts = new CancellationTokenSource();
            var (srcId, eid, ename, nextOff) = (_collectionRemoteSourceId, _collectionRemoteEntityId, _collectionRemoteEntityName, _collectionRemoteNextOffset);
            _ = HydrateArtistSongsQueueAsync(srcId, eid, ename, nextOff, cts.Token);
        }
    }

    private void CancelQueueHydration()
    {
        var old = _queueHydrateCts;
        _queueHydrateCts = null;
        old?.Cancel();
        old?.Dispose();
    }

    private async Task HydratePlaylistQueueAsync(UserPlaylistItem playlist, int offset, CancellationToken ct)
    {
        var targetQueue = PlayQueue;
        var nextOff = offset;
        for (var i = 0; i < 30 && !ct.IsCancellationRequested; i++)
        {
            var page = await _bridge.FetchDetailPageSongsAsync(playlist.SourceId, "playlist", playlist.Id, playlist.Name, null, nextOff, 100, ct: ct);
            if (ct.IsCancellationRequested || !ReferenceEquals(PlayQueue, targetQueue) || page is null || page.Items.Count == 0) break;
            AppendUniqueSongs(targetQueue, page.Items);
            nextOff = page.NextOffset;
            if (!page.HasMore) break;
        }
    }

    private async Task HydrateLikedQueueAsync(CancellationToken ct)
    {
        var targetQueue = PlayQueue;
        for (var i = 0; i < 30 && !ct.IsCancellationRequested; i++)
        {
            var added = await LoadMoreCloudLikedSongsAsync(ct);
            if (ct.IsCancellationRequested || !ReferenceEquals(PlayQueue, targetQueue) || added.Count == 0) break;
            AppendUniqueSongs(targetQueue, added);
        }
    }

    private async Task HydrateArtistSongsQueueAsync(string srcId, string artistId, string artistName, int offset, CancellationToken ct)
    {
        var targetQueue = PlayQueue;
        var nextOff = offset;
        for (var i = 0; i < 20 && !ct.IsCancellationRequested; i++)
        {
            var page = await _bridge.FetchDetailPageSongsAsync(srcId, "artist_songs", artistId, artistName, null, nextOff, 100, ct: ct);
            if (ct.IsCancellationRequested || !ReferenceEquals(PlayQueue, targetQueue) || page is null || page.Items.Count == 0) break;
            AppendUniqueSongs(targetQueue, page.Items);
            nextOff = page.NextOffset;
            if (!page.HasMore) break;
        }
    }

    private static void AppendUniqueSongs(IList<SongItem> target, IEnumerable<SongItem> incoming)
    {
        var existing = target.Select(s => s.SongKey).ToHashSet(StringComparer.OrdinalIgnoreCase);
        foreach (var item in incoming)
        {
            if (existing.Add(item.SongKey)) target.Add(item);
        }
    }

    private static void AppendUniqueAlbums(IList<AlbumItem> target, IEnumerable<AlbumItem> incoming)
    {
        var existing = target.Select(a => $"{a.SourceId}:{a.Id}:{a.Name}").ToHashSet(StringComparer.OrdinalIgnoreCase);
        foreach (var item in incoming)
        {
            if (existing.Add($"{item.SourceId}:{item.Id}:{item.Name}")) target.Add(item);
        }
    }

    private void NotifyLibraryPaginationState()
    {
        OnPropertyChanged(nameof(HasMoreLibraryTracks));
        OnPropertyChanged(nameof(LibraryLoadMoreLoadingVisibility));
        OnPropertyChanged(nameof(LibraryLoadMoreButtonVisibility));
        OnPropertyChanged(nameof(LibraryAllLoadedVisibility));
        OnPropertyChanged(nameof(LibraryFooterSummary));
        OnPropertyChanged(nameof(LikedCountLabel));
        OnPropertyChanged(nameof(LikedCountBadgeText));
    }

    private void NotifyAlbumPaginationState()
    {
        OnPropertyChanged(nameof(HasMoreAlbumTracks));
        OnPropertyChanged(nameof(AlbumLoadMoreLoadingVisibility));
        OnPropertyChanged(nameof(AlbumLoadMoreButtonVisibility));
        OnPropertyChanged(nameof(HasAlbumTracksVisibility));
        OnPropertyChanged(nameof(AlbumEmptyStateVisibility));
    }

    private void NotifyCollectionPaginationState()
    {
        OnPropertyChanged(nameof(HasMoreCollectionItems));
        OnPropertyChanged(nameof(CollectionLoadingVisibility));
        OnPropertyChanged(nameof(CollectionEmptyVisibility));
        OnPropertyChanged(nameof(CollectionLoadMoreLoadingVisibility));
        OnPropertyChanged(nameof(CollectionLoadMoreButtonVisibility));
        OnPropertyChanged(nameof(CollectionAllLoadedVisibility));
        OnPropertyChanged(nameof(CollectionFooterSummary));
    }
}
