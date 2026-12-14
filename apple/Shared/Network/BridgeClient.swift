// Apple 全端 Bridge 协议网络客户端：100% 对齐 server/bridge 真实路由与响应结构。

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

    public init(baseUrl: String? = nil) {
        let cfg = URLSessionConfiguration.default
        cfg.timeoutIntervalForRequest = 10
        cfg.timeoutIntervalForResource = 15
        self.session = URLSession(configuration: cfg)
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

    public func fetchRecommend(pluginId: String = "") async -> [SongModel] {
        let query = pluginId.isEmpty ? "" : "?pluginId=\(encodeQuery(pluginId))"
        guard let json = await getJson(path: "/api/recommend\(query)") else { return [] }
        let rows = (json["tracks"] as? [[String: Any]]) ?? []
        return rows.compactMap { Self.parseSongRow($0, fallbackSource: "bridge") }
    }

    public func aggregateSearchSongs(keyword: String) async -> [SongModel] {
        let kw = keyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return [] }
        let body: [String: Any] = [
            "keyword": kw,
            "type": "songs",
            "limit": 25,
            "offset": 0,
        ]
        guard let json = await postJson(path: "/api/aggregate/search", payload: body) else { return [] }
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
        guard let json = await postJson(path: "/api/playback/resolve", payload: body),
              let audio = json["audio"] as? [String: Any],
              let urlStr = audio["url"] as? String, !urlStr.isEmpty else {
            return nil
        }
        let q = (audio["quality"] as? String) ?? quality
        let br = audio["bitrate"] as? Double
        return (urlStr, MusicFormatters.formatQualityLabel(quality: q, bitrate: br))
    }

    public func resolveLyrics(song: SongModel) async -> (lrc: String?, translation: String?) {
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
        guard let json = await postJson(path: "/api/lyrics/resolve", payload: body),
              let lyr = json["lyrics"] as? [String: Any] else {
            return (nil, nil)
        }
        let lrc = (lyr["lrc"] as? String) ?? (lyr["lyric"] as? String)
        let trans = (lyr["translation"] as? String) ?? (lyr["tlyric"] as? String)
        return (lrc, trans)
    }

    private func getJson(path: String) async -> [String: Any]? {
        guard let url = URL(string: "\(baseUrl)\(path)") else { return nil }
        do {
            let (data, resp) = try await session.data(from: url)
            guard (resp as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            return try JSONSerialization.jsonObject(with: data) as? [String: Any]
        } catch {
            return nil
        }
    }

    private func postJson(path: String, payload: [String: Any]) async -> [String: Any]? {
        guard let url = URL(string: "\(baseUrl)\(path)") else { return nil }
        var req = URLRequest(url: url)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        do {
            let (data, resp) = try await session.data(for: req)
            guard (resp as? HTTPURLResponse)?.statusCode == 200 else { return nil }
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

    private static func parseSongRow(_ row: [String: Any], fallbackSource: String) -> SongModel? {
        guard let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init) else { return nil }
        let title = (row["title"] as? String) ?? (row["name"] as? String) ?? "未命名曲目"
        let artist = extractArtists(row["artists"] ?? row["artist"] ?? row["artistText"])
        let albumObj = row["album"] as? [String: Any]
        let album = (row["album"] as? String) ?? (albumObj?["name"] as? String) ?? (row["albumName"] as? String) ?? ""
        let sourceId = (row["sourceId"] as? String) ?? (row["pluginId"] as? String) ?? fallbackSource
        let durationMs = (row["durationMs"] as? Int) ?? 0
        let cover = (row["coverUrl"] as? String) ?? (row["cover"] as? String)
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

    private func encodeQuery(_ value: String) -> String {
        value.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? value
    }
}
