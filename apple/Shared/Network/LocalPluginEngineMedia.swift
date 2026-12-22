// Apple 全端本地纯插件引擎媒体编排：多插件推荐穿插、搜索、试听跨源匹配完整版、歌词/热评与详情调度。

import Foundation

extension LocalPluginEngine {
    public func fetchRecommendBundle(pluginId: String = "") async -> RecommendBundleModel {
        let filter = pluginId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let active = await enabledHosts().filter { rec, _ in
            filter.isEmpty || filter == "aggregate"
                || rec.id.lowercased() == filter || rec.sourceId.lowercased() == filter
        }
        guard !active.isEmpty else { return .empty }

        var trackBuckets: [[SongModel]] = []
        var personalPlaylists: [PlaylistSummaryModel] = []
        var publicPlaylistBuckets: [[PlaylistSummaryModel]] = []
        var albumBuckets: [[AlbumSummaryModel]] = []

        for (rec, host) in active {
            var res: [String: Any]?
            if host.hasCapability(sourceId: rec.sourceId, cap: "recommendations@1") {
                res = (try? await host.invoke(sourceId: rec.sourceId, capability: "recommendations@1", method: "getRecommendations")) as? [String: Any]
            } else if host.hasCapability(sourceId: rec.sourceId, cap: "explore@1") {
                res = (try? await host.invoke(sourceId: rec.sourceId, capability: "explore@1", method: "getRecommend")) as? [String: Any]
            } else if host.hasCapability(sourceId: rec.sourceId, cap: "recommend@1") {
                res = (try? await host.invoke(sourceId: rec.sourceId, capability: "recommend@1", method: "getHome")) as? [String: Any]
            }
            guard let res else { continue }
            let rawTracks = (res["songs"] as? [[String: Any]]) ?? (res["tracks"] as? [[String: Any]]) ?? []
            let tracks = rawTracks.compactMap { parsePluginSong($0, rec: rec) }.shuffled()
            if !tracks.isEmpty { trackBuckets.append(tracks) }

            let pls = ((res["playlists"] as? [[String: Any]]) ?? []).compactMap { parsePluginPlaylist($0, rec: rec) }
            let pers = pls.filter(\.isPersonalized)
            let pub = pls.filter { !$0.isPersonalized }.shuffled()
            personalPlaylists.append(contentsOf: pers)
            if !pub.isEmpty { publicPlaylistBuckets.append(pub) }

            let albs = ((res["albums"] as? [[String: Any]]) ?? []).compactMap { parsePluginAlbum($0, rec: rec) }.shuffled()
            if !albs.isEmpty { albumBuckets.append(albs) }
        }

        let mergedTracks = Self.interleave(trackBuckets, limit: 48)
        let mergedPlaylists = personalPlaylists + Self.interleave(publicPlaylistBuckets, limit: 36)
        let mergedAlbums = Self.interleave(albumBuckets, limit: 30)
        return RecommendBundleModel(tracks: mergedTracks, playlists: mergedPlaylists, albums: mergedAlbums)
    }

    public func fetchHotSearchKeywords(sourceId: String = "aggregate") async -> [String] {
        let filter = sourceId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let active = await enabledHosts().filter { rec, _ in
            filter.isEmpty || filter == "aggregate"
                || rec.id.lowercased() == filter || rec.sourceId.lowercased() == filter
        }
        var seen = Set<String>()
        var out: [String] = []
        for (rec, host) in active {
            guard host.hasCapability(sourceId: rec.sourceId, cap: "explore@1"),
                  let raw = try? await host.invoke(sourceId: rec.sourceId, capability: "explore@1", method: "getHotKeywords") else {
                continue
            }
            let arr = (raw as? [Any]) ?? ((raw as? [String: Any])?["keywords"] as? [Any]) ?? []
            for item in arr {
                let kw = (item as? String) ?? jsonStr(item as? [String: Any], "keyword")
                let clean = kw.trimmingCharacters(in: .whitespacesAndNewlines)
                if !clean.isEmpty && seen.insert(clean).inserted {
                    out.append(clean)
                }
            }
        }
        return out.shuffled()
    }

