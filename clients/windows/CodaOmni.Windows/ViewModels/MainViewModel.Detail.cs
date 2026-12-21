// Windows 主视图模型歌手与专辑详情域：支持歌手主页（头像、别名、统计、3列热门单曲与专辑）、专辑详情及返回历史栈。

using System.Windows;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.ViewModels;

public sealed partial class MainViewModel
{
    private sealed record DetailBackEntry(string Page, ArtistItem? Artist = null, AlbumItem? Album = null);

    private readonly Stack<DetailBackEntry> _detailBackStack = new();
    private readonly HashSet<string> _followedArtists = new(StringComparer.OrdinalIgnoreCase);

    private ArtistItem? _activeArtist;
    private AlbumItem? _activeAlbum;
    private string _activeCollectionTitle = string.Empty;
    private string _activeCollectionSubtitle = string.Empty;
    private string _activeCollectionKind = "tracks";
    private bool _isLoadingDetail;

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

    public Visibility CollectionPlaylistsVisibility =>
        _activeCollectionKind == "playlists" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionAlbumsVisibility =>
        _activeCollectionKind == "albums" ? Visibility.Visible : Visibility.Collapsed;
    public Visibility CollectionTracksVisibility =>
        _activeCollectionKind == "tracks" ? Visibility.Visible : Visibility.Collapsed;

    /// 从主页点击任意分区标题（我的歌单 / 推荐歌单 / 为你精选 / 为你挑选 / 热门唱片与发现）进入完整浏览视图。
    public void OpenHomeCollection(string sectionKey)
    {
        PushCurrentDetailHistory();
        CollectionPlaylists.Clear();
        CollectionAlbums.Clear();
        CollectionTracks.Clear();

        switch (sectionKey)
        {
            case "my-playlists":
                _activeCollectionKind = "playlists";
                ActiveCollectionTitle = "我的歌单";
                foreach (var pl in UserPlaylists) CollectionPlaylists.Add(pl);
                ActiveCollectionSubtitle = $"共 {CollectionPlaylists.Count} 个个人与收藏歌单";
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
            case "search-albums":
                _activeCollectionKind = "albums";
                ActiveCollectionTitle = string.IsNullOrWhiteSpace(SearchKeyword) ? "搜索专辑" : $"「{SearchKeyword}」相关专辑";
                foreach (var al in SearchAlbums) CollectionAlbums.Add(al);
                ActiveCollectionSubtitle = $"共 {CollectionAlbums.Count} 张相关专辑";
                break;
            case "search-songs":
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = string.IsNullOrWhiteSpace(SearchKeyword) ? "搜索单曲" : $"「{SearchKeyword}」全部单曲";
                foreach (var t in SearchResults) CollectionTracks.Add(t);
                ActiveCollectionSubtitle = $"共 {CollectionTracks.Count} 首搜索结果曲目";
                break;
            default:
                _activeCollectionKind = "tracks";
                ActiveCollectionTitle = "为你挑选";
                var pool = RecommendTracks.Count > 0 ? RecommendTracks : LocalTracks;
                foreach (var t in pool) CollectionTracks.Add(t);
                ActiveCollectionSubtitle = $"共 {CollectionTracks.Count} 首为你挑选的曲目";
                break;
        }

        OnPropertyChanged(nameof(CollectionPlaylistsVisibility));
        OnPropertyChanged(nameof(CollectionAlbumsVisibility));
        OnPropertyChanged(nameof(CollectionTracksVisibility));
        ActivePage = "collection";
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
            SourceId = string.IsNullOrWhiteSpace(sourceId) ? "netease" : sourceId,
            Name = artistName,
        };
        ActiveArtist = placeholder;
        ArtistHotSongs.Clear();
        ArtistAlbums.Clear();
        ActivePage = "artist";
        NotifyArtistDetailChanged();

        IsLoadingDetail = true;
        try
        {
            var res = await _bridge.FetchArtistDetailAsync(placeholder.SourceId, placeholder.Id, artistName);
            if (res.HasValue)
            {
                ActiveArtist = res.Value.Artist;
                ArtistHotSongs.Clear();
                foreach (var s in res.Value.HotSongs.Take(21)) ArtistHotSongs.Add(s);
                ArtistAlbums.Clear();
                foreach (var al in res.Value.Albums.Take(20)) ArtistAlbums.Add(al);
            }
        }
        finally
        {
            IsLoadingDetail = false;
            NotifyArtistDetailChanged();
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
            SourceId = string.IsNullOrWhiteSpace(sourceId) ? "netease" : sourceId,
            Name = albumName,
            ArtistName = string.IsNullOrWhiteSpace(artistName) ? "未知歌手" : artistName,
        };
        ActiveAlbum = placeholder;
        AlbumTracks.Clear();
        ActivePage = "album";
        NotifyAlbumDetailChanged();

        IsLoadingDetail = true;
        try
        {
            var res = await _bridge.FetchAlbumDetailAsync(placeholder.SourceId, placeholder.Id, albumName, artistName);
            if (res.HasValue)
            {
                ActiveAlbum = res.Value.Album;
                AlbumTracks.Clear();
                foreach (var t in res.Value.Tracks) AlbumTracks.Add(t);
            }
        }
        finally
        {
            IsLoadingDetail = false;
            NotifyAlbumDetailChanged();
        }
    }

    public Task OpenArtistFromSongAsync(SongItem song) =>
        OpenArtistDetailAsync(song.SourceId, song.ArtistId, song.PrimaryArtistName);

    public Task OpenAlbumFromSongAsync(SongItem song) =>
        OpenAlbumDetailAsync(song.SourceId, song.AlbumId, song.AlbumName, song.PrimaryArtistName);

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
        OnPropertyChanged(nameof(IsActiveArtistFollowed));
        OnPropertyChanged(nameof(FollowArtistGlyph));
    }

    private void NotifyAlbumDetailChanged()
    {
        OnPropertyChanged(nameof(HasAlbumDescVisibility));
    }
}
