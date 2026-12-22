// Apple 全端 BridgeClient 推荐数据包、歌单/专辑/歌手详情与插件中心按需下载目录扩展。

import Foundation

extension BridgeClient {
    public func fetchSourceLibraryLikedSongs(sourceId: String) async -> [SongModel] {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            if let json = await getJson(path: "/api/sources/\(encoded)/library"),
               let rows = json["likedSongs"] as? [[String: Any]] {
                return rows.compactMap { Self.parseSongRow($0, fallbackSource: sourceId) }
            }
        }
        return await pluginEngine.fetchSourceLibrary(sourceId: sourceId).liked
    }

    /// 拉取指定平台当前账号已同步的个人歌单列表（支持本机插件引擎与可选 Bridge）。
    public func fetchSourcePlaylists(sourceId: String) async -> [PlaylistSummaryModel] {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            if let json = await getJson(path: "/api/sources/\(encoded)/library"),
               let rows = json["playlists"] as? [[String: Any]] {
                return rows.compactMap { Self.parsePlaylistRow($0, fallbackSource: sourceId) }
            }
        }
        return await pluginEngine.fetchSourceLibrary(sourceId: sourceId).playlists
    }

    /// 拉取首页聚合推荐完整数据包（精选曲目、专属/推荐歌单、热门新碟唱片）。
    public func fetchRecommendBundle(pluginId: String = "") async -> RecommendBundleModel {
        let normalized = pluginId.trimmingCharacters(in: .whitespacesAndNewlines)
        if remoteBridgeOnline {
            let query = (normalized.isEmpty || normalized == "aggregate") ? "" : "?pluginId=\(encodeQuery(normalized))"
            if let json = await getJson(path: "/api/recommend\(query)") {
                let fallbackSource = (normalized.isEmpty || normalized == "aggregate") ? "bridge" : normalized
                let trackRows = (json["tracks"] as? [[String: Any]]) ?? []
                let playlistRows = (json["playlists"] as? [[String: Any]]) ?? []
                let albumRows = (json["albums"] as? [[String: Any]]) ?? []
                let tracks = trackRows.compactMap { Self.parseSongRow($0, fallbackSource: fallbackSource) }
                let playlists = playlistRows.compactMap { Self.parsePlaylistRow($0, fallbackSource: fallbackSource) }
                let albums = albumRows.compactMap { Self.parseAlbumRow($0, fallbackSource: fallbackSource) }
                if !tracks.isEmpty || !playlists.isEmpty || !albums.isEmpty {
                    return RecommendBundleModel(tracks: tracks, playlists: playlists, albums: albums)
                }
            }
        }
        return await pluginEngine.fetchRecommendBundle(pluginId: normalized)
    }

    /// 拉取歌单曲目详情列表。
    public func fetchPlaylistDetail(sourceId: String, playlistId: String, name: String = "") async -> [SongModel] {
        if remoteBridgeOnline {
            let body: [String: Any] = ["sourceId": sourceId, "kind": "playlist", "id": playlistId, "name": name]
            if let json = await sendJson(method: "POST", path: "/api/detail", payload: body),
               let detail = json["detail"] as? [String: Any] {
                let rows = (detail["tracks"] as? [[String: Any]]) ?? (detail["songs"] as? [[String: Any]]) ?? []
                let parsed = rows.compactMap { Self.parseSongRow($0, fallbackSource: sourceId) }
                if !parsed.isEmpty { return parsed }
            }
        }
        return await pluginEngine.fetchPlaylistDetail(sourceId: sourceId, playlistId: playlistId)
    }

    /// 拉取专辑曲目详情列表。
    public func fetchAlbumDetail(sourceId: String, albumId: String, name: String = "", artist: String = "") async -> [SongModel] {
        if remoteBridgeOnline {
            let body: [String: Any] = ["sourceId": sourceId, "kind": "album", "id": albumId, "name": name, "artist": artist]
            if let json = await sendJson(method: "POST", path: "/api/detail", payload: body),
               let detail = json["detail"] as? [String: Any] {
                let rows = (detail["songs"] as? [[String: Any]]) ?? (detail["tracks"] as? [[String: Any]]) ?? []
                let fallbackCover = Self.normalizeHttpsImageUrl((detail["coverUrl"] as? String) ?? (detail["cover"] as? String))
                let fallbackAlbum = (detail["name"] as? String) ?? name
                let parsed: [SongModel] = rows.compactMap { row in
                    guard let song = Self.parseSongRow(row, fallbackSource: sourceId) else { return nil }
                    return SongModel(
                        id: song.id,
                        sourceId: song.sourceId,
                        title: song.title,
                        artistText: song.artistText,
                        albumName: song.albumName.isEmpty ? fallbackAlbum : song.albumName,
                        durationMs: song.durationMs,
                        coverUrl: song.coverUrl ?? fallbackCover,
                        audioUrl: song.audioUrl,
                        localFileUrl: song.localFileUrl,
                        quality: song.quality,
                        artistId: song.artistId,
                        albumId: song.albumId,
                        extraJson: song.extraJson
                    )
                }
                if !parsed.isEmpty { return parsed }
            }
        }
        return await pluginEngine.fetchAlbumDetail(sourceId: sourceId, albumId: albumId, name: name, artist: artist)
    }

    /// 拉取歌手主页详情（头像、简介、热门曲目与专辑列表）。
    public func fetchArtistDetail(sourceId: String, artistId: String, name: String) async -> ArtistDetailModel? {
        if remoteBridgeOnline {
            let body: [String: Any] = ["sourceId": sourceId, "kind": "artist", "id": artistId, "name": name]
            if let json = await sendJson(method: "POST", path: "/api/detail", payload: body),
               let detail = json["detail"] as? [String: Any] {
                let hotRows = (detail["hotSongs"] as? [[String: Any]]) ?? (detail["songs"] as? [[String: Any]]) ?? []
                let albRows = (detail["albums"] as? [[String: Any]]) ?? []
                let hotSongs = hotRows.compactMap { Self.parseSongRow($0, fallbackSource: sourceId) }
                let albums = albRows.compactMap { Self.parseAlbumRow($0, fallbackSource: sourceId) }
                if !hotSongs.isEmpty || !albums.isEmpty {
                    return ArtistDetailModel(
                        id: jsonStr(detail, "id").isEmpty ? artistId : jsonStr(detail, "id"),
                        sourceId: sourceId,
                        name: jsonStr(detail, "name").isEmpty ? name : jsonStr(detail, "name"),
                        avatarUrl: Self.normalizeHttpsImageUrl((detail["avatarUrl"] as? String) ?? (detail["coverUrl"] as? String)),
                        briefDesc: jsonStr(detail, "briefDesc").isEmpty ? jsonStr(detail, "description") : jsonStr(detail, "briefDesc"),
                        musicSize: jsonInt(detail, "musicSize", fallback: hotSongs.count),
                        albumSize: jsonInt(detail, "albumSize", fallback: albums.count),
                        hotSongs: hotSongs,
                        albums: albums
                    )
                }
            }
        }
        return await pluginEngine.fetchArtistDetail(sourceId: sourceId, artistId: artistId, name: name)
    }

    public func fetchBootstrap(refresh: Bool = false) async -> BootstrapCatalogResult {
        if remoteBridgeOnline {
            let path = refresh ? "/api/bootstrap?refresh=1" : "/api/bootstrap"
            if let json = await getJson(path: path) {
                return parseBootstrapJson(json)
            }
        }
        return await pluginEngine.fetchBootstrap(refresh: refresh)
    }

    public func setBootstrapConfig(repoUrl: String, reset: Bool = false) async -> BootstrapCatalogResult? {
        if remoteBridgeOnline {
            guard let json = await sendJson(method: "POST", path: "/api/bootstrap/config", payload: ["repoUrl": repoUrl, "reset": reset]) else {
                return nil
            }
            return parseBootstrapJson(json)
        }
        return try? await pluginEngine.setBootstrapConfig(repoUrl: repoUrl, reset: reset)
    }

    public func connectBootstrapPlatforms(ids: [String], force: Bool = false, acceptDisclaimer: Bool = false) async -> Int {
        if remoteBridgeOnline {
            guard let json = await sendJson(
                method: "POST",
                path: "/api/bootstrap/connect",
                payload: ["ids": ids, "force": force, "acceptDisclaimer": acceptDisclaimer]
            ),
                  let installed = json["installed"] as? [String] else {
                return 0
            }
            return installed.count
        }
        let (installed, _) = await pluginEngine.downloadBootstrapPlatforms(ids: ids, force: force, acceptDisclaimer: acceptDisclaimer)
        return installed.count
    }

    public func fetchPluginRepo(url: String) async -> (name: String, items: [PluginRepoEntry])? {
        if remoteBridgeOnline {
            _ = await sendJson(method: "POST", path: "/api/plugin-repos", payload: ["url": url])
            guard let json = await getJson(path: "/api/plugin-repos/fetch?url=\(encodeQuery(url))"),
                  let feed = json["feed"] as? [String: Any] else {
                return nil
            }
            let name = (feed["name"] as? String) ?? "插件源"
            let rows = (feed["plugins"] as? [[String: Any]]) ?? []
            let items = rows.compactMap { row -> PluginRepoEntry? in
                guard let dl = row["url"] as? String, !dl.isEmpty else { return nil }
                return PluginRepoEntry(
                    id: (row["id"] as? String) ?? dl,
                    name: (row["name"] as? String) ?? "未命名平台",
                    version: (row["version"] as? String) ?? "1.0.0",
                    description: (row["description"] as? String) ?? "",
                    url: dl,
                    sha256: row["sha256"] as? String,
                    installed: false
                )
            }
            return (name, items)
        }
        if let cat = try? await PluginZipInstaller.fetchHubCatalog(pluginEngine.storage, rawRepoUrl: url) {
            return (cat.catalogName, cat.items)
        }
        return nil
    }

    private func parseBootstrapJson(_ json: [String: Any]) -> BootstrapCatalogResult {
        let configured = (json["configured"] as? Bool) ?? false
        let repoUrl = jsonStr(json, "repoUrl")
        let name = (json["catalogName"] as? String) ?? "社区扩展目录"
        let discoveryMode = jsonStr(json, "discoveryMode").isEmpty ? (repoUrl.isEmpty ? "community" : "custom") : jsonStr(json, "discoveryMode")
        let disclaimerAccepted = (json["disclaimerAccepted"] as? Bool) ?? false
        let rows = (json["availablePlatforms"] as? [[String: Any]]) ?? []
        let items = rows.compactMap { row -> PluginRepoEntry? in
            guard let dl = row["url"] as? String, !dl.isEmpty else { return nil }
            let rawIcon = row["iconUrl"] as? String
            let fullIcon = rawIcon.map { $0.hasPrefix("/") ? "\(baseUrl)\($0)" : $0 }
            return PluginRepoEntry(
                id: (row["id"] as? String) ?? dl,
                name: (row["name"] as? String) ?? "未命名平台",
                shortName: (row["shortName"] as? String) ?? (row["name"] as? String) ?? "平台",
                version: (row["version"] as? String) ?? "1.0.0",
                installedVersion: jsonStr(row, "installedVersion"),
                description: (row["description"] as? String) ?? "按需下载至本地沙盒运行",
                brandColor: jsonStr(row, "brandColor").isEmpty ? "#5E9EFF" : jsonStr(row, "brandColor"),
                glyph: jsonStr(row, "glyph").isEmpty ? "♪" : jsonStr(row, "glyph"),
                iconUrl: fullIcon,
                authBadges: (row["authBadges"] as? [String]) ?? [],
                url: dl,
                sha256: row["sha256"] as? String,
                installed: (row["installed"] as? Bool) ?? false,
                updateAvailable: (row["updateAvailable"] as? Bool) ?? false,
                enabled: (row["enabled"] as? Bool) ?? false
            )
        }
        return BootstrapCatalogResult(
            configured: configured,
            repoUrl: repoUrl,
            catalogName: name,
            items: items,
            discoveryMode: discoveryMode,
            disclaimerAccepted: disclaimerAccepted
        )
    }

    private static func parsePlaylistRow(_ row: [String: Any], fallbackSource: String) -> PlaylistSummaryModel? {
        guard let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init), !id.isEmpty else { return nil }
        let name = (row["name"] as? String) ?? (row["title"] as? String) ?? ""
        guard !name.isEmpty else { return nil }
        let srcId = (row["sourceId"] as? String) ?? fallbackSource
        let srcName = (row["sourceName"] as? String) ?? srcId
        let shortName = (row["shortName"] as? String) ?? srcName
        let rawCover = (row["coverUrl"] as? String) ?? (row["cover"] as? String)
        let copywriter = (row["copywriter"] as? String) ?? (row["description"] as? String) ?? ""
        let count = (row["trackCount"] as? Int) ?? (row["trackCount"] as? Double).map(Int.init) ?? 0
        let personalized = (row["isPersonalized"] as? Bool) ?? false
        let subscribed = (row["isSubscribed"] as? Bool) ?? (row["subscribed"] as? Bool) ?? false
        let groupName = (row["groupName"] as? String) ?? (subscribed ? "收藏的歌单" : "创建的歌单")
        return PlaylistSummaryModel(
            id: id,
            sourceId: srcId,
            sourceName: srcName,
            shortName: shortName,
            sourceOrder: jsonInt(row, "sourceOrder", fallback: 100),
            name: name,
            coverUrl: Self.normalizeHttpsImageUrl(rawCover),
            copywriter: copywriter,
            trackCount: count,
            isPersonalized: personalized,
            groupName: groupName,
            isSubscribed: subscribed
        )
    }

    private static func parseAlbumRow(_ row: [String: Any], fallbackSource: String) -> AlbumSummaryModel? {
        guard let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init), !id.isEmpty else { return nil }
        let name = (row["name"] as? String) ?? (row["title"] as? String) ?? ""
        guard !name.isEmpty else { return nil }
        let srcId = (row["sourceId"] as? String) ?? fallbackSource
        let directArtist = (row["artistName"] as? String) ?? ""
        let artistName = directArtist.isEmpty ? Self.extractArtistText(row["artists"] ?? row["artist"]) : directArtist
        let rawCover = (row["coverUrl"] as? String) ?? (row["cover"] as? String)
        let publishDate = (row["publishDate"] as? String) ?? ""
        let count = (row["trackCount"] as? Int) ?? (row["trackCount"] as? Double).map(Int.init) ?? 0
        return AlbumSummaryModel(
            id: id,
            sourceId: srcId,
            name: name,
            artistName: artistName,
            coverUrl: Self.normalizeHttpsImageUrl(rawCover),
            publishDate: publishDate,
            trackCount: count,
            artistId: jsonStr(row, "artistId")
        )
    }

    private static func extractArtistText(_ raw: Any?) -> String {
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
}