    public func searchSongs(keyword: String, sourceId: String = "aggregate", limit: Int = 25) async -> [SongModel] {
        let kw = keyword.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !kw.isEmpty else { return [] }
        let filter = sourceId.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let active = await enabledHosts().filter { rec, _ in
            filter.isEmpty || filter == "aggregate"
                || rec.id.lowercased() == filter || rec.sourceId.lowercased() == filter
        }
        var buckets: [[SongModel]] = []
        for (rec, host) in active {
            guard host.hasCapability(sourceId: rec.sourceId, cap: "search@1") else { continue }
            let res = ((try? await host.invoke(
                sourceId: rec.sourceId,
                capability: "search@1",
                method: "searchSongs",
                args: [kw, limit, 0]
            )) as? [String: Any]) ?? ((try? await host.invoke(
                sourceId: rec.sourceId,
                capability: "search@1",
                method: "search",
                args: [["keyword": kw, "type": "songs", "limit": limit, "offset": 0]]
            )) as? [String: Any])
            guard let res else { continue }
            let rows = (res["items"] as? [[String: Any]]) ?? (res["songs"] as? [[String: Any]]) ?? []
            let songs = rows.compactMap { parsePluginSong($0, rec: rec) }
            if !songs.isEmpty { buckets.append(songs) }
        }
        return Self.interleave(buckets, limit: 60)
    }

    private func invokeAudioSource(
        host: JscPluginHost,
        sourceId: String,
        song: SongModel,
        quality: String
    ) async -> [String: Any]? {
        let dict = songToPluginDict(song)
        let order = ["standard", "higher", "exhigh", "lossless", "hires", "jymaster"]
        let idx = order.firstIndex(of: quality) ?? 3
        var tiers = [quality]
        for i in stride(from: idx - 1, through: 0, by: -1) where order[i] != quality {
            tiers.append(order[i])
        }
        for tier in tiers {
            if let r = (try? await host.invoke(sourceId: sourceId, capability: "playback.audio@1", method: "getAudioSource", args: [dict, tier])) as? [String: Any],
               !jsonStr(r, "url").isEmpty {
                return r
            }
            if let r = (try? await host.invoke(sourceId: sourceId, capability: "playback.audio@1", method: "resolveAudio", args: [dict, tier])) as? [String: Any],
               !jsonStr(r, "url").isEmpty {
                return r
            }
        }
        return nil
    }

    public func resolveAudio(song: SongModel, quality: String = "lossless") async -> ResolvedAudioResult? {
        var primary: ResolvedAudioResult?
        if let (rec, host) = await findHost(forSource: song.sourceId),
           host.hasCapability(sourceId: rec.sourceId, cap: "playback.audio@1"),
           let res = await invokeAudioSource(host: host, sourceId: rec.sourceId, song: song, quality: quality) {
            let url = jsonStr(res, "url")
            if !url.isEmpty {
                let q = jsonStr(res, "quality").isEmpty ? quality : jsonStr(res, "quality")
                let br = (res["bitrate"] as? Double) ?? (res["bitrate"] as? Int).map(Double.init)
                let hdrs = (res["headers"] as? [String: String]) ?? [:]
                let isTrial = (res["isTrial"] as? Bool) ?? (res["trial"] as? Bool) ?? false
                primary = ResolvedAudioResult(
                    url: url,
                    qualityLabel: MusicFormatters.formatQualityLabel(quality: q, bitrate: br),
                    headers: hdrs,
                    isTrial: isTrial
                )
            }
        }

        if let p = primary, !p.isTrial {
            return p
        }

        // 仅试听片段或原平台不可播时，自动跨其余已下载插件匹配完整音源
        if let matched = await crossPluginFullAudio(for: song, quality: quality) {
            return matched
        }
        if let p = primary { return p }
        if let preview = song.previewUrl, !preview.isEmpty {
            return ResolvedAudioResult(url: preview, qualityLabel: "试听预览", headers: [:], isTrial: true)
        }
        return nil
    }

