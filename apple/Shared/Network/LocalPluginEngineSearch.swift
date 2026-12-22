// Apple 全端跨平台歌手与专辑多维度聚合搜索扩展：同时支持本机插件沙盒与远程 Bridge（供新发现与搜索页使用）。

import Foundation

extension LocalPluginEngine {
    public func searchArtists(keyword: String, sourceId: String = "aggregate", limit: Int = 14) async -> [ArtistSummaryModel] {
        let kw = keyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return [] }
        let filter = sourceId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let active = await enabledHosts().filter { rec, _ in
            filter.isEmpty || filter == "aggregate"
                || rec.id.lowercased() == filter || rec.sourceId.lowercased() == filter
        }
        var seen = Set<String>()
        var buckets: [[ArtistSummaryModel]] = []
        for (rec, host) in active {
            guard host.hasCapability(sourceId: rec.sourceId, cap: "search@1") else { continue }
            var res = (try? await host.invoke(
                sourceId: rec.sourceId, capability: "search@1", method: "searchArtists", args: [kw, limit, 0]
            )) as? [String: Any]
            if res == nil {
                res = (try? await host.invoke(
                    sourceId: rec.sourceId, capability: "search@1", method: "search",
                    args: [["keyword": kw, "type": "artists", "limit": limit, "offset": 0]]
                )) as? [String: Any]
            }
            guard let res else { continue }
            let rows = (res["items"] as? [[String: Any]]) ?? (res["artists"] as? [[String: Any]]) ?? []
            var list: [ArtistSummaryModel] = []
            for row in rows {
                guard let parsed = Self.parseArtistRow(row, fallbackSource: rec.sourceId, fallbackSourceName: rec.name) else { continue }
                let dedup = "\(parsed.sourceId):\(parsed.id):\(parsed.name.lowercased())"
                if seen.insert(dedup).inserted { list.append(parsed) }
            }
            if !list.isEmpty { buckets.append(list) }
        }
        return Self.interleave(buckets, limit: 28)
    }

    public func searchAlbums(keyword: String, sourceId: String = "aggregate", limit: Int = 16) async -> [AlbumSummaryModel] {
        let kw = keyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return [] }
        let filter = sourceId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let active = await enabledHosts().filter { rec, _ in
            filter.isEmpty || filter == "aggregate"
                || rec.id.lowercased() == filter || rec.sourceId.lowercased() == filter
        }
        var seen = Set<String>()
        var buckets: [[AlbumSummaryModel]] = []
        for (rec, host) in active {
            guard host.hasCapability(sourceId: rec.sourceId, cap: "search@1") else { continue }
            var res = (try? await host.invoke(
                sourceId: rec.sourceId, capability: "search@1", method: "searchAlbums", args: [kw, limit, 0]
            )) as? [String: Any]
            if res == nil {
                res = (try? await host.invoke(
                    sourceId: rec.sourceId, capability: "search@1", method: "search",
                    args: [["keyword": kw, "type": "albums", "limit": limit, "offset": 0]]
                )) as? [String: Any]
            }
            guard let res else { continue }
            let rows = (res["items"] as? [[String: Any]]) ?? (res["albums"] as? [[String: Any]]) ?? []
            var list: [AlbumSummaryModel] = []
            for row in rows {
                guard let parsed = Self.parseAlbumSearchRow(row, fallbackSource: rec.sourceId) else { continue }
                if seen.insert("\(parsed.sourceId):\(parsed.id)").inserted { list.append(parsed) }
            }
            if !list.isEmpty { buckets.append(list) }
        }
        return Self.interleave(buckets, limit: 30)
    }

    static func parseArtistRow(_ row: [String: Any], fallbackSource: String, fallbackSourceName: String = "") -> ArtistSummaryModel? {
        let name = jsonStr(row, "name")
        guard !name.isEmpty else { return nil }
        let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init) ?? ""
        let rawAv = jsonStr(row, "avatarUrl").isEmpty
            ? (jsonStr(row, "coverUrl").isEmpty ? jsonStr(row, "picUrl") : jsonStr(row, "coverUrl"))
            : jsonStr(row, "avatarUrl")
        let sid = jsonStr(row, "sourceId").isEmpty ? fallbackSource : jsonStr(row, "sourceId")
        let sname = jsonStr(row, "sourceName").isEmpty ? fallbackSourceName : jsonStr(row, "sourceName")
        return ArtistSummaryModel(
            id: id,
            sourceId: sid,
            sourceName: sname,
            name: name,
            avatarUrl: DirectHttp.normalizeHttps(rawAv),
            musicSize: jsonInt(row, "musicSize"),
            albumSize: jsonInt(row, "albumSize")
        )
    }

    static func parseAlbumSearchRow(_ row: [String: Any], fallbackSource: String) -> AlbumSummaryModel? {
        let id = (row["id"] as? String) ?? (row["id"] as? Int).map(String.init) ?? ""
        let name = jsonStr(row, "name").isEmpty ? jsonStr(row, "title") : jsonStr(row, "name")
        guard !id.isEmpty, !name.isEmpty else { return nil }
        let sid = jsonStr(row, "sourceId").isEmpty ? fallbackSource : jsonStr(row, "sourceId")
        var artistName = jsonStr(row, "artistName")
        if artistName.isEmpty {
            if let arr = row["artists"] as? [[String: Any]] {
                artistName = arr.compactMap { $0["name"] as? String }.filter { !$0.isEmpty }.joined(separator: " / ")
            } else if let str = row["artists"] as? String {
                artistName = str
            } else if let ar = row["artist"] as? [String: Any] {
                artistName = jsonStr(ar, "name")
            }
        }
        let rawCover = jsonStr(row, "coverUrl").isEmpty ? jsonStr(row, "picUrl") : jsonStr(row, "coverUrl")
        return AlbumSummaryModel(
            id: id,
            sourceId: sid,
            name: name,
            artistName: artistName.isEmpty ? "未知歌手" : artistName,
            coverUrl: DirectHttp.normalizeHttps(rawCover),
            publishDate: jsonStr(row, "publishDate"),
            trackCount: jsonInt(row, "trackCount"),
            artistId: jsonStr(row, "artistId")
        )
    }
}

