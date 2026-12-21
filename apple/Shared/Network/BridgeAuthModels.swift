// Apple 全端平台账号登录、资料库同步与插件源批量接入协议模型及 BridgeClient 扩展。

import Foundation

public struct QrChannelOption: Identifiable, Hashable {
    public let id: String
    public let label: String
}

public struct PlatformAccountSummary: Identifiable {
    public var id: String { sourceId }
    public let sourceId: String
    public let name: String
    public let shortName: String
    public let supported: Bool
    public let loggedIn: Bool
    public let supportsQr: Bool
    public let supportsSms: Bool
    public let supportsCookie: Bool
    public let hasLibrary: Bool
    public let nickname: String
    public let membershipLabel: String
    public let qrChannels: [QrChannelOption]
}

public struct QrSessionResult {
    public let key: String
    public let url: String?
    public let imageBase64: String?
    public let prompt: String?
}

public struct QrPollResult {
    public let status: String
    public let nickname: String?
    public let message: String?
}

public struct PluginRepoEntry: Identifiable {
    public let id: String
    public let name: String
    public let version: String
    public let description: String
    public let url: String
    public let sha256: String?
    public let installed: Bool
}

public struct BootstrapCatalogResult {
    public let configured: Bool
    public let catalogName: String
    public let items: [PluginRepoEntry]
}

extension BridgeClient {
    public func fetchAuthSummary() async -> [PlatformAccountSummary] {
        guard let json = await getJson(path: "/api/auth/summary"),
              let rows = json["platforms"] as? [[String: Any]] else {
            return []
        }
        return rows.compactMap { row in
            guard let src = row["source"] as? [String: Any],
                  let auth = row["auth"] as? [String: Any],
                  let srcId = src["id"] as? String else { return nil }
            let channels = ((auth["qrChannels"] as? [[String: Any]]) ?? []).compactMap { ch -> QrChannelOption? in
                guard let cid = ch["id"] as? String, !cid.isEmpty else { return nil }
                let label = (ch["label"] as? String) ?? (ch["name"] as? String) ?? cid
                return QrChannelOption(id: cid, label: label)
            }
            let prof = auth["profile"] as? [String: Any]
            let mem = auth["membership"] as? [String: Any]
            return PlatformAccountSummary(
                sourceId: srcId,
                name: (src["name"] as? String) ?? srcId,
                shortName: (src["shortName"] as? String) ?? (src["name"] as? String) ?? srcId,
                supported: (auth["supported"] as? Bool) ?? false,
                loggedIn: (auth["loggedIn"] as? Bool) ?? false,
                supportsQr: (auth["qr"] as? Bool) ?? false,
                supportsSms: (auth["sms"] as? Bool) ?? false,
                supportsCookie: (auth["cookie"] as? Bool) ?? false,
                hasLibrary: (auth["hasLibrary"] as? Bool) ?? false,
                nickname: (prof?["nickname"] as? String) ?? "",
                membershipLabel: (mem?["label"] as? String) ?? "",
                qrChannels: channels
            )
        }
    }

    public func createQrLogin(sourceId: String, channel: String? = nil) async -> QrSessionResult? {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        var body: [String: Any] = [:]
        if let channel, !channel.isEmpty { body["channel"] = channel }
        guard let json = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/qr/create", payload: body) else {
            return nil
        }
        return QrSessionResult(
            key: (json["key"] as? String) ?? "",
            url: json["url"] as? String,
            imageBase64: json["imageBase64"] as? String,
            prompt: json["prompt"] as? String
        )
    }

    public func pollQrLogin(sourceId: String, key: String) async -> QrPollResult? {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        guard let json = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/qr/poll", payload: ["key": key]) else {
            return nil
        }
        let prof = json["profile"] as? [String: Any]
        return QrPollResult(
            status: (json["status"] as? String) ?? "waiting",
            nickname: (prof?["nickname"] as? String) ?? (json["nickname"] as? String),
            message: json["message"] as? String
        )
    }

    public func cancelQrLogin(sourceId: String, key: String) async {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        _ = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/qr/cancel", payload: ["key": key])
    }

    public func sendSmsCode(sourceId: String, phone: String, countryCode: String = "86") async -> Bool {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        return await sendJson(
            method: "POST",
            path: "/api/sources/\(encoded)/auth/sms/send",
            payload: ["phone": phone, "countryCode": countryCode]
        ) != nil
    }

    public func smsLogin(sourceId: String, phone: String, code: String, countryCode: String = "86") async -> String? {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        guard let json = await sendJson(
            method: "POST",
            path: "/api/sources/\(encoded)/auth/sms/login",
            payload: ["phone": phone, "code": code, "countryCode": countryCode]
        ) else { return nil }
        let prof = json["profile"] as? [String: Any]
        return (prof?["nickname"] as? String) ?? "已登录用户"
    }

    public func cookieLogin(sourceId: String, cookie: String) async -> String? {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        guard let json = await sendJson(
            method: "POST",
            path: "/api/sources/\(encoded)/auth/cookie",
            payload: ["cookie": cookie]
        ) else { return nil }
        let prof = json["profile"] as? [String: Any]
        return (prof?["nickname"] as? String) ?? "已登录用户"
    }

    public func logoutAuth(sourceId: String) async {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        _ = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/logout", payload: [:])
    }

    public func fetchSourceLibraryLikedSongs(sourceId: String) async -> [SongModel] {
        let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
        guard let json = await getJson(path: "/api/sources/\(encoded)/library"),
              let rows = json["likedSongs"] as? [[String: Any]] else {
            return []
        }
        return rows.compactMap { Self.parseSongRow($0, fallbackSource: sourceId) }
    }

    public func fetchBootstrap() async -> BootstrapCatalogResult {
        guard let json = await getJson(path: "/api/bootstrap") else {
            return BootstrapCatalogResult(configured: false, catalogName: "", items: [])
        }
        return parseBootstrapJson(json)
    }

    public func setBootstrapConfig(repoUrl: String) async -> BootstrapCatalogResult? {
        guard let json = await sendJson(method: "POST", path: "/api/bootstrap/config", payload: ["repoUrl": repoUrl]) else {
            return nil
        }
        return parseBootstrapJson(json)
    }

    public func connectBootstrapPlatforms(ids: [String]) async -> Int {
        guard let json = await sendJson(method: "POST", path: "/api/bootstrap/connect", payload: ["ids": ids]),
              let installed = json["installed"] as? [String] else {
            return 0
        }
        return installed.count
    }

    private func parseBootstrapJson(_ json: [String: Any]) -> BootstrapCatalogResult {
        let configured = (json["configured"] as? Bool) ?? false
        let name = (json["catalogName"] as? String) ?? "云端音乐平台"
        let rows = (json["availablePlatforms"] as? [[String: Any]]) ?? []
        let items = rows.compactMap { row -> PluginRepoEntry? in
            guard let dl = row["url"] as? String, !dl.isEmpty else { return nil }
            return PluginRepoEntry(
                id: (row["id"] as? String) ?? dl,
                name: (row["name"] as? String) ?? "未命名平台",
                version: (row["version"] as? String) ?? "1.0.0",
                description: (row["description"] as? String) ?? "免登录即听访客音源",
                url: dl,
                sha256: row["sha256"] as? String,
                installed: (row["installed"] as? Bool) ?? false
            )
        }
        return BootstrapCatalogResult(configured: configured, catalogName: name, items: items)
    }

    public func fetchPluginRepo(url: String) async -> (name: String, items: [PluginRepoEntry])? {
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
}
