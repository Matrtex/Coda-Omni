// Windows 主视图模型资料库域：本地音频导入、红心收藏、云端与本地歌单、听歌报告与跨端快照。

using System.Windows;
using CodaOmni.Windows.Models;
using CodaOmni.Windows.Services;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private readonly List<UserPlaylistItem> _cloudPlaylists = new();
    private readonly List<UserPlaylistItem> _localPlaylists = new();
    private readonly HashSet<string> _collapsedPlaylistGroups = new(StringComparer.OrdinalIgnoreCase);
    private UserPlaylistItem? _activePlaylist;
    private bool _isLoadingPlaylist;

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
        ? (acc.LoggedIn
            ? (acc.HasLibrary ? $"暂无已同步的 {acc.Name} 歌单" : $"{acc.Name} 暂未支持云端歌单")
            : $"同步 {acc.Name} 歌单")
        : "同步你的云端歌单";

    public string PlaylistSyncHintDesc => SelectedPlatformAccount is { } acc
        ? (acc.LoggedIn
            ? (acc.HasLibrary
                ? $"你已登录 {acc.Name}，点击下方按钮立即拉取云端歌单；若凭据已过期可在「音乐平台」重新登录刷新"
                : $"你已登录 {acc.Name}，当前扩展未提供云端歌单同步，可点击上方 + 新建本地歌单或切回「全部」查看其他平台歌单")
            : (acc.Supported
                ? $"登录 {acc.Name} 账号，你的个人歌单与收藏将自动同步并呈现在这里"
                : $"{acc.Name} 暂不支持云端歌单同步，你仍可随时新建本地歌单或切回「全部」查看已同步歌单"))
        : "登录已下载的音乐平台账号，个人歌单与收藏将自动呈现在这里";

    public string PlaylistSyncHintButtonLabel => SelectedPlatformAccount is { } acc
        ? (acc.LoggedIn
            ? (acc.HasLibrary ? "重新同步歌单" : "管理平台")
            : (acc.Supported ? $"连接 {acc.ShortName}" : "管理账号"))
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

        RebuildGroupedUserPlaylists(isAggregate);
        if (ActivePage == "collection" && _activeCollectionKind == "grouped-playlists")
        {
            RefreshCollectionPlaylistGroups();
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

    private void RebuildGroupedUserPlaylists(bool isAggregate)
    {
        GroupedUserPlaylists.Clear();
        var buckets = new Dictionary<string, PlaylistGroupItem>(StringComparer.OrdinalIgnoreCase);
        foreach (var pl in UserPlaylists)
        {
            var key = pl.ResolvedGroupId;
            if (!buckets.TryGetValue(key, out var group))
            {
                var platformTitle = pl.PlatformShortName;
                var categoryTitle = pl.ResolvedGroupName;
                var display = !pl.IsCloud
                    ? "本地歌单"
                    : (isAggregate ? $"{platformTitle} · {categoryTitle}" : categoryTitle);
                var sourceKey = pl.IsCloud ? pl.SourceId : "local";
                var iconUrl = pl.IsCloud
                    ? PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, pl.SourceId, StringComparison.OrdinalIgnoreCase))?.IconUrl
                    : null;
                group = new PlaylistGroupItem
                {
                    GroupKey = key,
                    SourceId = sourceKey,
                    IconUrl = iconUrl,
                    PlatformTitle = platformTitle,
                    CategoryTitle = categoryTitle,
                    DisplayTitle = display,
                    SortOrder = ResolvePlatformSortRank(sourceKey) * 100 + pl.ResolvedGroupOrder,
                    IsExpanded = !_collapsedPlaylistGroups.Contains(key),
                };
                buckets[key] = group;
            }
            group.Playlists.Add(pl);
        }

        foreach (var group in buckets.Values.OrderBy(g => g.SortOrder).ThenBy(g => g.DisplayTitle, StringComparer.Ordinal))
        {
            GroupedUserPlaylists.Add(group);
        }
    }

    public void TogglePlaylistGroupExpanded(PlaylistGroupItem group)
    {
        group.IsExpanded = !group.IsExpanded;
        if (group.IsExpanded) _collapsedPlaylistGroups.Remove(group.GroupKey);
        else _collapsedPlaylistGroups.Add(group.GroupKey);
    }

    private int ResolvePlatformSortRank(string sourceId)
    {
        if (string.Equals(sourceId, "local", StringComparison.OrdinalIgnoreCase)) return 999;
        var matched = PlatformAccounts.FirstOrDefault(p => string.Equals(p.SourceId, sourceId, StringComparison.OrdinalIgnoreCase));
        return matched is not null ? matched.Order : 500;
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
        if (!SuppressSettingsSave) _library.SaveLocalPlaylists(_localPlaylists);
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