    private func crossPluginFullAudio(for song: SongModel, quality: String) async -> ResolvedAudioResult? {
        let query = "\(song.title) \(song.artistText.split(separator: "/").first.map(String.init) ?? "")".trimmingCharacters(in: .whitespaces)
        guard !query.isEmpty else { return nil }
        let targetTitle = Self.normalizeMatchKey(song.title)
        let others = await enabledHosts().filter { rec, _ in rec.sourceId.lowercased() != song.sourceId.lowercased() }

        for (rec, host) in others {
            guard host.hasCapability(sourceId: rec.sourceId, cap: "search@1"),
                  host.hasCapability(sourceId: rec.sourceId, cap: "playback.audio@1") else { continue }
            let sRes = ((try? await host.invoke(
                sourceId: rec.sourceId,
                capability: "search@1",
                method: "searchSongs",
                args: [query, 6, 0]
            )) as? [String: Any]) ?? ((try? await host.invoke(
                sourceId: rec.sourceId,
                capability: "search@1",
                method: "search",
                args: [["keyword": query, "type": "songs", "limit": 6, "offset": 0]]
            )) as? [String: Any])
            guard let sRes else { continue }
            let rows = (sRes["items"] as? [[String: Any]]) ?? (sRes["songs"] as? [[String: Any]]) ?? []
            let candidates = rows.compactMap { parsePluginSong($0, rec: rec) }
            guard let best = candidates.first(where: { Self.normalizeMatchKey($0.title) == targetTitle }) ?? candidates.first else { continue }
            guard let aRes = await invokeAudioSource(host: host, sourceId: rec.sourceId, song: best, quality: quality) else { continue }
            let url = jsonStr(aRes, "url")
            let isTrial = (aRes["isTrial"] as? Bool) ?? (aRes["trial"] as? Bool) ?? false
            if !url.isEmpty && !isTrial {
                let q = jsonStr(aRes, "quality").isEmpty ? quality : jsonStr(aRes, "quality")
                let br = (aRes["bitrate"] as? Double) ?? (aRes["bitrate"] as? Int).map(Double.init)
                let hdrs = (aRes["headers"] as? [String: String]) ?? [:]
                return ResolvedAudioResult(
                    url: url,
                    qualityLabel: "\(MusicFormatters.formatQualityLabel(quality: q, bitrate: br)) · 跨源完整版",
                    headers: hdrs,
                    isTrial: false
                )
            }
        }
        return nil
    }

    public func resolveLyrics(song: SongModel) async -> (lrc: String?, translation: String?, romanization: String?) {
        if let (rec, host) = await findHost(forSource: song.sourceId),
           host.hasCapability(sourceId: rec.sourceId, cap: "lyrics@1"),
           let res = (try? await host.invoke(
               sourceId: rec.sourceId,
               capability: "lyrics@1",
               method: "getLyrics",
               args: [songToPluginDict(song)]
           )) as? [String: Any] {
            let mainObj = res["main"] as? [String: Any]
            let main = !jsonStr(mainObj, "text").isEmpty
                ? jsonStr(mainObj, "text")
                : (!jsonStr(res, "lrc").isEmpty ? jsonStr(res, "lrc") : jsonStr(res, "lyric"))
            let trans = !jsonStr(res, "translation").isEmpty ? jsonStr(res, "translation") : jsonStr(res, "tlyric")
            let roman = jsonStr(res, "romanization")
            if !main.isEmpty {
                return (main, trans.isEmpty ? nil : trans, roman.isEmpty ? nil : roman)
            }
        }
        return await fetchLrclibFallback(song: song)
    }

