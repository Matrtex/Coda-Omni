// Apple 全端纯插件引擎客户端：默认通过本机 JavaScriptCore 沙盒运行按需下载的 .codaplugin，可选协同远程 Bridge。

import Foundation

public final class BridgeClient {
    private let session: URLSession
    private static let bridgeUrlKey = "coda_omni_apple_bridge_url"

    public let pluginEngine: LocalPluginEngine
    public private(set) var remoteBridgeOnline: Bool = false

    public var baseUrl: String {
        didSet {
            let clean = Self.normalizeUrl(baseUrl)
            if clean != baseUrl {
                baseUrl = clean
            }
            UserDefaults.standard.set(clean, forKey: Self.bridgeUrlKey)
            if clean.isEmpty {
                remoteBridgeOnline = false
            }
        }
    }

    public init(baseUrl: String? = nil, session: URLSession? = nil, storage: PluginLocalStorage = UserDefaultsPluginStorage()) {
        if let session {
            self.session = session
        } else {
            let cfg = URLSessionConfiguration.default
            cfg.timeoutIntervalForRequest = 10
            cfg.timeoutIntervalForResource = 15
            self.session = URLSession(configuration: cfg)
        }
        self.pluginEngine = LocalPluginEngine(storage: storage)
        let saved = UserDefaults.standard.string(forKey: Self.bridgeUrlKey)
        self.baseUrl = Self.normalizeUrl(baseUrl ?? saved ?? "")
    }

