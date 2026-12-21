// Windows 端 Bridge 客户端统一门面：组合传输、媒体、插件与账号子客户端，保持单一入口与测试兼容。

using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeClient
{
    public BridgeHttpTransport Transport { get; }
    public BridgeMediaClient Media { get; }
    public BridgePluginClient Plugins { get; }
    public BridgeAuthClient Auth { get; }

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
    }

    public Task<bool> CheckHealthAsync() => Transport.CheckHealthAsync();
    public Task<List<PluginSummary>> ListPluginsAsync() => Plugins.ListPluginsAsync();
    public Task<bool> InstallPluginZipAsync(string filePath) => Plugins.InstallPluginZipAsync(filePath);
    public Task<bool> SetPluginModeAsync(string pluginId, string mode) => Plugins.SetPluginModeAsync(pluginId, mode);
    public Task<bool> InstallLxScriptAsync(string code, string filename = "custom-lx.js") => Plugins.InstallLxScriptAsync(code, filename);
    public Task<List<SongItem>> FetchRecommendAsync(string? pluginId = null) => Media.FetchRecommendAsync(pluginId);
    public Task<List<SongItem>> AggregateSearchSongsAsync(string keyword) => Media.AggregateSearchSongsAsync(keyword);
    public Task<(string Url, string QualityLabel)?> ResolveAudioAsync(SongItem song, string quality = "lossless") => Media.ResolveAudioAsync(song, quality);
    public Task<(string? Lrc, string? Translation, string? Romanization)> ResolveLyricsAsync(SongItem song) => Media.ResolveLyricsAsync(song);
    public Task<List<CommentItem>> FetchCommentsAsync(SongItem song) => Media.FetchCommentsAsync(song);
    public Task<bool> PushSyncSnapshotAsync(IEnumerable<SongItem> likedSongs) => Media.PushSyncSnapshotAsync(likedSongs);
    public Task<List<SongItem>> PullSyncLikedSongsAsync() => Media.PullSyncLikedSongsAsync();
}