    private func fetchLrclibFallback(song: SongModel) async -> (String?, String?, String?) {
        let title = song.title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty else { return (nil, nil, nil) }
        let artist = song.artistText.split(separator: "/").first.map { String($0).trimmingCharacters(in: .whitespaces) } ?? ""
        let url = "https://lrclib.net/api/search?track_name=\(DirectHttp.urlEncode(title))&artist_name=\(DirectHttp.urlEncode(artist))"
        guard let resp = await DirectHttp.get(url, timeout: 8),
              let arr = (try? JSONSerialization.jsonObject(with: resp.data)) as? [[String: Any]] else {
            return (nil, nil, nil)
        }
        for row in arr {
            let synced = jsonStr(row, "syncedLyrics")
            if !synced.isEmpty { return (synced, nil, nil) }
        }
        if let first = arr.first {
            let plain = jsonStr(first, "plainLyrics")
            if !plain.isEmpty { return (plain, nil, nil) }
        }
        return (nil, nil, nil)
    }

    public func fetchCommentsWithTotal(song: SongModel, sort: String = "hot") async -> (items: [CommentItemModel], total: Int) {
        let normSort = sort.lowercased() == "latest" ? "latest" : "hot"
        if let (rec, host) = await findHost(forSource: song.sourceId) {
            if let parsed = await invokeComments(host: host, sourceId: rec.sourceId, song: song, sort: normSort),
               !parsed.items.isEmpty || parsed.total > 0 {
                return parsed
            }
        }
        let query = "\(song.title) \(song.artistText.split(separator: "/").first.map(String.init) ?? "")".trimmingCharacters(in: .whitespaces)
        if !query.isEmpty {
            for (rec, host) in await enabledHosts() where rec.sourceId.lowercased() != song.sourceId.lowercased() {
                let hasCmt = host.hasCapability(sourceId: rec.sourceId, cap: "coda.comments@1")
                    || host.hasCapability(sourceId: rec.sourceId, cap: "comments@1")
                if !hasCmt || !host.hasCapability(sourceId: rec.sourceId, cap: "search@1") { continue }
                if let cand = await searchSongs(keyword: query, sourceId: rec.sourceId, limit: 3).first,
                   let parsed = await invokeComments(host: host, sourceId: rec.sourceId, song: cand, sort: normSort),
                   !parsed.items.isEmpty {
                    return parsed
                }
            }
        }
        return ([], 0)
    }

    private func invokeComments(
        host: JscPluginHost,
        sourceId: String,
        song: SongModel,
        sort: String
    ) async -> (items: [CommentItemModel], total: Int)? {
        let dict = songToPluginDict(song)
        let res: [String: Any]?
        if host.hasCapability(sourceId: sourceId, cap: "coda.comments@1") {
            res = (try? await host.invoke(sourceId: sourceId, capability: "coda.comments@1", method: "getComments", args: [dict, sort, 0, 25])) as? [String: Any]
        } else if host.hasCapability(sourceId: sourceId, cap: "comments@1") {
            res = ((try? await host.invoke(sourceId: sourceId, capability: "comments@1", method: "getSongComments", args: [dict, 25, 0])) as? [String: Any])
                ?? ((try? await host.invoke(sourceId: sourceId, capability: "comments@1", method: "getComments", args: [dict, ["sort": sort, "limit": 25, "offset": 0]])) as? [String: Any])
        } else {
            return nil
        }
        return res.map { parseCommentsDict($0) }
    }

    public func fetchSourceLibrary(sourceId: String) async -> (playlists: [PlaylistSummaryModel], liked: [SongModel]) {
        guard let (rec, host) = await findHost(forSource: sourceId),
              host.hasCapability(sourceId: rec.sourceId, cap: "library@1"),
              let res = (try? await host.invoke(sourceId: rec.sourceId, capability: "library@1", method: "getUserLibrary")) as? [String: Any] else {
            return ([], [])
        }
        let pls = ((res["playlists"] as? [[String: Any]]) ?? []).compactMap { parsePluginPlaylist($0, rec: rec) }
        let liked = ((res["likedSongs"] as? [[String: Any]]) ?? []).compactMap { parsePluginSong($0, rec: rec) }
        return (pls, liked)
    }

