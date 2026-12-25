// Windows 端 Bridge 客户端统一门面：组合传输、媒体、插件与账号子客户端，保持单一入口与测试兼容。

using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeClient
{
    public BridgeHttpTransport Transport { get; }
    public BridgeMediaClient Media { get; }
    public BridgePluginClient Plugins { get; }
    public BridgeAuthClient Auth { get; }
    public BridgeUpdateClient Update { get; }
    public BridgeNetworkClient Network { get; }

    public string BaseUrl
    {
        get => Transport.BaseUrl;
        set => Transport.BaseUrl = value;
    }

    public BridgeClient(string baseUrl = "http://127.0.0.1:4318")
    {
        Transport = new BridgeHttpTransport(baseUrl);
        Media = new BridgeMediaClient(Transport);
        Plugins = new BridgePluginClient(Transport);
        Auth = new BridgeAuthClient(Transport);
        Update = new BridgeUpdateClient(Transport);
        Network = new BridgeNetworkClient(Transport);
    }

    public Task<bool> CheckHealthAsync() => Transport.CheckHealthAsync();
    public Task<List<PluginSummary>> ListPluginsAsync() => Plugins.ListPluginsAsync();
    public Task<bool> InstallPluginZipAsync(string filePath) => Plugins.InstallPluginZipAsync(filePath);
    public Task<bool> UninstallPluginAsync(string pluginId) => Plugins.UninstallPluginAsync(pluginId);
    public Task<bool> SetPluginModeAsync(string pluginId, string mode) => Plugins.SetPluginModeAsync(pluginId, mode);
    public Task<bool> InstallLxScriptAsync(string code, string filename = "custom-lx.js") => Plugins.InstallLxScriptAsync(code, filename);
    public Task<List<SongItem>> FetchRecommendAsync(string? pluginId = null) => Media.FetchRecommendAsync(pluginId);
    public Task<(List<SongItem> Tracks, List<UserPlaylistItem> Playlists, List<AlbumItem> Albums)> FetchRecommendBundleAsync(string? pluginId = null) => Media.FetchRecommendBundleAsync(pluginId);
    public Task<List<string>> FetchHotSearchKeywordsAsync(string? sourceId = null) => Media.FetchHotSearchKeywordsAsync(sourceId);
    public Task<List<SongItem>> AggregateSearchSongsAsync(string keyword, string? sourceId = null) => Media.AggregateSearchSongsAsync(keyword, sourceId);
    public Task<List<ArtistItem>> AggregateSearchArtistsAsync(string keyword, string? sourceId = null) => Media.AggregateSearchArtistsAsync(keyword, sourceId);
    public Task<List<AlbumItem>> AggregateSearchAlbumsAsync(string keyword, string? sourceId = null) => Media.AggregateSearchAlbumsAsync(keyword, sourceId);
    public Task<bool> StreamAggregateSearchBundleAsync(
        string keyword,
        string? sourceId,
        Action<string, List<SongItem>, List<ArtistItem>, List<AlbumItem>> onSourceBucket,
        CancellationToken ct = default) => Media.StreamAggregateSearchBundleAsync(keyword, sourceId, onSourceBucket, ct);
    public Task<(ArtistItem Artist, List<SongItem> HotSongs, List<AlbumItem> Albums)?> FetchArtistDetailAsync(string sourceId, string artistId, string? fallbackName = null) => Media.FetchArtistDetailAsync(sourceId, artistId, fallbackName);
    public Task<(AlbumItem Album, List<SongItem> Tracks)?> FetchAlbumDetailAsync(string sourceId, string albumId, string? fallbackName = null, string? fallbackArtist = null) => Media.FetchAlbumDetailAsync(sourceId, albumId, fallbackName, fallbackArtist);
    public Task<PagedSongsPayload?> FetchDetailPageSongsAsync(string sourceId, string kind, string id, string? name = null, string? artist = null, int offset = 0, int limit = 50, bool refresh = false, CancellationToken ct = default) => Media.FetchDetailPageSongsAsync(sourceId, kind, id, name, artist, offset, limit, refresh, ct);
    public Task<PagedAlbumsPayload?> FetchDetailPageAlbumsAsync(string sourceId, string artistId, string? artistName = null, int offset = 0, int limit = 30, bool refresh = false, CancellationToken ct = default) => Media.FetchDetailPageAlbumsAsync(sourceId, artistId, artistName, offset, limit, refresh, ct);
    public Task<(string Url, string QualityLabel)?> ResolveAudioAsync(SongItem song, string quality = "lossless") => Media.ResolveAudioAsync(song, quality);
    public Task<AudioResolveOutcome> ResolveAudioDetailedAsync(SongItem song, string quality = "lossless", bool allowQualityDowngrade = true, CancellationToken ct = default) => Media.ResolveAudioDetailedAsync(song, quality, allowQualityDowngrade, ct);
    public Task<TrackQualitiesPayload> FetchTrackQualitiesAsync(SongItem song, CancellationToken ct = default) => Media.FetchTrackQualitiesAsync(song, ct);
    public Task<(string? Lrc, string? Translation, string? Romanization)> ResolveLyricsAsync(SongItem song) => Media.ResolveLyricsAsync(song);
    public Task<List<CommentItem>> FetchCommentsAsync(SongItem song, string sort = "hot") => Media.FetchCommentsAsync(song, sort);
    public Task<(List<CommentItem> Items, long Total)> FetchCommentsWithTotalAsync(SongItem song, string sort = "hot") => Media.FetchCommentsWithTotalAsync(song, sort);
    public Task<bool> PushSyncSnapshotAsync(IEnumerable<SongItem> likedSongs) => Media.PushSyncSnapshotAsync(likedSongs);
    public Task<List<SongItem>> PullSyncLikedSongsAsync() => Media.PullSyncLikedSongsAsync();
}
