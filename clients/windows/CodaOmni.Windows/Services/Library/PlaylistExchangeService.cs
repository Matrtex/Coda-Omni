// 全端统一版本化歌单 JSON（v1）编解码、旧格式兼容、冲突合并与坏文件/敏感信息保护服务。

using System.IO;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using CodaOmni.Windows.Models;

namespace CodaOmni.Windows.Services;

public sealed record PlaylistImportResult(
    List<UserPlaylistItem> Playlists,
    int AddedPlaylists,
    int MergedPlaylists,
    int AddedSongs
);

public static class PlaylistExchangeService
{
    public const string SchemaId = "coda-omni.playlist-exchange";
    public const int SchemaVersion = 1;
    public const int MaxBytes = 16 * 1024 * 1024;
    public const int MaxDepth = 64;

    private static readonly HashSet<string> SensitiveKeys = new(StringComparer.OrdinalIgnoreCase)
    {
        "cookie", "cookies", "setcookie", "authorization", "auth", "bearer", "credential",
        "credentials", "password", "passwd", "secret", "session", "sessionid", "headers",
        "ticket", "token", "accesstoken", "refreshtoken", "authtoken", "csrftoken", "apikey",
        "privatekey", "proxypassword", "proxyusername", "url", "audiourl", "streamurl",
        "playurl", "proxiedurl", "audio", "audiodata", "audiobase64", "blob", "bytes",
        "encryption", "localpath", "localuri", "locallrcpath", "filepath", "path"
    };

    private static string NormalizeKey(string key) =>
        new(key.Where(char.IsLetterOrDigit).Select(char.ToLowerInvariant).ToArray());

    private static bool IsSensitiveKey(string key)
    {
        var norm = NormalizeKey(key);
        return SensitiveKeys.Contains(norm)
            || norm.EndsWith("cookie", StringComparison.Ordinal)
            || norm.EndsWith("cookies", StringComparison.Ordinal)
            || norm.EndsWith("password", StringComparison.Ordinal)
            || norm.EndsWith("secret", StringComparison.Ordinal)
            || norm.EndsWith("accesstoken", StringComparison.Ordinal)
            || norm.EndsWith("refreshtoken", StringComparison.Ordinal);
    }

    private static bool IsSensitiveValue(string value)
    {
        var lower = value.ToLowerInvariant();
        return lower.Contains("bearer ", StringComparison.Ordinal)
            || lower.Contains("ticket=", StringComparison.Ordinal)
            || lower.Contains("cookie=", StringComparison.Ordinal)
            || lower.Contains("access_token=", StringComparison.Ordinal)
            || lower.Contains("authorization=", StringComparison.Ordinal)
            || lower.StartsWith("data:audio/", StringComparison.Ordinal)
            || lower.StartsWith("file://", StringComparison.Ordinal)
            || lower.StartsWith("content://", StringComparison.Ordinal);
    }

    private static string CleanText(string? raw, int maxChars)
    {
        if (string.IsNullOrEmpty(raw)) return string.Empty;
        var sb = new StringBuilder(Math.Min(raw.Length, maxChars));
        foreach (var ch in raw)
        {
            if (sb.Length >= maxChars) break;
            if (!char.IsControl(ch)) sb.Append(ch);
        }
        return sb.ToString().Trim();
    }