    private func invokeCatalogDetail(
        host: JscPluginHost,
        sourceId: String,
        method: String,
        legacyCap: String,
        entity: [String: Any],
        legacyArgs: [Any]
    ) async -> [String: Any]? {
        if host.hasCapability(sourceId: sourceId, cap: "catalog@1"),
           let r = (try? await host.invoke(sourceId: sourceId, capability: "catalog@1", method: method, args: [entity])) as? [String: Any] {
            return r
        }
        if host.hasCapability(sourceId: sourceId, cap: "detail@1"),
           let r = (try? await host.invoke(sourceId: sourceId, capability: "detail@1", method: method, args: legacyArgs)) as? [String: Any] {
            return r
        }
        if host.hasCapability(sourceId: sourceId, cap: legacyCap),
           let r = (try? await host.invoke(sourceId: sourceId, capability: legacyCap, method: method, args: [entity["id"] ?? ""])) as? [String: Any] {
            return r
        }
        return nil
    }

    private func resolveCatalogAcrossSources(
        sourceId: String,
        id: String,
        method: String,
        legacyCap: String,
        name: String,
        artist: String = "",
        allowCrossFallback: Bool
    ) async -> (InstalledLocalPlugin, [String: Any])? {
        func buildArgs(_ sid: String, _ eid: String) -> ([String: Any], [Any]) {
            var entity: [String: Any] = ["id": eid, "sourceId": sid]
            if !name.isEmpty { entity["name"] = name }
            if !artist.isEmpty { entity["artist"] = artist }
            let legacy: [Any] = (name.isEmpty && artist.isEmpty) ? [eid] : [eid, ["name": name, "artist": artist]]
            return (entity, legacy)
        }
        if let (rec, host) = await findHost(forSource: sourceId) {
            let (entity, legacy) = buildArgs(rec.sourceId, id)
            if let res = await invokeCatalogDetail(host: host, sourceId: rec.sourceId, method: method, legacyCap: legacyCap, entity: entity, legacyArgs: legacy) {
                return (rec, res)
            }
        }
        if allowCrossFallback && !name.isEmpty {
            for (rec, host) in await enabledHosts() where rec.sourceId.lowercased() != sourceId.lowercased() {
                let (entity, legacy) = buildArgs(rec.sourceId, "")
                if let res = await invokeCatalogDetail(host: host, sourceId: rec.sourceId, method: method, legacyCap: legacyCap, entity: entity, legacyArgs: legacy) {
                    return (rec, res)
                }
            }
        }
        return nil
    }

    public func fetchPlaylistDetail(sourceId: String, playlistId: String) async -> [SongModel] {
        guard let (rec, res) = await resolveCatalogAcrossSources(
            sourceId: sourceId, id: playlistId, method: "getPlaylistDetail", legacyCap: "playlist@1", name: "", allowCrossFallback: false
        ) else { return [] }
        let rows = (res["tracks"] as? [[String: Any]]) ?? (res["songs"] as? [[String: Any]]) ?? []
        return rows.compactMap { parsePluginSong($0, rec: rec) }
    }

    public func fetchAlbumDetail(sourceId: String, albumId: String, name: String = "", artist: String = "") async -> [SongModel] {
        guard let (rec, res) = await resolveCatalogAcrossSources(
            sourceId: sourceId, id: albumId, method: "getAlbumDetail", legacyCap: "album@1", name: name, artist: artist, allowCrossFallback: true
        ) else { return [] }
        let rows = (res["songs"] as? [[String: Any]]) ?? (res["tracks"] as? [[String: Any]]) ?? []
        let fallbackCover = DirectHttp.normalizeHttps(!jsonStr(res, "coverUrl").isEmpty ? jsonStr(res, "coverUrl") : jsonStr(res, "cover"))
        let fallbackAlbum = jsonStr(res, "name").isEmpty ? name : jsonStr(res, "name")
        return rows.compactMap { row in
            guard let s = parsePluginSong(row, rec: rec) else { return nil }
            return SongModel(
                id: s.id, sourceId: s.sourceId, title: s.title, artistText: s.artistText,
                albumName: s.albumName.isEmpty ? fallbackAlbum : s.albumName,
                durationMs: s.durationMs, coverUrl: s.coverUrl ?? fallbackCover,
                audioUrl: s.audioUrl, localFileUrl: s.localFileUrl, quality: s.quality,
                artistId: s.artistId, albumId: s.albumId, previewUrl: s.previewUrl,
                cid: s.cid, extraJson: s.extraJson, coverReferer: s.coverReferer
            )
        }
    }

