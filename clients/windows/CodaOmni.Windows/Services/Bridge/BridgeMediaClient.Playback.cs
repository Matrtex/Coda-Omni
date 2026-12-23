// Bridge 音频解析与单曲可用音质查询分部：支持严格原源播放与结构化不可播原因解析。

using System.Text.Json;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed partial class BridgeMediaClient
{
    private static List<TrackQualityOptionItem> ParseQualityArray(JsonElement parent, string propertyName)
    {
        var list = new List<TrackQualityOptionItem>();
        if (!parent.TryGetProperty(propertyName, out var arr) || arr.ValueKind != JsonValueKind.Array) return list;
        foreach (var item in arr.EnumerateArray())
        {
            if (item.ValueKind != JsonValueKind.Object) continue;
            var id = item.TryGetProperty("id", out var idEl) ? idEl.GetString() : null;
            if (string.IsNullOrWhiteSpace(id)) continue;
            list.Add(new TrackQualityOptionItem
            {
                Id = id,
                Label = item.TryGetProperty("label", out var lEl) && !string.IsNullOrWhiteSpace(lEl.GetString()) ? lEl.GetString()! : id,
                Detail = item.TryGetProperty("detail", out var dEl) ? dEl.GetString() ?? string.Empty : string.Empty,
                Badge = item.TryGetProperty("badge", out var bEl) ? bEl.GetString() ?? string.Empty : string.Empty,
                Available = !item.TryGetProperty("available", out var avEl) || avEl.ValueKind != JsonValueKind.False,
                Selectable = !item.TryGetProperty("selectable", out var selEl) || selEl.ValueKind != JsonValueKind.False,
                RequiresVip = item.TryGetProperty("requiresVip", out var vEl) && vEl.ValueKind == JsonValueKind.True,
                Reason = item.TryGetProperty("reason", out var rEl) ? rEl.GetString() ?? string.Empty : string.Empty,
            });
        }
        return list;
    }

    public async Task<TrackQualitiesPayload> FetchTrackQualitiesAsync(SongItem song, CancellationToken ct = default)
    {
        var fallback = new TrackQualitiesPayload
        {
            SourceId = song.SourceId,
            SourceName = string.IsNullOrWhiteSpace(song.SourceName) ? song.SourceId : song.SourceName,
            SupportsQualitySwitch = false,
        };
        try
        {
            using var doc = await _transport.PostJsonAsync("/api/playback/qualities", new
            {
                song = new
                {
                    id = song.Id,
                    sourceId = song.SourceId,
                    title = song.Title,
                    artists = song.ArtistText,
                    durationMs = song.DurationMs,
                    data = song.ExtraData
                }
            }, ct);
            if (doc is null) return fallback;
            var root = doc.RootElement;
            return new TrackQualitiesPayload
            {
                SourceId = root.TryGetProperty("sourceId", out var sid) ? sid.GetString() ?? song.SourceId : song.SourceId,
                SourceName = root.TryGetProperty("sourceName", out var sn) && !string.IsNullOrWhiteSpace(sn.GetString())
                    ? sn.GetString()!
                    : fallback.SourceName,
                SupportsQualitySwitch = root.TryGetProperty("supportsQualitySwitch", out var sw) && sw.ValueKind == JsonValueKind.True,
                DefaultQuality = root.TryGetProperty("defaultQuality", out var dq) && !string.IsNullOrWhiteSpace(dq.GetString())
                    ? dq.GetString()!
                    : "standard",
                Qualities = ParseQualityArray(root, "qualities"),
            };
        }
        catch (OperationCanceledException) { throw; }
        catch { return fallback; }
    }

    public async Task<AudioResolveOutcome> ResolveAudioDetailedAsync(
        SongItem song,
        string quality = "lossless",
        bool allowQualityDowngrade = true,
        CancellationToken ct = default)
    {
        var (ok, doc) = await _transport.PostJsonWithStatusAsync("/api/playback/resolve", new
        {
            song = new
            {
                id = song.Id,
                sourceId = song.SourceId,
                title = song.Title,
                artists = song.ArtistText,
                durationMs = song.DurationMs,
                data = song.ExtraData
            },
            quality,
            allowCrossSourceFallback = false,
            allowQualityDowngrade
        }, ct);
        using (doc)
        {
            var fallbackSource = string.IsNullOrWhiteSpace(song.SourceName) ? song.SourceId : song.SourceName;
            if (doc is null)
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = "network_error",
                    Message = $"{fallbackSource} 无法连接音频解析服务",
                    SourceName = fallbackSource,
                };
            }
            var root = doc.RootElement;
            var sourceName = root.TryGetProperty("sourceName", out var snEl) && !string.IsNullOrWhiteSpace(snEl.GetString())
                ? snEl.GetString()!
                : fallbackSource;
            var qualities = ParseQualityArray(root, "availableQualities");
            var status = root.TryGetProperty("status", out var stEl)
                ? stEl.GetString() ?? (ok ? "playable" : "unavailable")
                : (ok ? "playable" : "unavailable");
            var reason = root.TryGetProperty("reason", out var rsEl) ? rsEl.GetString() ?? "unavailable" : "unavailable";
            var msg = root.TryGetProperty("message", out var mEl) && !string.IsNullOrWhiteSpace(mEl.GetString())
                ? mEl.GetString()!
                : (root.TryGetProperty("error", out var eEl) && !string.IsNullOrWhiteSpace(eEl.GetString())
                    ? eEl.GetString()!
                    : $"{sourceName} 暂无法播放该曲目");

            if (!ok || !root.TryGetProperty("audio", out var audio) || audio.ValueKind != JsonValueKind.Object)
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = reason,
                    Message = msg,
                    SourceName = sourceName,
                    AvailableQualities = qualities,
                };
            }

            var proxied = audio.TryGetProperty("proxiedUrl", out var pEl) ? pEl.GetString() : null;
            var rawUrl = audio.TryGetProperty("url", out var uEl) ? uEl.GetString() : null;
            // 统一优先经本机 Rust HTTP 音频代理播放（避免 Windows 10 Win32 MediaPlayer 直连现代 HTTPS CDN 出现 0:00 卡死）
            string? url;
            if (!string.IsNullOrWhiteSpace(proxied))
            {
                url = proxied.StartsWith("http", StringComparison.OrdinalIgnoreCase)
                    ? proxied
                    : _transport.BuildUrl(proxied);
            }
            else if (!string.IsNullOrWhiteSpace(rawUrl) && rawUrl.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
            {
                url = _transport.BuildUrl($"/api/proxy/audio?url={Uri.EscapeDataString(rawUrl)}");
            }
            else
            {
                url = rawUrl;
            }
            if (string.IsNullOrWhiteSpace(url))
            {
                return new AudioResolveOutcome
                {
                    Status = "unavailable",
                    Reason = "unavailable",
                    Message = msg,
                    SourceName = sourceName,
                    AvailableQualities = qualities,
                };
            }
            var q = audio.TryGetProperty("quality", out var qEl) ? qEl.GetString() ?? quality : quality;
            double? br = audio.TryGetProperty("bitrate", out var bEl) && bEl.ValueKind == JsonValueKind.Number ? bEl.GetDouble() : null;
            var isTrial = status == "trial_only" || (audio.TryGetProperty("isTrial", out var tEl) && tEl.ValueKind == JsonValueKind.True);
            var matchedOption = qualities.FirstOrDefault(x => string.Equals(x.Id, q, StringComparison.OrdinalIgnoreCase));
            var baseLabel = matchedOption is not null
                ? (br is > 0 ? $"{matchedOption.Label} · {FormatHelpers.FormatQualityLabel(q, br).Split('·').Last().Trim()}" : matchedOption.Label)
                : FormatHelpers.FormatQualityLabel(q, br);
            var label = isTrial ? $"{sourceName} · 试听片段" : baseLabel;
            return new AudioResolveOutcome
            {
                Status = isTrial ? "trial_only" : "playable",
                Url = url,
                QualityId = q,
                QualityLabel = label,
                IsTrial = isTrial,
                Reason = isTrial ? "trial_only" : string.Empty,
                Message = isTrial ? msg : string.Empty,
                SourceName = sourceName,
                AvailableQualities = qualities,
            };
        }
    }

    public async Task<(string Url, string QualityLabel)?> ResolveAudioAsync(SongItem song, string quality = "lossless", CancellationToken ct = default)
    {
        var outcome = await ResolveAudioDetailedAsync(song, quality, allowQualityDowngrade: true, ct);
        return outcome.IsPlayable ? (outcome.Url!, outcome.QualityLabel) : null;
    }
}