extension BridgeClient {
    public func aggregateSearchArtists(keyword: String, sourceId: String = "aggregate") async -> [ArtistSummaryModel] {
        if remoteBridgeOnline {
            var body: [String: Any] = ["keyword": keyword, "type": "artists", "limit": 14, "offset": 0]
            if !sourceId.isEmpty && sourceId != "aggregate" { body["sourceIds"] = [sourceId] }
            if let json = await sendJson(method: "POST", path: "/api/aggregate/search", payload: body),
               let buckets = json["results"] as? [[String: Any]] {
                var seen = Set<String>()
                var out: [ArtistSummaryModel] = []
                for b in buckets {
                    let sid = jsonStr(b, "sourceId").isEmpty ? "plugin" : jsonStr(b, "sourceId")
                    let sname = jsonStr(b, "sourceName")
                    for row in (b["items"] as? [[String: Any]]) ?? [] {
                        if let parsed = LocalPluginEngine.parseArtistRow(row, fallbackSource: sid, fallbackSourceName: sname),
                           seen.insert("\(parsed.sourceId):\(parsed.id):\(parsed.name.lowercased())").inserted {
                            out.append(parsed)
                        }
                    }
                }
                if !out.isEmpty { return out }
            }
        }
        return await pluginEngine.searchArtists(keyword: keyword, sourceId: sourceId)
    }

    public func aggregateSearchAlbums(keyword: String, sourceId: String = "aggregate") async -> [AlbumSummaryModel] {
        if remoteBridgeOnline {
            var body: [String: Any] = ["keyword": keyword, "type": "albums", "limit": 16, "offset": 0]
            if !sourceId.isEmpty && sourceId != "aggregate" { body["sourceIds"] = [sourceId] }
            if let json = await sendJson(method: "POST", path: "/api/aggregate/search", payload: body),
               let buckets = json["results"] as? [[String: Any]] {
                var seen = Set<String>()
                var out: [AlbumSummaryModel] = []
                for b in buckets {
                    let sid = jsonStr(b, "sourceId").isEmpty ? "plugin" : jsonStr(b, "sourceId")
                    for row in (b["items"] as? [[String: Any]]) ?? [] {
                        if let parsed = LocalPluginEngine.parseAlbumSearchRow(row, fallbackSource: sid),
                           seen.insert("\(parsed.sourceId):\(parsed.id)").inserted {
                            out.append(parsed)
                        }
                    }
                }
                if !out.isEmpty { return out }
            }
        }
        return await pluginEngine.searchAlbums(keyword: keyword, sourceId: sourceId)
    }
}