    public func fetchArtistDetail(sourceId: String, artistId: String, name: String) async -> ArtistDetailModel? {
        guard let (rec, res) = await resolveCatalogAcrossSources(
            sourceId: sourceId, id: artistId, method: "getArtistDetail", legacyCap: "artist@1", name: name, allowCrossFallback: true
        ) else { return nil }
        let hotRows = (res["hotSongs"] as? [[String: Any]]) ?? (res["songs"] as? [[String: Any]]) ?? []
        let albRows = (res["albums"] as? [[String: Any]]) ?? []
        let hotSongs = hotRows.compactMap { parsePluginSong($0, rec: rec) }
        let albums = albRows.compactMap { parsePluginAlbum($0, rec: rec) }
        let rawAv = !jsonStr(res, "avatarUrl").isEmpty ? jsonStr(res, "avatarUrl") : jsonStr(res, "coverUrl")
        return ArtistDetailModel(
            id: jsonStr(res, "id").isEmpty ? artistId : jsonStr(res, "id"),
            sourceId: rec.sourceId,
            name: jsonStr(res, "name").isEmpty ? name : jsonStr(res, "name"),
            avatarUrl: DirectHttp.normalizeHttps(rawAv),
            briefDesc: !jsonStr(res, "briefDesc").isEmpty ? jsonStr(res, "briefDesc") : jsonStr(res, "description"),
            musicSize: jsonInt(res, "musicSize", fallback: hotSongs.count),
            albumSize: jsonInt(res, "albumSize", fallback: albums.count),
            hotSongs: hotSongs,
            albums: albums
        )
    }

    public func checkGithubReleaseUpdate(currentVersion: String, platform: String = "ios") async -> AppUpdateInfoModel? {
        guard let resp = await DirectHttp.get(
            "https://api.github.com/repos/Matrtex/Coda-Omni/releases/latest",
            headers: ["Accept": "application/vnd.github+json"],
            timeout: 8
        ), let json = resp.jsonObject() else { return nil }
        let tag = jsonStr(json, "tag_name")
        let latest = tag.trimmingCharacters(in: CharacterSet(charactersIn: "vV "))
        guard !latest.isEmpty else { return nil }
        let hasUpdate = PluginZipInstaller.compareSemver(latest, currentVersion) > 0
        let releaseUrl = jsonStr(json, "html_url").isEmpty ? "https://github.com/Matrtex/Coda-Omni/releases" : jsonStr(json, "html_url")
        let assets = (json["assets"] as? [[String: Any]]) ?? []
        let ext = platform == "macos" ? ".dmg" : ".ipa"
        let matched = assets.first { jsonStr($0, "name").lowercased().hasSuffix(ext) }
        let assetUrl = jsonStr(matched, "browser_download_url").isEmpty ? releaseUrl : jsonStr(matched, "browser_download_url")
        return AppUpdateInfoModel(
            currentVersion: currentVersion,
            latestVersion: latest,
            hasUpdate: hasUpdate,
            releaseUrl: releaseUrl,
            assetUrl: assetUrl,
            message: hasUpdate ? "发现新版本 v\(latest)，可前往下载更新" : "当前已是最新版本 v\(currentVersion)"
        )
    }