    public static func normalizeUrl(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return "" }
        return trimmed.hasSuffix("/") ? String(trimmed.dropLast()) : trimmed
    }

    public func checkHealth() async -> Bool {
        guard !baseUrl.isEmpty, let url = URL(string: "\(baseUrl)/api/health") else {
            remoteBridgeOnline = false
            return false
        }
        var req = URLRequest(url: url, timeoutInterval: 1.6)
        req.httpMethod = "GET"
        do {
            let (_, resp) = try await session.data(for: req)
            let ok = (resp as? HTTPURLResponse)?.statusCode == 200
            remoteBridgeOnline = ok
            return ok
        } catch {
            remoteBridgeOnline = false
            return false
        }
    }

    public func listPlugins() async -> [PluginSummaryModel] {
        if remoteBridgeOnline, let json = await getJson(path: "/api/plugins") {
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
        return pluginEngine.listPluginSummaries()
    }

    public func setPluginMode(pluginId: String, mode: String) async -> Bool {
        if remoteBridgeOnline {
            let encoded = pluginId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? pluginId
            return await sendJson(method: "PATCH", path: "/api/plugins/\(encoded)/mode", payload: ["mode": mode]) != nil
        }
        return pluginEngine.setPluginMode(pluginId: pluginId, mode: mode)
    }

    public func togglePlatform(sourceId: String, enabled: Bool) async -> Bool {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            return await sendJson(method: "PATCH", path: "/api/platforms/\(encoded)/toggle", payload: ["enabled": enabled]) != nil
        }
        return pluginEngine.togglePlatform(sourceId: sourceId, enabled: enabled)
    }

    public func installPluginFromUrl(_ pluginUrl: String) async -> Bool {
        if remoteBridgeOnline {
            return await sendJson(method: "POST", path: "/api/plugins/install-url", payload: ["url": pluginUrl]) != nil
        }
        return (try? await pluginEngine.installPluginFromUrl(pluginUrl)) != nil
    }

    public func uninstallPlugin(_ pluginId: String) async -> Bool {
        if remoteBridgeOnline {
            let encoded = pluginId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? pluginId
            return await sendJson(method: "DELETE", path: "/api/plugins/\(encoded)", payload: [:]) != nil
        }
        return pluginEngine.uninstallPlugin(pluginId)
    }

    public func installLxScript(code: String, filename: String = "custom-lx.js") async -> Bool {
        guard remoteBridgeOnline else { return false }
        return await sendJson(method: "POST", path: "/api/lx-sources", payload: ["code": code, "filename": filename]) != nil
    }

    public func fetchRecommend(pluginId: String = "") async -> [SongModel] {
        if remoteBridgeOnline {
            let query = pluginId.isEmpty ? "" : "?pluginId=\(encodeQuery(pluginId))"
            if let json = await getJson(path: "/api/recommend\(query)") {
                let rows = (json["tracks"] as? [[String: Any]]) ?? []
                let parsed = rows.compactMap { Self.parseSongRow($0, fallbackSource: "bridge") }
                if !parsed.isEmpty { return parsed }
            }
        }
        return await pluginEngine.fetchRecommendBundle(pluginId: pluginId).tracks
    }

    /// 按平台拉取实时公开热门搜索词（支持端上插件引擎与可选 Bridge 双通道）。
    public func fetchHotSearchKeywords(sourceId: String = "aggregate") async -> [String] {
        let sid = sourceId.trimmingCharacters(in: .whitespacesAndNewlines)
        let query = sid.isEmpty ? "aggregate" : sid
        if remoteBridgeOnline,
           let json = await getJson(path: "/api/search/hot?sourceId=\(encodeQuery(query))"),
           let arr = json["keywords"] as? [String] {
            let parsed = arr.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
            if !parsed.isEmpty { return parsed }
        }
        return await pluginEngine.fetchHotSearchKeywords(sourceId: query)
    }

    public func aggregateSearchSongs(keyword: String, sourceId: String = "aggregate") async -> [SongModel] {
        let kw = keyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return [] }
        if remoteBridgeOnline {
            var body: [String: Any] = ["keyword": kw, "type": "songs", "limit": 25, "offset": 0]
            if !sourceId.isEmpty && sourceId != "aggregate" {
                body["sourceIds"] = [sourceId]
            }
            if let json = await sendJson(method: "POST", path: "/api/aggregate/search", payload: body) {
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
                if !out.isEmpty { return out }
            }
        }
        return await pluginEngine.searchSongs(keyword: kw, sourceId: sourceId)
    }

    public func fetchTrackQualities(song: SongModel) async -> TrackQualitiesResult {
        if remoteBridgeOnline {
            var songDict: [String: Any] = [
                "id": song.id,
                "sourceId": song.sourceId,
                "title": song.title,
                "artists": song.artistText,
                "album": song.albumName,
                "durationMs": song.durationMs,
            ]
            if let exStr = song.extraJson,
               let exData = exStr.data(using: .utf8),
               let exObj = try? JSONSerialization.jsonObject(with: exData) {
                songDict["data"] = exObj
            }
            if let json = await sendJson(method: "POST", path: "/api/playback/qualities", payload: ["song": songDict]) {
                return parseTrackQualitiesDict(json, fallbackSourceId: song.sourceId)
            }
        }
        return await pluginEngine.getTrackQualities(song: song)
    }

    public func resolveAudioFull(
        song: SongModel,
        quality: String = "lossless",
        allowQualityDowngrade: Bool = true,
        allowCrossSourceFallback: Bool = false
    ) async -> ResolvedAudioResult? {
        if let direct = song.audioUrl, !direct.isEmpty {
            return ResolvedAudioResult(
                url: direct,
                qualityLabel: MusicFormatters.formatQualityLabel(quality: song.quality ?? quality),
                qualityId: song.quality ?? quality
            )
        }
        if remoteBridgeOnline {
            var songDict: [String: Any] = [
                "id": song.id,
                "sourceId": song.sourceId,
                "title": song.title,
                "artists": song.artistText,
                "album": song.albumName,
                "durationMs": song.durationMs,
            ]
            if let exStr = song.extraJson,
               let exData = exStr.data(using: .utf8),
               let exObj = try? JSONSerialization.jsonObject(with: exData) {
                songDict["data"] = exObj
                songDict["extra"] = exObj
            }
            let body: [String: Any] = [
                "song": songDict,
                "quality": quality,
                "allowQualityDowngrade": allowQualityDowngrade,
                "allowCrossSourceFallback": allowCrossSourceFallback,
            ]
            if let (status, json) = await sendJsonWithStatus(method: "POST", path: "/api/playback/resolve", payload: body) {
                let srcName = (json["sourceName"] as? String) ?? song.sourceId
                if !(200...299).contains(status) || (json["status"] as? String) == "unavailable" {
                    let msg = (json["message"] as? String) ?? (json["error"] as? String) ?? "当前原平台暂不可播放该曲目"
                    return ResolvedAudioResult(
                        url: "",
                        qualityLabel: "暂不可播",
                        unavailable: true,
                        unavailableReason: (json["reason"] as? String) ?? "unavailable",
                        unavailableMessage: msg,
                        sourceName: srcName
                    )
                }
                if let audio = json["audio"] as? [String: Any] {
                    let proxied = audio["proxiedUrl"] as? String
                    let rawUrl = audio["url"] as? String
                    let resolvedUrl: String?
                    if let p = proxied, !p.isEmpty {
                        resolvedUrl = p.hasPrefix("http") ? p : "\(baseUrl)\(p)"
                    } else {
                        resolvedUrl = rawUrl
                    }
                    if let urlStr = resolvedUrl, !urlStr.isEmpty {
                        let q = (audio["quality"] as? String) ?? quality
                        let br = audio["bitrate"] as? Double
                        let headers = (audio["headers"] as? [String: String]) ?? [:]
                        let isTrial = (json["status"] as? String) == "trial_only" || (audio["isTrial"] as? Bool) == true
                        let label = isTrial ? "试听片段 · 30s" : MusicFormatters.formatQualityLabel(quality: q, bitrate: br)
                        return ResolvedAudioResult(
                            url: urlStr,
                            qualityLabel: label,
                            headers: headers,
                            isTrial: isTrial,
                            qualityId: q,
                            sourceName: srcName
                        )
                    }
                }
            }
        }
        return await pluginEngine.resolveAudio(
            song: song,
            quality: quality,
            allowCrossSourceFallback: allowCrossSourceFallback,
            allowQualityDowngrade: allowQualityDowngrade
        )
    }

    public func resolveAudio(song: SongModel, quality: String = "lossless") async -> (url: String, qualityLabel: String)? {
        guard let res = await resolveAudioFull(song: song, quality: quality) else { return nil }
        return (res.url, res.qualityLabel)
    }

    public func resolveLyrics(song: SongModel) async -> (lrc: String?, translation: String?, romanization: String?) {
        if remoteBridgeOnline {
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
            if let json = await sendJson(method: "POST", path: "/api/lyrics/resolve", payload: body),
               let lyr = json["lyrics"] as? [String: Any] {
                let mainObj = lyr["main"] as? [String: Any]
                let mainText = mainObj?["text"] as? String
                let lrc = mainText ?? (lyr["lrc"] as? String) ?? (lyr["lyric"] as? String)
                let trans = (lyr["translation"] as? String) ?? (lyr["tlyric"] as? String)
                let roman = lyr["romanization"] as? String
                if let lrc, !lrc.isEmpty {
                    return (lrc, trans, roman)
                }
            }
        }
        return await pluginEngine.resolveLyrics(song: song)
    }

    public func fetchComments(song: SongModel, sort: String = "hot") async -> [CommentItemModel] {
        await fetchCommentsWithTotal(song: song, sort: sort).items
    }

    /// 拉取歌曲评论列表与真实总评论数，支持按热门（"hot"）或最新（"latest"）排序。
    public func fetchCommentsWithTotal(song: SongModel, sort: String = "hot") async -> (items: [CommentItemModel], total: Int) {
        let normalizedSort = sort.lowercased() == "latest" ? "latest" : "hot"
        if remoteBridgeOnline {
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
            if let json = await sendJson(method: "POST", path: "/api/comments", payload: body) {
                let rawTotal = (json["total"] as? Int) ?? (json["total"] as? Double).map(Int.init) ?? 0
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
                        timeLabel = DirectHttp.formatCnDate(ms: Int64(timeMs))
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
                if !parsed.isEmpty || rawTotal > 0 {
                    return (parsed, max(rawTotal, parsed.count))
                }
            }
        }
        return await pluginEngine.fetchCommentsWithTotal(song: song, sort: normalizedSort)
    }

    public func checkAppUpdate(currentVersion: String, platform: String = "ios") async -> AppUpdateInfoModel? {
        if remoteBridgeOnline,
           let json = await getJson(path: "/api/app/update?currentVersion=\(encodeQuery(currentVersion))&platform=\(encodeQuery(platform))") {
            let latest = jsonStr(json, "latestVersion")
            if !latest.isEmpty {
                let hasUpdate = (json["hasUpdate"] as? Bool) ?? (PluginZipInstaller.compareSemver(latest, currentVersion) > 0)
                let releaseUrl = jsonStr(json, "releaseUrl")
                let assetUrl = jsonStr(json, "assetUrl")
                let msg = jsonStr(json, "message")
                return AppUpdateInfoModel(
                    currentVersion: currentVersion,
                    latestVersion: latest,
                    hasUpdate: hasUpdate,
                    releaseUrl: releaseUrl.isEmpty ? "https://github.com/Matrtex/Coda-Omni/releases" : releaseUrl,
                    assetUrl: assetUrl.isEmpty ? releaseUrl : assetUrl,
                    message: msg.isEmpty ? (hasUpdate ? "发现新版本 v\(latest)" : "当前已是最新版本 v\(currentVersion)") : msg
                )
            }
        }
        return await pluginEngine.checkGithubReleaseUpdate(currentVersion: currentVersion, platform: platform)
    }

    static func normalizeHttpsImageUrl(_ raw: String?) -> String? {
        DirectHttp.normalizeHttps(raw)
    }

    public func pushSyncSnapshot(likedSongs: [SongModel]) async -> Bool {
        guard remoteBridgeOnline else { return false }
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
        guard remoteBridgeOnline,
              let json = await getJson(path: "/api/sync"),
              let snapshot = json["snapshot"] as? [String: Any],
              let liked = snapshot["likedSongs"] as? [[String: Any]] else {
            return []
        }
        return liked.compactMap { Self.parseSongRow($0, fallbackSource: "sync") }
    }

    func getJson(path: String) async -> [String: Any]? {
        guard !baseUrl.isEmpty, let url = URL(string: "\(baseUrl)\(path)") else { return nil }
        do {
            let (data, resp) = try await session.data(from: url)
            guard (resp as? HTTPURLResponse)?.statusCode == 200 else { return nil }
            return try JSONSerialization.jsonObject(with: data) as? [String: Any]
        } catch {
            return nil
        }
    }

    func sendJsonWithStatus(method: String, path: String, payload: [String: Any], pinnedBaseUrl: String? = nil) async -> (Int, [String: Any])? {
        let target = pinnedBaseUrl ?? baseUrl
        guard !target.isEmpty, target == baseUrl, let url = URL(string: "\(target)\(path)") else { return nil }
        var req = URLRequest(url: url)
        req.httpMethod = method
        if method != "DELETE" || !payload.isEmpty {
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
            req.httpBody = try? JSONSerialization.data(withJSONObject: payload)
        }
        do {
            let delegate = pinnedBaseUrl.map { _ in NoRedirectSessionDelegate() }
            let (data, resp) = try await session.data(for: req, delegate: delegate)
            guard let status = (resp as? HTTPURLResponse)?.statusCode else { return nil }
            let obj = (try? JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
            return (status, obj)
        } catch {
            return nil
        }
    }

    func sendJson(method: String, path: String, payload: [String: Any], pinnedBaseUrl: String? = nil) async -> [String: Any]? {
        guard let (status, obj) = await sendJsonWithStatus(method: method, path: path, payload: payload, pinnedBaseUrl: pinnedBaseUrl),
              (200...299).contains(status) else {
            return nil
        }
        return obj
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
        let artistId = jsonStr(row, "artistId")
        let albumId = jsonStr(row, "albumId").isEmpty ? jsonStr(albumObj, "id") : jsonStr(row, "albumId")
        let extraJson: String? = (row["extra"] as? [String: Any]).flatMap { ex in
            (try? JSONSerialization.data(withJSONObject: ex)).flatMap { String(data: $0, encoding: .utf8) }
        }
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
            quality: quality,
            artistId: artistId,
            albumId: albumId,
            extraJson: extraJson
        )
    }

    func encodeQuery(_ value: String) -> String {
        value.addingPercentEncoding(withAllowedCharacters: .urlQueryAllowed) ?? value
    }
}
