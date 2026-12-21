// Bridge HTTP 共享传输层：统一管理 BaseUrl、HttpClient、JSON 错误提取与歌曲对象反序列化。

using System.Net.Http;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed class BridgeHttpTransport
{
    private string _baseUrl;

    public HttpClient Http { get; }

    public string BaseUrl
    {
        get => _baseUrl;
        set => _baseUrl = string.IsNullOrWhiteSpace(value) ? "http://127.0.0.1:4318" : value.Trim().TrimEnd('/');
    }

    public BridgeHttpTransport(string baseUrl = "http://127.0.0.1:4318")
    {
        _baseUrl = baseUrl.TrimEnd('/');
        Http = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
    }

    public string BuildUrl(string relativePath) => $"{_baseUrl}{relativePath}";

    public async Task<bool> CheckHealthAsync()
    {
        try
        {
            using var res = await Http.GetAsync(BuildUrl("/api/health"));
            return res.IsSuccessStatusCode;
        }
        catch
        {
            return false;
        }
    }

    public async Task<JsonDocument?> GetJsonAsync(string relativePath)
    {
        using var res = await Http.GetAsync(BuildUrl(relativePath));
        if (!res.IsSuccessStatusCode) return null;
        return JsonDocument.Parse(await res.Content.ReadAsStringAsync());
    }

    public async Task<JsonDocument?> PostJsonAsync(string relativePath, object payload)
    {
        using var res = await Http.PostAsJsonAsync(BuildUrl(relativePath), payload);
        if (!res.IsSuccessStatusCode) return null;
        return JsonDocument.Parse(await res.Content.ReadAsStringAsync());
    }

    public async Task<string> PostJsonStrictAsync(string relativePath, object payload)
    {
        var json = JsonSerializer.Serialize(payload);
        using var resp = await Http.PostAsync(
            BuildUrl(relativePath),
            new StringContent(json, Encoding.UTF8, "application/json")
        );
        var text = await resp.Content.ReadAsStringAsync();
        if (!resp.IsSuccessStatusCode) throw new InvalidOperationException(ExtractError(text));
        return text;
    }

    public static string ExtractError(string raw)
    {
        try
        {
            using var doc = JsonDocument.Parse(raw);
            if (doc.RootElement.TryGetProperty("error", out var err)) return err.GetString() ?? "请求失败";
        }
        catch
        {
            // 忽略非 JSON 错误体
        }
        return string.IsNullOrWhiteSpace(raw) ? "请求失败" : raw;
    }

    public static SongItem ParseSongElement(JsonElement s, string fallbackSource)
    {
        return new SongItem
        {
            Id = s.TryGetProperty("id", out var idEl) ? idEl.GetString() ?? string.Empty : string.Empty,
            SourceId = s.TryGetProperty("sourceId", out var srcEl) ? srcEl.GetString() ?? fallbackSource : fallbackSource,
            Title = s.TryGetProperty("title", out var tEl) ? tEl.GetString() ?? string.Empty : string.Empty,
            ArtistText = ExtractArtists(s),
            DurationMs = s.TryGetProperty("durationMs", out var dur) && dur.ValueKind == JsonValueKind.Number ? dur.GetInt64() : 0,
            CoverUrl = s.TryGetProperty("coverUrl", out var cov) ? cov.GetString() : null
        };
    }

    private static string ExtractArtists(JsonElement song)
    {
        if (!song.TryGetProperty("artists", out var artists)) return "未知歌手";
        if (artists.ValueKind == JsonValueKind.String) return artists.GetString() ?? "未知歌手";
        if (artists.ValueKind == JsonValueKind.Array)
        {
            var names = new List<string>();
            foreach (var a in artists.EnumerateArray())
            {
                if (a.ValueKind == JsonValueKind.String)
                {
                    var s = a.GetString();
                    if (!string.IsNullOrWhiteSpace(s)) names.Add(s);
                }
                else if (a.TryGetProperty("name", out var n))
                {
                    var s = n.GetString();
                    if (!string.IsNullOrWhiteSpace(s)) names.Add(s);
                }
            }
            return names.Count > 0 ? string.Join(" / ", names) : "未知歌手";
        }
        return "未知歌手";
    }
}