    private func parsePluginSong(_ row: [String: Any], rec: InstalledLocalPlugin) -> SongModel? {
        let id = jsonStr(row, "id")
        guard !id.isEmpty else { return nil }
        let title = !jsonStr(row, "title").isEmpty ? jsonStr(row, "title") : (!jsonStr(row, "name").isEmpty ? jsonStr(row, "name") : "未命名曲目")
        let artist = Self.extractArtists(row["artists"] ?? row["artist"] ?? row["artistText"])
        let albumObj = row["album"] as? [String: Any]
        let album = !jsonStr(row, "albumName").isEmpty
            ? jsonStr(row, "albumName")
            : (!jsonStr(albumObj, "name").isEmpty ? jsonStr(albumObj, "name") : jsonStr(row, "album"))
        let cover = DirectHttp.normalizeHttps(!jsonStr(row, "coverUrl").isEmpty ? jsonStr(row, "coverUrl") : jsonStr(row, "cover"))
        let audioUrl = !jsonStr(row, "url").isEmpty ? jsonStr(row, "url") : (jsonStr(row, "audioUrl").isEmpty ? nil : jsonStr(row, "audioUrl"))
        let previewUrl = jsonStr(row, "previewUrl").isEmpty ? nil : jsonStr(row, "previewUrl")
        let coverReferer = jsonStr(row, "coverReferer").isEmpty ? nil : jsonStr(row, "coverReferer")
        let extraJson: String? = (row["extra"] as? [String: Any]).flatMap { ex in
            (try? JSONSerialization.data(withJSONObject: ex)).flatMap { String(data: $0, encoding: .utf8) }
        }
        return SongModel(
            id: id,
            sourceId: jsonStr(row, "sourceId").isEmpty ? rec.sourceId : jsonStr(row, "sourceId"),
            title: title,
            artistText: artist,
            albumName: album,
            durationMs: jsonInt(row, "durationMs", fallback: jsonInt(row, "duration", fallback: 0)),
            coverUrl: cover,
            audioUrl: audioUrl,
            localFileUrl: nil,
            quality: jsonStr(row, "quality").isEmpty ? nil : jsonStr(row, "quality"),
            artistId: jsonStr(row, "artistId"),
            albumId: !jsonStr(row, "albumId").isEmpty ? jsonStr(row, "albumId") : jsonStr(albumObj, "id"),
            previewUrl: previewUrl,
            cid: jsonInt(row, "cid", fallback: 0),
            extraJson: extraJson,
            coverReferer: coverReferer
        )
    }

    private func parsePluginPlaylist(_ row: [String: Any], rec: InstalledLocalPlugin) -> PlaylistSummaryModel? {
        let id = jsonStr(row, "id")
        let name = !jsonStr(row, "name").isEmpty ? jsonStr(row, "name") : jsonStr(row, "title")
        guard !id.isEmpty, !name.isEmpty else { return nil }
        let rawCover = !jsonStr(row, "coverUrl").isEmpty ? jsonStr(row, "coverUrl") : jsonStr(row, "cover")
        let subscribed = (row["isSubscribed"] as? Bool) ?? (row["subscribed"] as? Bool) ?? false
        let groupName = !jsonStr(row, "groupName").isEmpty ? jsonStr(row, "groupName") : (subscribed ? "收藏的歌单" : "创建的歌单")
        return PlaylistSummaryModel(
            id: id,
            sourceId: jsonStr(row, "sourceId").isEmpty ? rec.sourceId : jsonStr(row, "sourceId"),
            sourceName: jsonStr(row, "sourceName").isEmpty ? rec.name : jsonStr(row, "sourceName"),
            shortName: rec.shortName,
            sourceOrder: rec.order,
            name: name,
            coverUrl: DirectHttp.normalizeHttps(rawCover),
            copywriter: !jsonStr(row, "copywriter").isEmpty ? jsonStr(row, "copywriter") : jsonStr(row, "description"),
            trackCount: jsonInt(row, "trackCount", fallback: 0),
            isPersonalized: (row["isPersonalized"] as? Bool) ?? false,
            groupName: groupName,
            isSubscribed: subscribed
        )
    }

