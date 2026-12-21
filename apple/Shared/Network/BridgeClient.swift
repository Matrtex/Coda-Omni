// Apple 全端 Bridge 协议网络客户端：100% 对齐 server/bridge 路由（含插件管理、洛雪脚本、评论、推荐与跨端同步）。

import Foundation

public final class BridgeClient {
    private let session: URLSession
    private static let bridgeUrlKey = "coda_omni_apple_bridge_url"

    public var baseUrl: String {
        didSet {
            let clean = Self.normalizeUrl(baseUrl)
            if clean != baseUrl {
                baseUrl = clean
            }
            UserDefaults.standard.set(clean, forKey: Self.bridgeUrlKey)
        }
    }

    public init(baseUrl: String? = nil, session: URLSession? = nil) {
        if let session {
            self.session = session
        } else {
            let cfg = URLSessionConfiguration.default
            cfg.timeoutIntervalForRequest = 10
            cfg.timeoutIntervalForResource = 15
            self.session = URLSession(configuration: cfg)
        }
        let saved = UserDefaults.standard.string(forKey: Self.bridgeUrlKey)
        self.baseUrl = Self.normalizeUrl(baseUrl ?? saved ?? "http://127.0.0.1:4318")
    }

    public static func normalizeUrl(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "http://127.0.0.1:4318" }
        return trimmed.hasSuffix("/") ? String(trimmed.dropLast()) : trimmed
    }

    public func checkHealth() async -> Bool {
        guard let url = URL(string: "\(baseUrl)/api/health") else { return false }
        do {
            let (_, resp) = try await session.data(from: url)
            return (resp as? HTTPURLResponse)?.statusCode == 200
        } catch {
            return false
        }
    }

    public func listPlugins() async -> [PluginSummaryModel] {
        guard let json = await getJson(path: "/api/plugins") else { return [] }
        let rawList = (json["plugins"] as? [[String: Any]]) ?? []
        return rawList.compactMap { item in
            guard let id = item["id"] as? String else { return nil }
            let manifest = item["manifest"] as? [String: Any]
            let name = Self.extractLocalizedName(manifest?["name"]) ?? (item["name"] as? String) ?? id
            let version = (manifest?["version"] as? String) ?? (item["version"] as? String) ?? "1.0.0"
            let mode = (item["mode"] as? String) ?? "enabled"
            let active = (item["active"] as? Bool) ?? (mode == "enabled")
            return PluginSummaryModel(id: id, name: name, version: version, mode: mode, active: active)
        }
    }

    public func setPluginMode(pluginId: String, mode: String) async -> Bool {
        let encoded = pluginId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? pluginId
        return await sendJson(method: "PATCH", path: "/api/plugins/\(encoded)/mode", payload: ["mode": mode]) != nil
    }

    public func installPluginFromUrl(_ pluginUrl: String) async -> Bool {
        await sendJson(method: "POST", path: "/api/plugins/install-url", payload: ["url": pluginUrl]) != nil
    }

    public func installLxScript(code: String, filename: String = "custom-lx.js") async -> Bool {
        await sendJson(method: "POST", path: "/api/lx-sources", payload: ["code": code, "filename": filename]) != nil
    }

    public func fetchRecommend(pluginId: String = "") async -> [SongModel] {
        let query = pluginId.isEmpty ? "" : "?pluginId=\(encodeQuery(pluginId))"
        guard let json = await getJson(path: "/api/recommend\(query)") else { return [] }
        let rows = (json["tracks"] as? [[String: Any]]) ?? []
        return rows.compactMap { Self.parseSongRow($0, fallbackSource: "bridge") }
    }

    /// 按平台拉取实时公开热门搜索词（服务端随机打乱）。
    public func fetchHotSearchKeywords(sourceId: String = "aggregate") async -> [String] {
        let sid = sourceId.trimmingCharacters(in: .whitespacesAndNewlines)
        let query = sid.isEmpty ? "aggregate" : sid
        guard let json = await getJson(path: "/api/search/hot?sourceId=\(encodeQuery(query))"),
              let arr = json["keywords"] as? [String] else {
            return []
        }
        return arr.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
    }

    public func aggregateSearchSongs(keyword: String) async -> [SongModel] {
        let kw = keyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return [] }
        let body: [String: Any] = ["keyword": kw, "type": "songs", "limit": 25, "offset": 0]
        guard let json = await sendJson(method: "POST", path: "/api/aggregate/search", payload: body) else { return [] }
        let buckets = (json["results"] as? [[String: Any]]) ?? []
        var out: [SongModel] = []
        for bucket in buckets {
            let srcId = (bucket["sourceId"] as? String) ?? "plugin"
            let items = (bucket["items"] as? [[String: Any]]) ?? []
            for item in items {
                if let song = Self.parseSongRow(item, fallbackSource: srcId) {
                    out.append(song)
                }
            }
        }
        return out
    }

    public func resolveAudio(song: SongModel, quality: String = "lossless") async -> (url: String, qualityLabel: String)? {
        if let direct = song.audioUrl, !direct.isEmpty {
            return (direct, MusicFormatters.formatQualityLabel(quality: song.quality ?? quality))
        }
        let body: [String: Any] = [
            "song": [
                "id": song.id,
                "sourceId": song.sourceId,
                "title": song.title,
                "artists": song.artistText,
                "album": song.albumName,
                "durationMs": song.durationMs,
            ],
            "quality": quality,
        ]
        guard let json = await sendJson(method: "POST", path: "/api/playback/resolve", payload: body),
              let audio = json["audio"] as? [String: Any] else {
            return nil
        }
        let proxied = audio["proxiedUrl"] as? String
        let rawUrl = audio["url"] as? String
        let resolvedUrl: String?
        if let p = proxied, !p.isEmpty {
            resolvedUrl = p.hasPrefix("http") ? p : "\(baseUrl)\(p)"
        } else {
            resolvedUrl = rawUrl
        }
        guard let urlStr = resolvedUrl, !urlStr.isEmpty else {
            return nil
        }
        let q = (audio["quality"] as? String) ?? quality
        let br = audio["bitrate"] as? Double
        return (urlStr, MusicFormatters.formatQualityLabel(quality: q, bitrate: br))
    }

    public func resolveLyrics(song: SongModel) async -> (lrc: String?, translation: String?, romanization: String?) {
        let body: [String: Any] = [
            "song": [
                "id": song.id,
                "sourceId": song.sourceId,
                "title": song.title,
                "artists": song.artistText,
                "durationMs": song.durationMs,
            ],
            "allowCommunityFallback": true,
        ]
        guard let json = await sendJson(method: "POST", path: "/api/lyrics/resolve", payload: body),
              let lyr = json["lyrics"] as? [String: Any] else {
            return (nil, nil, nil)
        }
        let mainObj = lyr["main"] as? [String: Any]
        let mainText = mainObj?["text"] as? String
        let lrc = mainText ?? (lyr["lrc"] as? String) ?? (lyr["lyric"] as? String)
        let trans = (lyr["translation"] as? String) ?? (lyr["tlyric"] as? String)
        let roman = lyr["romanization"] as? String
        return (lrc, trans, roman)
    }

    public func fetchComments(song: SongModel, sort: String = "hot") async -> [CommentItemModel] {
        await fetchCommentsWithTotal(song: song, sort: sort).items
    }

    /// 拉取歌曲评论列表与真实总评论数，支持按热门（"hot"）或最新（"latest"）排序。
    public func fetchCommentsWithTotal(song: SongModel, sort: String = "hot") async -> (items: [CommentItemModel], total: Int) {
        let normalizedSort = sort.lowercased() == "latest" ? "latest" : "hot"
        let body: [String: Any] = [
            "song": [
                "id": song.id,
                "sourceId": song.sourceId,
                "title": song.title,
                "artists": song.artistText,
                "durationMs": song.durationMs,
            ],
            "sort": normalizedSort,
            "limit": 25,
            "offset": 0,
        ]
        guard let json = await sendJson(method: "POST", path: "/api/comments", payload: body) else {
            return ([], 0)
        }
        let rawTotal: Int
        if let intTotal = json["total"] as? Int {
            rawTotal = intTotal
        } else if let dblTotal = json["total"] as? Double {
            rawTotal = Int(dblTotal)
        } else {
            rawTotal = 0
        }
        let items = (json["items"] as? [[String: Any]]) ?? []
        let parsed: [CommentItemModel] = items.compactMap { row in
            guard let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init),
                  let content = row["content"] as? String else { return nil }
            let user = row["user"] as? [String: Any]
            let nick = (user?["nickname"] as? String) ?? "听友"
            let rawAvatar = (user?["avatarUrl"] as? String) ?? (user?["avatar"] as? String)
            let likes = (row["likedCount"] as? Int) ?? (row["likedCount"] as? Double).map(Int.init) ?? 0
            var timeLabel = (row["timeStr"] as? String) ?? ""
            if timeLabel.isEmpty, let timeMs = (row["time"] as? Int) ?? (row["time"] as? Double).map(Int.init), timeMs > 0 {
                let date = Date(timeIntervalSince1970: TimeInterval(timeMs) / 1000.0)
                let comps = Calendar.current.dateComponents([.year, .month, .day], from: date)
                if let y = comps.year, let m = comps.month, let d = comps.day {
                    timeLabel = "\(y)年\(m)月\(d)日"
                }
            }
            return CommentItemModel(
                id: id,
                nickname: nick,
                content: content,
                likedCount: likes,
                avatarUrl: Self.normalizeHttpsImageUrl(rawAvatar),
                timeLabel: timeLabel
            )
        }
        return (parsed, max(rawTotal, parsed.count))
    }

    static func normalizeHttpsImageUrl(_ raw: String?) -> String? {
        guard let trimmed = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else {
            return nil
        }
        if trimmed.lowercased().hasPrefix("http://") {
            return "https://" + trimmed.dropFirst(7)
        }
        return trimmed
    }

    public func pushSyncSnapshot(likedSongs: [SongModel]) async -> Bool {
        let songDicts = likedSongs.map { s -> [String: Any] in
            ["id": s.id, "sourceId": s.sourceId, "title": s.title, "artists": s.artistText, "durationMs": s.durationMs]
        }
        let snapshot: [String: Any] = [
            "version": 1,
            "updatedAt": Int(Date().timeIntervalSince1970 * 1000),
            "deviceId": "apple-native",
            "likedSongs": songDicts,
            "playlists": [],
            "history": [],
            "preferences": [
                "preferredQuality": "lossless",
                "alwaysHighestQuality": false,
                "preferSpatialAudio": false,
                "autoMixEnabled": true,
                "crossfadeSeconds": 4,
                "lyricsShowTranslation": true,
                "lyricsShowRomanization": true,
                "lyricsFilterMetadata": true,
                "lyricsFontScale": 1,
                "themeMode": "dark",
                "volume": 0.85,
            ],
            "pluginSources": [],
        ]
        return await sendJson(method: "PUT", path: "/api/sync", payload: ["snapshot": snapshot]) != nil
    }

    public func pullSyncLikedSongs() async -> [SongModel] {
        guard let json = await getJson(path: "/api/sync"),
              let snapshot = json["snapshot"] as? [String: Any],
              let liked = snapshot["likedSongs"] as? [[String: Any]] else {
            return []
        }
        return liked.compactMap { Self.parseSongRow($0, fallbackSource: "sync") }
    }

    func getJson(path: String) async -> [String: Any]? {
        guard let url = URL(string: "\(baseUrl)\(path)") else { return nil }
        do {
            let (data, resp) = try await session.data(from: url)
            guard (resp as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            return try JSONSerialization.jsonObject(with: data) as? [String: Any]
        } catch {
            return nil
        }
    }

    func sendJson(method: String, path: String, payload: [String: Any]) async -> [String: Any]? {
        guard let url = URL(string: "\(baseUrl)\(path)") else { return nil }
        var req = URLRequest(url: url)
        req.httpMethod = method
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        do {
            let (data, resp) = try await session.data(for: req)
            guard let status = (resp as? HTTPURLResponse)?.statusCode, (200...299).contains(status) else { return nil }
            return try JSONSerialization.jsonObject(with: data) as? [String: Any]
        } catch {
            return nil
        }
    }

    private static func extractLocalizedName(_ raw: Any?) -> String? {
        if let str = raw as? String, !str.isEmpty { return str }
        if let dict = raw as? [String: Any] {
            return (dict["zh-Hans"] as? String) ?? (dict["en"] as? String) ?? (dict.values.first as? String)
        }
        return nil
    }

    private static func extractArtists(_ raw: Any?) -> String {
        if let str = raw as? String, !str.isEmpty { return str }
        if let arr = raw as? [[String: Any]] {
            let names = arr.compactMap { $0["name"] as? String }.filter { !$0.isEmpty }
            if !names.isEmpty { return names.joined(separator: " / ") }
        }
        if let arr = raw as? [String], !arr.isEmpty {
            return arr.joined(separator: " / ")
        }
        return "未知歌手"
    }

    static func parseSongRow(_ row: [String: Any], fallbackSource: String) -> SongModel? {
        guard let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init) else { return nil }
        let title = (row["title"] as? String) ?? (row["name"] as? String) ?? "未命名曲目"
        let artist = extractArtists(row["artists"] ?? row["artist"] ?? row["artistText"])
        let albumObj = row["album"] as? [String: Any]
        let album = (row["album"] as? String) ?? (albumObj?["name"] as? String) ?? (row["albumName"] as? String) ?? ""
        let sourceId = (row["sourceId"] as? String) ?? (row["pluginId"] as? String) ?? fallbackSource
        let durationMs = (row["durationMs"] as? Int) ?? (row["durationMs"] as? Double).map(Int.init) ?? 0
        let cover = Self.normalizeHttpsImageUrl((row["coverUrl"] as? String) ?? (row["cover"] as? String))
        let audioUrl = (row["url"] as? String) ?? (row["audioUrl"] as? String)
        let quality = row["quality"] as? String
        return SongModel(
            id: id,
            sourceId: sourceId,
            title: title,
            artistText: artist,
            albumName: album,
            durationMs: durationMs,
            coverUrl: cover,
            audioUrl: audioUrl,
            localFileUrl: nil,
            quality: quality
        )
    }

    func encodeQuery(_ value: String) -> String {
        value.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? value
    }
}