    public static string? SanitizeCoverUrl(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw)) return null;
        var trimmed = raw.Trim();
        if (trimmed.Length > 2048 || trimmed.Contains('\\') || trimmed.Any(char.IsControl) || IsSensitiveValue(trimmed))
            return null;
        return trimmed.StartsWith("https://", StringComparison.OrdinalIgnoreCase)
            || trimmed.StartsWith("http://", StringComparison.OrdinalIgnoreCase)
            ? trimmed
            : null;
    }

    private static JsonNode? SanitizeNode(JsonNode? node, int depth)
    {
        if (node is null || depth > 12) return null;
        if (node is JsonValue val)
        {
            if (val.TryGetValue<string>(out var s))
                return s.Length <= 4096 && !IsSensitiveValue(s) ? JsonValue.Create(s) : null;
            return val.DeepClone();
        }
        if (node is JsonArray arr)
        {
            var next = new JsonArray();
            foreach (var item in arr)
            {
                var cleaned = SanitizeNode(item, depth + 1);
                if (cleaned is not null) next.Add(cleaned);
            }
            return next;
        }
        if (node is JsonObject obj)
        {
            var next = new JsonObject();
            foreach (var (k, v) in obj)
            {
                if (IsSensitiveKey(k)) continue;
                var cleaned = SanitizeNode(v, depth + 1);
                if (cleaned is not null) next[k] = cleaned;
            }
            return next;
        }
        return null;
    }

    private static JsonObject? SanitizeExtraData(JsonElement? element)
    {
        if (element is not { ValueKind: JsonValueKind.Object } el) return null;
        var node = JsonNode.Parse(el.GetRawText()) as JsonObject;
        if (node is null) return null;
        var cleaned = SanitizeNode(node, 0) as JsonObject;
        return cleaned is { Count: > 0 } ? cleaned : null;
    }

    private static JsonObject NormalizeKeys(JsonObject obj)
    {
        var result = new JsonObject();
        foreach (var (k, v) in obj)
        {
            if (string.IsNullOrEmpty(k)) continue;
            var camel = char.ToLowerInvariant(k[0]) + k[1..];
            if (!result.ContainsKey(camel)) result[camel] = v?.DeepClone();
        }
        return result;
    }

    private static string ReadIdentity(JsonObject obj, string key, int maxLen)
    {
        if (!obj.TryGetPropertyValue(key, out var node) || node is null)
            throw new InvalidDataException($"缺少标识字段: {key}");
        string text;
        if (node is JsonValue v && v.TryGetValue<string>(out var s))
            text = s.Trim();
        else if (node is JsonValue n && n.TryGetValue<long>(out var num))
            text = num.ToString();
        else
            throw new InvalidDataException($"非法标识字段类型: {key}");
        if (string.IsNullOrWhiteSpace(text) || text.Equals("null", StringComparison.OrdinalIgnoreCase)
            || text.Length > maxLen || text.Any(char.IsControl))
            throw new InvalidDataException($"非法标识字段值: {key}");
        return text;
    }

    private static string CheckRawLimits(string raw)
    {
        if (Encoding.UTF8.GetByteCount(raw) > MaxBytes)
            throw new InvalidDataException("歌单 JSON 文件超过 16 MB 限制");
        var stripped = raw.Length > 0 && raw[0] == '\uFEFF' ? raw[1..] : raw;
        var depth = 0;
        var quoted = false;
        var escaped = false;
        foreach (var ch in stripped)
        {
            if (escaped) { escaped = false; continue; }
            if (quoted && ch == '\\') { escaped = true; continue; }
            if (ch == '"') { quoted = !quoted; continue; }
            if (quoted) continue;
            if (ch is '{' or '[')
            {
                if (++depth > MaxDepth) throw new InvalidDataException("JSON 嵌套深度超过安全上限");
            }
            else if (ch is '}' or ']')
            {
                if (--depth < 0) throw new InvalidDataException("JSON 括号不匹配");
            }
        }
        if (depth != 0 || quoted) throw new InvalidDataException("JSON 结构不完整");
        return stripped;
    }

    private static List<SongItem> DedupeSongs(IEnumerable<SongItem> songs)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        var outList = new List<SongItem>();
        foreach (var s in songs)
        {
            if (seen.Add(s.SongKey)) outList.Add(s);
        }
        return outList;
    }

    private static JsonObject ToPortableSong(SongItem song)
    {
        var id = CleanText(song.Id, 512);
        var sourceId = CleanText(song.SourceId, 128);
        if (string.IsNullOrEmpty(sourceId)) sourceId = "local";
        var title = CleanText(song.Title, 512);
        if (string.IsNullOrEmpty(id) || string.IsNullOrEmpty(title))
            throw new InvalidDataException("导出曲目缺少 id 或 title");

        var obj = new JsonObject
        {
            ["id"] = id,
            ["sourceId"] = sourceId,
            ["title"] = title,
        };
        var artistText = CleanText(song.ArtistText, 512);
        if (!string.IsNullOrEmpty(artistText) && artistText != "未知歌手")
        {
            var parts = artistText.Split('/', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
            var artists = new JsonArray();
            for (var i = 0; i < parts.Length; i++)
            {
                var a = new JsonObject { ["name"] = parts[i] };
                if (parts.Length == 1 && !string.IsNullOrWhiteSpace(song.ArtistId))
                    a["id"] = CleanText(song.ArtistId, 256);
                artists.Add(a);
            }
            if (artists.Count > 0) obj["artists"] = artists;
            obj["artistText"] = artistText;
        }
        var albumName = CleanText(song.AlbumName, 512);
        if (!string.IsNullOrEmpty(albumName))
        {
            var albumObj = new JsonObject { ["name"] = albumName };
            if (!string.IsNullOrWhiteSpace(song.AlbumId))
                albumObj["id"] = CleanText(song.AlbumId, 256);
            obj["album"] = albumObj;
            obj["albumName"] = albumName;
        }
        if (song.DurationMs > 0) obj["durationMs"] = song.DurationMs;
        var cover = SanitizeCoverUrl(song.CoverUrl);
        if (cover is not null) obj["coverUrl"] = cover;
        obj["kind"] = string.Equals(sourceId, "local", StringComparison.OrdinalIgnoreCase) ? "local" : "song";
        var extra = SanitizeExtraData(song.ExtraData);
        if (extra is not null) obj["data"] = extra;
        return obj;
    }

    private static JsonObject ToPortablePlaylist(UserPlaylistItem pl, long nowMs)
    {
        var title = CleanText(pl.Name, 100);
        if (string.IsNullOrEmpty(title)) throw new InvalidDataException("歌单标题不能为空");
        var id = CleanText(pl.Id, 256);
        if (string.IsNullOrEmpty(id)) id = $"wpf-pl-{Guid.NewGuid():N}";
        var songsArr = new JsonArray();
        foreach (var song in DedupeSongs(pl.Songs)) songsArr.Add(ToPortableSong(song));
        var obj = new JsonObject
        {
            ["id"] = id,
            ["title"] = title,
            ["createdAt"] = nowMs,
            ["updatedAt"] = nowMs,
            ["songs"] = songsArr,
        };
        var desc = CleanText(pl.Copywriter, 2000);
        if (!string.IsNullOrEmpty(desc)) obj["description"] = desc;
        var cover = SanitizeCoverUrl(pl.CoverUrl);
        if (cover is not null) obj["coverUrl"] = cover;
        return obj;
    }

    public static string EncodeSingle(UserPlaylistItem playlist, long? nowMs = null)
    {
        var ts = nowMs ?? DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var root = new JsonObject
        {
            ["schema"] = SchemaId,
            ["schemaVersion"] = SchemaVersion,
            ["kind"] = "playlist",
            ["exportedAt"] = ts,
            ["playlists"] = new JsonArray(ToPortablePlaylist(playlist, ts)),
        };
        return root.ToJsonString(new JsonSerializerOptions { WriteIndented = true });
    }

    public static string EncodeAll(IEnumerable<UserPlaylistItem> playlists, long? nowMs = null)
    {
        var ts = nowMs ?? DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var arr = new JsonArray();
        foreach (var pl in playlists.Where(p => !p.IsCloud)) arr.Add(ToPortablePlaylist(pl, ts));
        var root = new JsonObject
        {
            ["schema"] = SchemaId,
            ["schemaVersion"] = SchemaVersion,
            ["kind"] = "playlists",
            ["exportedAt"] = ts,
            ["playlists"] = arr,
        };
        return root.ToJsonString(new JsonSerializerOptions { WriteIndented = true });
    }

    private static SongItem ParseSong(JsonNode? raw)
    {
        if (raw is not JsonObject map) throw new InvalidDataException("曲目条目必须为对象");
        var obj = NormalizeKeys(map);
        var sourceId = ReadIdentity(obj, "sourceId", 128);
        var id = ReadIdentity(obj, "id", 512);
        if (obj["title"] is not JsonValue tv || !tv.TryGetValue<string>(out var rawTitle))
            throw new InvalidDataException("曲目缺少标题");
        var title = CleanText(rawTitle, 512);
        if (string.IsNullOrEmpty(title)) throw new InvalidDataException("曲目标题不能为空");

        string? artistId = obj["artistId"] is JsonValue aidv && aidv.TryGetValue<string>(out var aids)
            ? CleanText(aids, 256) : null;
        var artistNames = new List<string>();
        if (obj["artists"] is JsonArray artistsArr)
        {
            foreach (var item in artistsArr)
            {
                if (item is JsonValue sv && sv.TryGetValue<string>(out var s))
                {
                    var n = CleanText(s, 256);
                    if (!string.IsNullOrEmpty(n)) artistNames.Add(n);
                }
                else if (item is JsonObject ao)
                {
                    var na = NormalizeKeys(ao);
                    if (na["name"] is JsonValue nv && nv.TryGetValue<string>(out var ns))
                    {
                        var n = CleanText(ns, 256);
                        if (!string.IsNullOrEmpty(n)) artistNames.Add(n);
                    }
                    if (string.IsNullOrEmpty(artistId) && na["id"] is JsonValue iv && iv.TryGetValue<string>(out var isid))
                        artistId = CleanText(isid, 256);
                }
            }
        }
        else if (obj["artists"] is JsonValue asv && asv.TryGetValue<string>(out var asText))
        {
            var n = CleanText(asText, 256);
            if (!string.IsNullOrEmpty(n)) artistNames.Add(n);
        }
        var artistText = obj["artistText"] is JsonValue atv && atv.TryGetValue<string>(out var ats)
            ? CleanText(ats, 512)
            : (obj["artist"] is JsonValue av && av.TryGetValue<string>(out var astr) ? CleanText(astr, 512) : string.Empty);
        if (string.IsNullOrEmpty(artistText))
            artistText = artistNames.Count > 0 ? string.Join(" / ", artistNames) : "未知歌手";

        var albumName = obj["albumName"] is JsonValue alv && alv.TryGetValue<string>(out var alns)
            ? CleanText(alns, 512) : string.Empty;
        string? albumId = obj["albumId"] is JsonValue alidv && alidv.TryGetValue<string>(out var alids)
            ? CleanText(alids, 256) : null;
        if (obj["album"] is JsonValue alsv && alsv.TryGetValue<string>(out var alstr) && string.IsNullOrEmpty(albumName))
            albumName = CleanText(alstr, 512);
        else if (obj["album"] is JsonObject alo)
        {
            var nal = NormalizeKeys(alo);
            if (string.IsNullOrEmpty(albumName) && nal["name"] is JsonValue nv && nv.TryGetValue<string>(out var ns))
                albumName = CleanText(ns, 512);
            if (string.IsNullOrEmpty(albumId) && nal["id"] is JsonValue iv && iv.TryGetValue<string>(out var isid))
                albumId = CleanText(isid, 256);
        }

        long durationMs = 0;
        if (obj["durationMs"] is JsonValue dv && dv.TryGetValue<double>(out var d) && double.IsFinite(d) && d > 0)
            durationMs = (long)Math.Round(d);

        var coverUrl = obj["coverUrl"] is JsonValue cv && cv.TryGetValue<string>(out var cs)
            ? SanitizeCoverUrl(cs) : null;

        JsonElement? extraData = null;
        if (obj["data"] is JsonObject dataObj)
        {
            var sanitized = SanitizeNode(dataObj, 0) as JsonObject;
            if (sanitized is { Count: > 0 })
            {
                using var doc = JsonDocument.Parse(sanitized.ToJsonString());
                extraData = doc.RootElement.Clone();
            }
        }

        return new SongItem
        {
            Id = id,
            SourceId = sourceId,
            Title = title,
            ArtistText = artistText,
            ArtistId = string.IsNullOrEmpty(artistId) ? null : artistId,
            AlbumName = albumName,
            AlbumId = string.IsNullOrEmpty(albumId) ? null : albumId,
            DurationMs = durationMs,
            CoverUrl = coverUrl,
            LocalPath = null,
            LocalLrcPath = null,
            ExtraData = extraData,
        };
    }

    private static List<UserPlaylistItem> ParsePlaylistArray(JsonArray rows)
    {
        if (rows.Count == 0) return new();
        if (rows[0] is not JsonObject firstObj) throw new InvalidDataException("列表元素必须为对象");
        var firstNorm = NormalizeKeys(firstObj);
        if (!firstNorm.ContainsKey("songs") && !firstNorm.ContainsKey("tracks"))
        {
            var songs = DedupeSongs(rows.Select(ParseSong));
            return new()
            {
                new UserPlaylistItem
                {
                    Id = $"wpf-import-{Guid.NewGuid():N}",
                    SourceId = "local",
                    SourceName = "本地歌单",
                    Name = "导入的歌曲",
                    IsCloud = false,
                    Songs = songs,
                    TrackCount = songs.Count,
                }
            };
        }

        var parsed = new List<UserPlaylistItem>();
        foreach (var item in rows)
        {
            if (item is not JsonObject map) throw new InvalidDataException("歌单条目必须为对象");
            var obj = NormalizeKeys(map);
            if (obj["isCloud"] is JsonValue ic && ic.TryGetValue<bool>(out var isCloud) && isCloud) continue;
            var rawTitle = (obj["title"] ?? obj["name"]) is JsonValue tv && tv.TryGetValue<string>(out var ts) ? ts : null;
            if (rawTitle is null || rawTitle.Any(char.IsControl)) throw new InvalidDataException("歌单缺少有效标题");
            var title = rawTitle.Trim();
            if (string.IsNullOrEmpty(title) || title.Length > 100) throw new InvalidDataException("歌单标题为空或过长");
            var rawSongs = (obj["songs"] ?? obj["tracks"]) as JsonArray
                ?? throw new InvalidDataException($"歌单「{title}」缺少有效的 songs 数组");
            var songs = DedupeSongs(rawSongs.Select(ParseSong));
            var id = obj.TryGetPropertyValue("id", out var idNode) && idNode is not null
                ? ReadIdentity(obj, "id", 256)
                : $"wpf-import-{Guid.NewGuid():N}";
            var desc = obj["description"] is JsonValue dv && dv.TryGetValue<string>(out var ds)
                ? CleanText(ds, 2000) : string.Empty;
            var cover = obj["coverUrl"] is JsonValue cv && cv.TryGetValue<string>(out var cs)
                ? SanitizeCoverUrl(cs) : null;
            parsed.Add(new UserPlaylistItem
            {
                Id = id,
                SourceId = "local",
                SourceName = "本地歌单",
                Name = title,
                Copywriter = desc,
                CoverUrl = cover,
                IsCloud = false,
                Songs = songs,
                TrackCount = songs.Count,
            });
        }
        return Merge(Array.Empty<UserPlaylistItem>(), parsed).Playlists;
    }

    public static List<UserPlaylistItem> Decode(string raw)
    {
        var stripped = CheckRawLimits(raw);
        using var doc = JsonDocument.Parse(stripped, new JsonDocumentOptions { MaxDepth = MaxDepth });
        var root = JsonNode.Parse(doc.RootElement.GetRawText())
            ?? throw new InvalidDataException("需要歌单或歌曲 JSON 对象/数组");

        if (root is JsonArray arr) return ParsePlaylistArray(arr);
        if (root is not JsonObject map) throw new InvalidDataException("需要歌单或歌曲 JSON 对象/数组");
        var obj = NormalizeKeys(map);

        if (obj.TryGetPropertyValue("schema", out var schemaNode))
        {
            if (schemaNode is not JsonValue sv || !sv.TryGetValue<string>(out var sid) || sid != SchemaId)
                throw new InvalidDataException("不支持的歌单协议 schema");
            if (obj["schemaVersion"] is not JsonValue vv || !vv.TryGetValue<int>(out var ver) || ver != SchemaVersion)
                throw new InvalidDataException("不支持的歌单协议版本");
            string? kind = null;
            if (obj.TryGetPropertyValue("kind", out var kn) && kn is not null)
            {
                if (kn is not JsonValue kv || !kv.TryGetValue<string>(out kind) || kind is not ("playlist" or "playlists"))
                    throw new InvalidDataException("不支持的歌单导出类型");
            }
            if (obj["playlists"] is JsonArray lists)
            {
                if (kind == "playlist" && lists.Count != 1)
                    throw new InvalidDataException("单歌单导出文件必须仅包含 1 个歌单");
                return ParsePlaylistArray(lists);
            }
            if (kind == "playlist" && obj["playlist"] is JsonObject single)
                return ParsePlaylistArray(new JsonArray(single.DeepClone()));
            throw new InvalidDataException("统一歌单 JSON 缺少有效的 playlists 数组");
        }

        if (obj["localPlaylists"] is JsonArray localLists) return ParsePlaylistArray(localLists);
        if (obj["playlists"] is JsonArray playlists) return ParsePlaylistArray(playlists);
        if (obj["songs"] is JsonArray songs && !obj.ContainsKey("title") && !obj.ContainsKey("name"))
            return ParsePlaylistArray(songs);
        return ParsePlaylistArray(new JsonArray(map.DeepClone()));
    }

    public static PlaylistImportResult Merge(
        IEnumerable<UserPlaylistItem> existing,
        IEnumerable<UserPlaylistItem> incoming)
    {
        var result = existing.Select(p => new UserPlaylistItem
        {
            Id = p.Id,
            SourceId = "local",
            SourceName = string.IsNullOrWhiteSpace(p.SourceName) ? "本地歌单" : p.SourceName,
            Name = p.Name,
            Copywriter = p.Copywriter,
            CoverUrl = p.CoverUrl,
            IsCloud = false,
            Songs = DedupeSongs(p.Songs),
            TrackCount = p.Songs.Count,
        }).ToList();

        var addedPlaylists = 0;
        var mergedPlaylists = 0;
        var addedSongs = 0;

        foreach (var item in incoming)
        {
            var cleanSongs = DedupeSongs(item.Songs);
            var idx = result.FindIndex(p => !string.IsNullOrEmpty(item.Id) && p.Id == item.Id);
            if (idx < 0)
                idx = result.FindIndex(p => string.Equals(p.Name.Trim(), item.Name.Trim(), StringComparison.OrdinalIgnoreCase));

            if (idx < 0)
            {
                result.Add(new UserPlaylistItem
                {
                    Id = item.Id,
                    SourceId = "local",
                    SourceName = "本地歌单",
                    Name = item.Name,
                    Copywriter = item.Copywriter,
                    CoverUrl = item.CoverUrl,
                    IsCloud = false,
                    Songs = cleanSongs,
                    TrackCount = cleanSongs.Count,
                });
                addedPlaylists++;
                addedSongs += cleanSongs.Count;
                continue;
            }

            var target = result[idx];
            var seen = target.Songs.Select(s => s.SongKey).ToHashSet(StringComparer.Ordinal);
            var before = target.Songs.Count;
            foreach (var song in cleanSongs)
            {
                if (seen.Add(song.SongKey)) target.Songs.Add(song);
            }
            var delta = target.Songs.Count - before;
            var metaChanged = false;
            if (string.IsNullOrWhiteSpace(target.Copywriter) && !string.IsNullOrWhiteSpace(item.Copywriter))
            {
                target.Copywriter = item.Copywriter;
                metaChanged = true;
            }
            if (string.IsNullOrWhiteSpace(target.CoverUrl) && !string.IsNullOrWhiteSpace(item.CoverUrl))
            {
                target.CoverUrl = item.CoverUrl;
                metaChanged = true;
            }
            target.TrackCount = target.Songs.Count;
            if (delta > 0 || metaChanged)
            {
                mergedPlaylists++;
                addedSongs += delta;
            }
        }

        return new PlaylistImportResult(result, addedPlaylists, mergedPlaylists, addedSongs);
    }
}
