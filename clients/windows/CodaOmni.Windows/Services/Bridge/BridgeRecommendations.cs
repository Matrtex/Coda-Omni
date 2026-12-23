// Windows 推荐接口按平台读取 NDJSON，旧桥接服务沿用一次性返回的推荐协议。

using System.IO;
using System.Net;
using System.Net.Http;
using System.Runtime.CompilerServices;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed record RecommendationShelf(
    List<SongItem> Tracks,
    List<UserPlaylistItem> Playlists,
    List<AlbumItem> Albums,
    string? SourceId = null,
    bool Failed = false);

public sealed partial class BridgeMediaClient
{
    public async Task<(List<SongItem> Tracks, List<UserPlaylistItem> Playlists, List<AlbumItem> Albums)> FetchRecommendBundleAsync(
        string? pluginId = null)
    {
        var result = await FetchLegacyShelfAsync(pluginId, CancellationToken.None);
        return (result.Tracks, result.Playlists, result.Albums);
    }

    private async Task<RecommendationShelf> FetchLegacyShelfAsync(string? pluginId, CancellationToken ct)
    {
        var path = string.IsNullOrWhiteSpace(pluginId)
            ? "/api/recommend"
            : $"/api/recommend?pluginId={Uri.EscapeDataString(pluginId)}";
        using var response = await _transport.Http.GetAsync(_transport.BuildUrl(path), ct);
        if (!response.IsSuccessStatusCode) return new([], [], [], Failed: true);
        return ReadShelf(await response.Content.ReadAsStringAsync(ct));
    }

    public async IAsyncEnumerable<RecommendationShelf> StreamRecommendationsAsync(
        string? pluginId,
        [EnumeratorCancellation] CancellationToken ct = default)
    {
        var query = string.IsNullOrWhiteSpace(pluginId) ? "" : $"?pluginId={Uri.EscapeDataString(pluginId)}";
        using var response = await _transport.Http.GetAsync(
            _transport.BuildUrl("/api/recommend/stream" + query), HttpCompletionOption.ResponseHeadersRead, ct);
        if (response.StatusCode is HttpStatusCode.NotFound or HttpStatusCode.MethodNotAllowed)
        {
            yield return await FetchLegacyShelfAsync(pluginId, ct);
            yield break;
        }
        response.EnsureSuccessStatusCode();
        await using var stream = await response.Content.ReadAsStreamAsync(ct);
        using var reader = new StreamReader(stream);
        while (await reader.ReadLineAsync(ct) is { } line)
        {
            if (string.IsNullOrWhiteSpace(line)) continue;
            yield return ReadShelf(line);
        }
    }

    private static RecommendationShelf ReadShelf(string json)
    {
        string? source = null;
        try
        {
            using var doc = JsonDocument.Parse(json);
            var root = doc.RootElement;
            source = root.TryGetProperty("sourceId", out var sourceEl) ? sourceEl.GetString() : null;
            return ParseShelf(root, source);
        }
        catch (Exception ex) when (ex is JsonException or InvalidOperationException or FormatException)
        {
            // 整条流只有异常行时，不能把它当成平台主动清空了推荐。
            return new([], [], [], source, Failed: true);
        }
    }

    private static RecommendationShelf ParseShelf(JsonElement root, string? source)
    {
        if (root.TryGetProperty("failed", out var failed) && failed.ValueKind == JsonValueKind.True)
            return new([], [], [], source, Failed: true);
        if (!root.EnumerateObject().Any(p => (p.Name is "tracks" or "playlists" or "albums")
            && p.Value.ValueKind == JsonValueKind.Array))
            return new([], [], [], source, Failed: true);
        var tracks = new List<SongItem>();
        var playlists = new List<UserPlaylistItem>();
        var albums = new List<AlbumItem>();

        if (root.TryGetProperty("tracks", out var arr) && arr.ValueKind == JsonValueKind.Array)
        {
            foreach (var s in arr.EnumerateArray())
            {
                tracks.Add(BridgeHttpTransport.ParseSongElement(s, source ?? "plugin"));
            }
        }

        if (root.TryGetProperty("playlists", out var plArr) && plArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var p in plArr.EnumerateArray())
            {
                var id = p.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty;
                var name = p.TryGetProperty("name", out var nEl) ? nEl.GetString()
                    : (p.TryGetProperty("title", out var tEl) ? tEl.GetString() : string.Empty);
                if (string.IsNullOrWhiteSpace(id) || string.IsNullOrWhiteSpace(name)) continue;
                var srcId = p.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() : null;
                var srcName = p.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? srcId : srcId;
                var cover = p.TryGetProperty("coverUrl", out var cEl) ? cEl.GetString() : null;
                var copywriter = p.TryGetProperty("copywriter", out var cwEl) ? cwEl.GetString() ?? string.Empty : string.Empty;
                var playCount = p.TryGetProperty("playCount", out var pcEl) && pcEl.ValueKind == JsonValueKind.Number
                    ? (long)pcEl.GetDouble()
                    : 0;
                var trackCount = p.TryGetProperty("trackCount", out var tcEl) && tcEl.ValueKind == JsonValueKind.Number
                    ? tcEl.GetInt32()
                    : 0;
                var personalized = p.TryGetProperty("isPersonalized", out var ipEl) && ipEl.ValueKind == JsonValueKind.True;
                playlists.Add(new UserPlaylistItem
                {
                    Id = id,
                    SourceId = srcId ?? source ?? "plugin",
                    SourceName = srcName ?? source ?? "plugin",
                    Name = name,
                    CoverUrl = string.IsNullOrWhiteSpace(cover) ? null : cover,
                    Copywriter = copywriter,
                    PlayCount = playCount,
                    TrackCount = trackCount,
                    IsCloud = true,
                    IsPersonalized = personalized,
                });
            }
        }

        if (root.TryGetProperty("albums", out var alArr) && alArr.ValueKind == JsonValueKind.Array)
        {
            foreach (var a in alArr.EnumerateArray())
            {
                var id = a.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty;
                var name = a.TryGetProperty("name", out var nEl) ? nEl.GetString() ?? string.Empty : string.Empty;
                if (string.IsNullOrWhiteSpace(id) || string.IsNullOrWhiteSpace(name)) continue;
                var srcId = a.TryGetProperty("sourceId", out var sEl) ? sEl.GetString() : null;
                var srcName = a.TryGetProperty("sourceName", out var snEl) ? snEl.GetString() ?? srcId : srcId;
                albums.Add(new AlbumItem
                {
                    Id = id,
                    SourceId = srcId ?? source ?? "plugin",
                    SourceName = srcName ?? source ?? "plugin",
                    Name = name,
                    ArtistId = a.TryGetProperty("artistId", out var aidEl) ? aidEl.GetString() : null,
                    ArtistName = a.TryGetProperty("artistName", out var anEl) ? anEl.GetString() ?? "未知歌手" : "未知歌手",
                    CoverUrl = a.TryGetProperty("coverUrl", out var cEl) ? cEl.GetString() : null,
                    PublishDate = a.TryGetProperty("publishDate", out var pdEl) ? pdEl.GetString() ?? string.Empty : string.Empty,
                    TrackCount = a.TryGetProperty("trackCount", out var tcEl) && tcEl.ValueKind == JsonValueKind.Number ? tcEl.GetInt32() : 0,
                });
            }
        }

        return new(tracks, playlists, albums, source);
    }

}
