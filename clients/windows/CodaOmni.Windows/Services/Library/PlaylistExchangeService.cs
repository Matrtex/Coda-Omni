// 全端统一版本化歌单 JSON（v1）编解码、旧格式兼容、冲突合并与坏文件/敏感信息保护服务。

using System.IO;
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
    public const int MaxBytes = PlaylistSanitizeHelper.MaxBytes;
    public const int MaxDepth = PlaylistSanitizeHelper.MaxDepth;

    public static string? SanitizeCoverUrl(string? raw) => PlaylistSanitizeHelper.SanitizeCoverUrl(raw);

    private static JsonObject? SanitizeExtraData(JsonElement? element)
    {
        if (element is not { ValueKind: JsonValueKind.Object } el) return null;
        var node = JsonNode.Parse(el.GetRawText()) as JsonObject;
        if (node is null) return null;
        var cleaned = PlaylistSanitizeHelper.SanitizeNode(node, 0) as JsonObject;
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

    private static bool TryGetStrictInt64(JsonNode? node, out long value)
    {
        value = 0;
        if (node is not JsonValue v) return false;
        if (v.TryGetValue<bool>(out _)) return false;
        if (v.TryGetValue<long>(out value)) return true;
        if (v.TryGetValue<int>(out var i))
        {
            value = i;
            return true;
        }
        return false;
    }

    private static string ReadIdentity(JsonObject obj, string key, int maxLen)
    {
        if (!obj.TryGetPropertyValue(key, out var node) || node is null)
            throw new InvalidDataException($"缺少标识字段: {key}");
        string text;
        if (node is JsonValue v && v.TryGetValue<string>(out var s))
            text = s.Trim();
        else if (TryGetStrictInt64(node, out var num))
            text = num.ToString();
        else
            throw new InvalidDataException($"非法标识字段类型: {key}");
        if (string.IsNullOrWhiteSpace(text) || text.Equals("null", StringComparison.OrdinalIgnoreCase)
            || text.Length > maxLen || text.Any(char.IsControl))
            throw new InvalidDataException($"非法标识字段值: {key}");
        return text;
    }

    private static string NormalizeKind(string? rawKind, string sourceId)
    {
        var lower = rawKind?.Trim().ToLowerInvariant();
        if (lower is "song" or "cloud" or "local") return lower;
        return string.Equals(sourceId, "local", StringComparison.OrdinalIgnoreCase) ? "local" : "song";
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
        var id = PlaylistSanitizeHelper.CleanText(song.Id, 512);
        var sourceId = PlaylistSanitizeHelper.CleanText(song.SourceId, 128);
        if (string.IsNullOrEmpty(sourceId)) sourceId = "local";
        var title = PlaylistSanitizeHelper.CleanText(song.Title, 512);
        if (string.IsNullOrEmpty(id) || string.IsNullOrEmpty(title))
            throw new InvalidDataException("导出曲目缺少 id 或 title");

        var obj = new JsonObject
        {
            ["id"] = id,
            ["sourceId"] = sourceId,
            ["title"] = title,
        };
        var artistText = PlaylistSanitizeHelper.CleanText(song.ArtistText, 512);
        if (!string.IsNullOrEmpty(artistText) && artistText != "未知歌手")
        {
            var parts = artistText.Split('/', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
            var artists = new JsonArray();
            for (var i = 0; i < parts.Length; i++)
            {
                var a = new JsonObject { ["name"] = parts[i] };
                if (parts.Length == 1 && !string.IsNullOrWhiteSpace(song.ArtistId))
                    a["id"] = PlaylistSanitizeHelper.CleanText(song.ArtistId, 256);
                artists.Add(a);
            }
            if (artists.Count > 0) obj["artists"] = artists;
            obj["artistText"] = artistText;
        }
        var albumName = PlaylistSanitizeHelper.CleanText(song.AlbumName, 512);
        if (!string.IsNullOrEmpty(albumName))
        {
            var albumObj = new JsonObject { ["name"] = albumName };
            if (!string.IsNullOrWhiteSpace(song.AlbumId))
                albumObj["id"] = PlaylistSanitizeHelper.CleanText(song.AlbumId, 256);
            obj["album"] = albumObj;
            obj["albumName"] = albumName;
        }
        if (song.DurationMs > 0) obj["durationMs"] = song.DurationMs;
        var cover = PlaylistSanitizeHelper.SanitizeCoverUrl(song.CoverUrl);
        if (cover is not null) obj["coverUrl"] = cover;
        obj["kind"] = NormalizeKind(song.Kind, sourceId);
        var extra = SanitizeExtraData(song.ExtraData);
        if (extra is not null) obj["data"] = extra;
        return obj;
    }

    private static JsonObject ToPortablePlaylist(UserPlaylistItem pl, long nowMs, ref int totalCoverBytes)
    {
        var title = PlaylistSanitizeHelper.CleanText(pl.Name, 100);
        if (string.IsNullOrEmpty(title)) throw new InvalidDataException("歌单标题不能为空");
        var id = PlaylistSanitizeHelper.CleanText(pl.Id, 256);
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
        var desc = PlaylistSanitizeHelper.CleanText(pl.Copywriter, 2000);
        if (!string.IsNullOrEmpty(desc)) obj["description"] = desc;
        var cover = PlaylistSanitizeHelper.SanitizeCoverUrl(pl.CoverUrl);
        if (cover is not null) obj["coverUrl"] = cover;
        if (pl.CoverImage is not null)
        {
            var (validCover, byteLen) = PlaylistCoverService.Validate(pl.CoverImage);
            totalCoverBytes += byteLen;
            if (totalCoverBytes > PlaylistCoverService.TotalMaxBytes)
                throw new InvalidDataException("歌单内嵌封面总大小超出 4 MiB 限制");
            obj["coverImage"] = new JsonObject
            {
                ["mimeType"] = validCover.MimeType,
                ["width"] = validCover.Width,
                ["height"] = validCover.Height,
                ["dataBase64"] = validCover.DataBase64,
            };
        }
        return obj;
    }

    public static string EncodeSingle(UserPlaylistItem playlist, long? nowMs = null)
    {
        var ts = nowMs ?? DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var totalCovers = 0;
        var root = new JsonObject
        {
            ["schema"] = SchemaId,
            ["schemaVersion"] = SchemaVersion,
            ["kind"] = "playlist",
            ["exportedAt"] = ts,
            ["playlists"] = new JsonArray(ToPortablePlaylist(playlist, ts, ref totalCovers)),
        };
        return root.ToJsonString(new JsonSerializerOptions { WriteIndented = true });
    }

    public static string EncodeAll(IEnumerable<UserPlaylistItem> playlists, long? nowMs = null)
    {
        var ts = nowMs ?? DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var totalCovers = 0;
        var arr = new JsonArray();
        foreach (var pl in playlists.Where(p => !p.IsCloud)) arr.Add(ToPortablePlaylist(pl, ts, ref totalCovers));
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
        var title = PlaylistSanitizeHelper.CleanText(rawTitle, 512);
        if (string.IsNullOrEmpty(title)) throw new InvalidDataException("曲目标题不能为空");

        string? artistId = obj["artistId"] is JsonValue aidv && aidv.TryGetValue<string>(out var aids)
            ? PlaylistSanitizeHelper.CleanText(aids, 256) : null;
        var artistNames = new List<string>();
        if (obj["artists"] is JsonArray artistsArr)
        {
            foreach (var item in artistsArr)
            {
                if (item is JsonValue sv && sv.TryGetValue<string>(out var s))
                {
                    var n = PlaylistSanitizeHelper.CleanText(s, 256);
                    if (!string.IsNullOrEmpty(n)) artistNames.Add(n);
                }
                else if (item is JsonObject ao)
                {
                    var na = NormalizeKeys(ao);
                    if (na["name"] is JsonValue nv && nv.TryGetValue<string>(out var ns))
                    {
                        var n = PlaylistSanitizeHelper.CleanText(ns, 256);
                        if (!string.IsNullOrEmpty(n)) artistNames.Add(n);
                    }
                    if (string.IsNullOrEmpty(artistId) && na["id"] is JsonValue iv && iv.TryGetValue<string>(out var isid))
                        artistId = PlaylistSanitizeHelper.CleanText(isid, 256);
                }
            }
        }
        else if (obj["artists"] is JsonValue asv && asv.TryGetValue<string>(out var asText))
        {
            var n = PlaylistSanitizeHelper.CleanText(asText, 256);
            if (!string.IsNullOrEmpty(n)) artistNames.Add(n);
        }
        var artistText = obj["artistText"] is JsonValue atv && atv.TryGetValue<string>(out var ats)
            ? PlaylistSanitizeHelper.CleanText(ats, 512)
            : (obj["artist"] is JsonValue av && av.TryGetValue<string>(out var astr) ? PlaylistSanitizeHelper.CleanText(astr, 512) : string.Empty);
        if (string.IsNullOrEmpty(artistText))
            artistText = artistNames.Count > 0 ? string.Join(" / ", artistNames) : "未知歌手";

        var albumName = obj["albumName"] is JsonValue alv && alv.TryGetValue<string>(out var alns)
            ? PlaylistSanitizeHelper.CleanText(alns, 512) : string.Empty;
        string? albumId = obj["albumId"] is JsonValue alidv && alidv.TryGetValue<string>(out var alids)
            ? PlaylistSanitizeHelper.CleanText(alids, 256) : null;
        if (obj["album"] is JsonValue alsv && alsv.TryGetValue<string>(out var alstr) && string.IsNullOrEmpty(albumName))
            albumName = PlaylistSanitizeHelper.CleanText(alstr, 512);
        else if (obj["album"] is JsonObject alo)
        {
            var nal = NormalizeKeys(alo);
            if (string.IsNullOrEmpty(albumName) && nal["name"] is JsonValue nv && nv.TryGetValue<string>(out var ns))
                albumName = PlaylistSanitizeHelper.CleanText(ns, 512);
            if (string.IsNullOrEmpty(albumId) && nal["id"] is JsonValue iv && iv.TryGetValue<string>(out var isid))
                albumId = PlaylistSanitizeHelper.CleanText(isid, 256);
        }

        long durationMs = 0;
        if (obj["durationMs"] is JsonValue dv && dv.TryGetValue<double>(out var d) && double.IsFinite(d) && d > 0)
            durationMs = (long)Math.Round(d);

        var coverUrl = obj["coverUrl"] is JsonValue cv && cv.TryGetValue<string>(out var cs)
            ? PlaylistSanitizeHelper.SanitizeCoverUrl(cs) : null;

        string kind;
        if (obj.TryGetPropertyValue("kind", out var kindNode) && kindNode is not null)
        {
            if (kindNode is not JsonValue kv || !kv.TryGetValue<string>(out var rawKind))
                throw new InvalidDataException("曲目 kind 必须为字符串");
            var normKind = rawKind.Trim().ToLowerInvariant();
            if (normKind is not ("song" or "cloud" or "local"))
                throw new InvalidDataException($"不支持的曲目类型 kind: {rawKind}");
            kind = normKind;
        }
        else
        {
            kind = NormalizeKind(null, sourceId);
        }

        JsonElement? extraData = null;
        var rawDataNode = obj["data"] ?? obj["extra"];
        if (rawDataNode is JsonObject dataObj)
        {
            var sanitized = PlaylistSanitizeHelper.SanitizeNode(dataObj, 0) as JsonObject;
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
            Kind = kind,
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
        var totalCoverBytes = 0;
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
                ? PlaylistSanitizeHelper.CleanText(ds, 2000) : string.Empty;
            var cover = obj["coverUrl"] is JsonValue cv && cv.TryGetValue<string>(out var cs)
                ? PlaylistSanitizeHelper.SanitizeCoverUrl(cs) : null;
            PlaylistCoverImage? coverImage = null;
            if (obj.TryGetPropertyValue("coverImage", out var coverImgNode) && coverImgNode is not null)
            {
                var (validatedCover, byteLen) = PlaylistCoverService.ValidateJsonNode(coverImgNode);
                totalCoverBytes += byteLen;
                if (totalCoverBytes > PlaylistCoverService.TotalMaxBytes)
                    throw new InvalidDataException("歌单内嵌封面总大小超出 4 MiB 限制");
                coverImage = validatedCover;
            }
            parsed.Add(new UserPlaylistItem
            {
                Id = id,
                SourceId = "local",
                SourceName = "本地歌单",
                Name = title,
                Copywriter = desc,
                CoverUrl = cover,
                CoverImage = coverImage,
                IsCloud = false,
                Songs = songs,
                TrackCount = songs.Count,
            });
        }
        return Merge(Array.Empty<UserPlaylistItem>(), parsed).Playlists;
    }

    public static List<UserPlaylistItem> Decode(string raw)
    {
        var stripped = PlaylistSanitizeHelper.CheckRawLimits(raw);
        var quoted = PlaylistSanitizeHelper.QuoteLargeIntegerIdFields(stripped);
        using var doc = JsonDocument.Parse(quoted, new JsonDocumentOptions { MaxDepth = MaxDepth });
        var root = JsonNode.Parse(doc.RootElement.GetRawText())
            ?? throw new InvalidDataException("需要歌单或歌曲 JSON 对象/数组");

        if (root is JsonArray arr) return ParsePlaylistArray(arr);
        if (root is not JsonObject map) throw new InvalidDataException("需要歌单或歌曲 JSON 对象/数组");
        var obj = NormalizeKeys(map);

        var hasVersionMarker = obj.ContainsKey("schema")
            || obj.ContainsKey("schemaVersion")
            || obj.ContainsKey("formatVersion")
            || obj.ContainsKey("protocolVersion");
        if (hasVersionMarker)
        {
            if (obj.ContainsKey("formatVersion") || obj.ContainsKey("protocolVersion"))
                throw new InvalidDataException("不支持的歌单协议版本标记");
            if (obj["schema"] is not JsonValue sv || !sv.TryGetValue<string>(out var sid) || sid != SchemaId)
                throw new InvalidDataException("不支持的歌单协议 schema");
            if (!TryGetStrictInt64(obj["schemaVersion"], out var ver) || ver != SchemaVersion)
                throw new InvalidDataException("不支持的歌单协议版本");
            if (obj["kind"] is not JsonValue kv || !kv.TryGetValue<string>(out var kind) || kind is not ("playlist" or "playlists"))
                throw new InvalidDataException("统一歌单 JSON 缺少或包含非法根 kind");
            if (!obj.ContainsKey("exportedAt") || !TryGetStrictInt64(obj["exportedAt"], out var exportedAt) || exportedAt < 0)
                throw new InvalidDataException("统一歌单 JSON 缺少或包含非法 exportedAt");
            if (obj["playlists"] is not JsonArray lists)
                throw new InvalidDataException("统一歌单 JSON 缺少有效的 playlists 数组");
            if (kind == "playlist" && lists.Count != 1)
                throw new InvalidDataException("单歌单导出文件必须仅包含 1 个歌单");
            return ParsePlaylistArray(lists);
        }

        if (obj.ContainsKey("version"))
        {
            if (!TryGetStrictInt64(obj["version"], out var snapVer) || snapVer != 1 || obj["playlists"] is not JsonArray snapLists)
                throw new InvalidDataException("不支持的快照版本");
            return ParsePlaylistArray(snapLists);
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
        var result = existing.Select(p =>
        {
            var deduped = DedupeSongs(p.Songs);
            return new UserPlaylistItem
            {
                Id = p.Id,
                SourceId = "local",
                SourceName = string.IsNullOrWhiteSpace(p.SourceName) ? "本地歌单" : p.SourceName,
                Name = p.Name,
                Copywriter = p.Copywriter,
                CoverUrl = p.CoverUrl,
                CoverImage = p.CoverImage,
                IsCloud = false,
                Songs = deduped,
                TrackCount = deduped.Count,
            };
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
                    CoverImage = item.CoverImage,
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
            if (target.CoverImage is null && item.CoverImage is not null)
            {
                target.CoverImage = item.CoverImage;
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