    private func parsePluginAlbum(_ row: [String: Any], rec: InstalledLocalPlugin) -> AlbumSummaryModel? {
        let id = jsonStr(row, "id")
        let name = !jsonStr(row, "name").isEmpty ? jsonStr(row, "name") : jsonStr(row, "title")
        guard !id.isEmpty, !name.isEmpty else { return nil }
        let artistName = !jsonStr(row, "artistName").isEmpty
            ? jsonStr(row, "artistName")
            : Self.extractArtists(row["artists"] ?? row["artist"])
        let rawCover = !jsonStr(row, "coverUrl").isEmpty ? jsonStr(row, "coverUrl") : jsonStr(row, "cover")
        return AlbumSummaryModel(
            id: id,
            sourceId: jsonStr(row, "sourceId").isEmpty ? rec.sourceId : jsonStr(row, "sourceId"),
            name: name,
            artistName: artistName,
            coverUrl: DirectHttp.normalizeHttps(rawCover),
            publishDate: jsonStr(row, "publishDate"),
            trackCount: jsonInt(row, "trackCount", fallback: 0),
            artistId: jsonStr(row, "artistId")
        )
    }

    private func parseCommentsDict(_ res: [String: Any]) -> (items: [CommentItemModel], total: Int) {
        let rawTotal = jsonInt(res, "total", fallback: 0)
        let rows = (res["items"] as? [[String: Any]]) ?? []
        let items: [CommentItemModel] = rows.compactMap { row in
            let id = jsonStr(row, "id")
            let content = jsonStr(row, "content")
            guard !id.isEmpty, !content.isEmpty else { return nil }
            let user = row["user"] as? [String: Any]
            let nick = jsonStr(user, "nickname").isEmpty ? "听友" : jsonStr(user, "nickname")
            let rawAv = !jsonStr(user, "avatarUrl").isEmpty ? jsonStr(user, "avatarUrl") : jsonStr(user, "avatar")
            var timeLabel = jsonStr(row, "timeStr")
            if timeLabel.isEmpty {
                let ms = Int64(jsonInt(row, "time", fallback: 0))
                if ms > 0 { timeLabel = DirectHttp.formatCnDate(ms: ms) }
            }
            return CommentItemModel(
                id: id,
                nickname: nick,
                content: content,
                likedCount: jsonInt(row, "likedCount", fallback: 0),
                avatarUrl: DirectHttp.normalizeHttps(rawAv),
                timeLabel: timeLabel
            )
        }
        return (items, max(rawTotal, items.count))
    }

    private func songToPluginDict(_ song: SongModel) -> [String: Any] {
        var d: [String: Any] = [
            "id": song.id,
            "sourceId": song.sourceId,
            "title": song.title,
            "artists": song.artistText,
            "album": song.albumName,
            "durationMs": song.durationMs,
            "artistId": song.artistId,
            "albumId": song.albumId,
            "cid": song.cid,
        ]
        if let cover = song.coverUrl { d["coverUrl"] = cover }
        if let prev = song.previewUrl { d["previewUrl"] = prev }
        if let exStr = song.extraJson,
           let exData = exStr.data(using: .utf8),
           let exDict = try? JSONSerialization.jsonObject(with: exData) as? [String: Any] {
            d["extra"] = exDict
        }
        return d
    }

    private static func extractArtists(_ raw: Any?) -> String {
        if let s = raw as? String, !s.isEmpty { return s }
        if let arr = raw as? [[String: Any]] {
            let names = arr.compactMap { $0["name"] as? String }.filter { !$0.isEmpty }
            if !names.isEmpty { return names.joined(separator: " / ") }
        }
        if let arr = raw as? [String], !arr.isEmpty {
            return arr.joined(separator: " / ")
        }
        return "未知歌手"
    }

    private static func normalizeMatchKey(_ s: String) -> String {
        s.lowercased().filter { $0.isLetter || $0.isNumber }
    }

    private static func interleave<T>(_ buckets: [[T]], limit: Int) -> [T] {
        var out: [T] = []
        let maxLen = buckets.map(\.count).max() ?? 0
        for i in 0..<maxLen {
            for b in buckets {
                if i < b.count {
                    out.append(b[i])
                    if out.count >= limit { return out }
                }
            }
        }
        return out
    }
}
