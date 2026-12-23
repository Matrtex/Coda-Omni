// Apple 全端平台账号模型、插件目录模型与 BridgeClient 账号鉴权扩展（零商业硬编码）。

import Foundation

public struct QrChannelOption: Identifiable, Hashable, Sendable {
    public let id: String
    public let label: String

    public init(id: String, label: String) {
        self.id = id
        self.label = label
    }
}

public struct PlatformAccountSummary: Identifiable, Equatable, Sendable {
    public var id: String { sourceId }
    public let sourceId: String
    public let pluginId: String
    public let name: String
    public let shortName: String
    public let description: String
    public let brandColor: String
    public let glyph: String
    public let iconUrl: String?
    public let order: Int
    public let enabled: Bool
    public let supported: Bool
    public let loggedIn: Bool
    public let supportsQr: Bool
    public let supportsSms: Bool
    public let supportsPassword: Bool
    public let supportsCookie: Bool
    public let supportsWebLogin: Bool
    public let webLoginAuthorizeUrl: String?
    let authorizationBridgeUrl: String?
    public let webLoginUrl: String?
    public let webLoginTitle: String?
    public let webLoginHint: String?
    public let webLoginTokenLabel: String?
    public let loginButtonLabel: String?
    public let hasLibrary: Bool
    public let nickname: String
    public let avatarUrl: String?
    public let membershipLabel: String
    public let qrChannels: [QrChannelOption]

    var manualLoginHint: String? {
        guard let hint = webLoginHint?.trimmingCharacters(in: .whitespacesAndNewlines), !hint.isEmpty else { return nil }
        let normalized = hint.lowercased().filter { !$0.isWhitespace }
        let obsolete = ["f12", "控制台", "提取命令", "执行命令", "运行命令", "开发者工具", "console", "devtools", "document.cookie"]
        return obsolete.contains(where: { normalized.contains($0) }) ? nil : hint
    }

    public init(
        sourceId: String,
        pluginId: String = "",
        name: String,
        shortName: String,
        description: String = "",
        brandColor: String = "#5E9EFF",
        glyph: String = "♪",
        iconUrl: String? = nil,
        order: Int = 100,
        enabled: Bool = true,
        supported: Bool = true,
        loggedIn: Bool = false,
        supportsQr: Bool = true,
        supportsSms: Bool = false,
        supportsPassword: Bool = false,
        supportsCookie: Bool = true,
        supportsWebLogin: Bool = false,
        webLoginAuthorizeUrl: String? = nil,
        authorizationBridgeUrl: String? = nil,
        webLoginUrl: String? = nil,
        webLoginTitle: String? = nil,
        webLoginHint: String? = nil,
        webLoginTokenLabel: String? = nil,
        loginButtonLabel: String? = nil,
        hasLibrary: Bool = true,
        nickname: String = "",
        avatarUrl: String? = nil,
        membershipLabel: String = "",
        qrChannels: [QrChannelOption] = []
    ) {
        self.sourceId = sourceId
        self.pluginId = pluginId.isEmpty ? sourceId : pluginId
        self.name = name
        self.shortName = shortName
        self.description = description
        self.brandColor = brandColor
        self.glyph = glyph
        self.iconUrl = iconUrl
        self.order = order
        self.enabled = enabled
        self.supported = supported
        self.loggedIn = loggedIn
        self.supportsQr = supportsQr
        self.supportsSms = supportsSms
        self.supportsPassword = supportsPassword
        self.supportsCookie = supportsCookie
        self.supportsWebLogin = supportsWebLogin || webLoginAuthorizeUrl?.isEmpty == false
        self.webLoginAuthorizeUrl = webLoginAuthorizeUrl
        self.authorizationBridgeUrl = authorizationBridgeUrl
        self.webLoginUrl = webLoginUrl
        self.webLoginTitle = webLoginTitle
        self.webLoginHint = webLoginHint
        self.webLoginTokenLabel = webLoginTokenLabel
        self.loginButtonLabel = loginButtonLabel
        self.hasLibrary = hasLibrary
        self.nickname = nickname
        self.avatarUrl = avatarUrl
        self.membershipLabel = membershipLabel
        self.qrChannels = qrChannels
    }
}

public struct AuthActionResult: Sendable {
    public let ok: Bool
    public let nickname: String?
    public let message: String

    public init(ok: Bool, nickname: String? = nil, message: String = "") {
        self.ok = ok
        self.nickname = nickname
        self.message = message
    }
}

public struct QrSessionResult: Sendable {
    public let key: String
    public let url: String?
    public let imageBase64: String?
    public let prompt: String?
}

public struct QrPollResult: Sendable {
    public let status: String
    public let nickname: String?
    public let message: String?
}

public struct PluginRepoEntry: Identifiable, Sendable {
    public let id: String
    public let name: String
    public let shortName: String
    public let version: String
    public let installedVersion: String
    public let description: String
    public let brandColor: String
    public let glyph: String
    public let iconUrl: String?
    public let authBadges: [String]
    public let url: String
    public let sha256: String?
    public let order: Int
    public let installed: Bool
    public let updateAvailable: Bool
    public let enabled: Bool

    public init(
        id: String,
        name: String,
        shortName: String = "",
        version: String = "1.0.0",
        installedVersion: String = "",
        description: String = "",
        brandColor: String = "#5E9EFF",
        glyph: String = "♪",
        iconUrl: String? = nil,
        authBadges: [String] = [],
        url: String,
        sha256: String? = nil,
        order: Int = 100,
        installed: Bool = false,
        updateAvailable: Bool = false,
        enabled: Bool = false
    ) {
        self.id = id
        self.name = name
        self.shortName = shortName.isEmpty ? name : shortName
        self.version = version
        self.installedVersion = installedVersion
        self.description = description
        self.brandColor = brandColor
        self.glyph = glyph
        self.iconUrl = iconUrl
        self.authBadges = authBadges
        self.url = url
        self.sha256 = sha256
        self.order = order
        self.installed = installed
        self.updateAvailable = updateAvailable
        self.enabled = enabled
    }
}

public struct BootstrapCatalogResult: Sendable {
    public let configured: Bool
    public let repoUrl: String
    public let catalogName: String
    public let items: [PluginRepoEntry]
    public let discoveryMode: String
    public let disclaimerAccepted: Bool

    public init(
        configured: Bool,
        repoUrl: String = "",
        catalogName: String = "",
        items: [PluginRepoEntry] = [],
        discoveryMode: String = "community",
        disclaimerAccepted: Bool = false
    ) {
        self.configured = configured
        self.repoUrl = repoUrl
        self.catalogName = catalogName
        self.items = items
        self.discoveryMode = discoveryMode
        self.disclaimerAccepted = disclaimerAccepted
    }
}

extension BridgeClient {
    public func fetchAuthSummary() async -> [PlatformAccountSummary] {
        let requestedBridge = baseUrl
        if remoteBridgeOnline,
           let json = await getJson(path: "/api/auth/summary"),
           let rows = json["platforms"] as? [[String: Any]] {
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
                let rawAvatar = (prof?["avatarUrl"] as? String) ?? (prof?["avatar"] as? String)
                let rawIcon = (src["iconUrl"] as? String)
                let fullIcon = rawIcon.map { $0.hasPrefix("/") ? "\(baseUrl)\($0)" : $0 }
                return PlatformAccountSummary(
                    sourceId: srcId,
                    pluginId: jsonStr(src, "pluginId").isEmpty ? srcId : jsonStr(src, "pluginId"),
                    name: (src["name"] as? String) ?? srcId,
                    shortName: (src["shortName"] as? String) ?? (src["name"] as? String) ?? srcId,
                    description: jsonStr(src, "description"),
                    brandColor: jsonStr(src, "brandColor").isEmpty ? "#5E9EFF" : jsonStr(src, "brandColor"),
                    glyph: jsonStr(src, "glyph").isEmpty ? "♪" : jsonStr(src, "glyph"),
                    iconUrl: fullIcon,
                    order: jsonInt(src, "order", fallback: 100),
                    enabled: (src["enabled"] as? Bool) ?? true,
                    supported: (auth["supported"] as? Bool) ?? false,
                    loggedIn: (auth["loggedIn"] as? Bool) ?? false,
                    supportsQr: (auth["qr"] as? Bool) ?? false,
                    supportsSms: (auth["sms"] as? Bool) ?? false,
                    supportsPassword: (auth["password"] as? Bool) ?? false,
                    supportsCookie: (auth["cookie"] as? Bool) ?? false,
                    supportsWebLogin: (auth["webLogin"] as? Bool) ?? false,
                    webLoginAuthorizeUrl: auth["webLoginAuthorizeUrl"] as? String,
                    authorizationBridgeUrl: requestedBridge,
                    webLoginUrl: auth["webLoginUrl"] as? String,
                    webLoginTitle: auth["webLoginTitle"] as? String,
                    webLoginHint: auth["webLoginHint"] as? String,
                    webLoginTokenLabel: auth["webLoginTokenLabel"] as? String,
                    loginButtonLabel: auth["loginButtonLabel"] as? String,
                    hasLibrary: (auth["hasLibrary"] as? Bool) ?? false,
                    nickname: (prof?["nickname"] as? String) ?? "",
                    avatarUrl: Self.normalizeHttpsImageUrl(rawAvatar),
                    membershipLabel: (mem?["label"] as? String) ?? "",
                    qrChannels: channels
                )
            }
        }
        return await pluginEngine.listPlatformAccounts()
    }

    public func createQrLogin(sourceId: String, channel: String? = nil) async -> QrSessionResult? {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            var body: [String: Any] = [:]
            if let channel, !channel.isEmpty { body["channel"] = channel }
            if let json = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/qr/create", payload: body) {
                return QrSessionResult(
                    key: (json["key"] as? String) ?? "",
                    url: json["url"] as? String,
                    imageBase64: json["imageBase64"] as? String,
                    prompt: json["prompt"] as? String
                )
            }
        }
        return await pluginEngine.createQrLogin(sourceId: sourceId, channel: channel)
    }

    public func pollQrLogin(sourceId: String, key: String) async -> QrPollResult? {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            if let json = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/qr/poll", payload: ["key": key]) {
                let prof = json["profile"] as? [String: Any]
                return QrPollResult(
                    status: (json["status"] as? String) ?? "waiting",
                    nickname: (prof?["nickname"] as? String) ?? (json["nickname"] as? String),
                    message: json["message"] as? String
                )
            }
        }
        return await pluginEngine.pollQrLogin(sourceId: sourceId, key: key)
    }

    public func cancelQrLogin(sourceId: String, key: String) async {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            _ = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/qr/cancel", payload: ["key": key])
            return
        }
        await pluginEngine.cancelQrLogin(sourceId: sourceId, key: key)
    }

    public func sendSmsCodeDetailed(sourceId: String, phone: String, countryCode: String = "86") async -> AuthActionResult {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            if await sendJson(
                method: "POST",
                path: "/api/sources/\(encoded)/auth/sms/send",
                payload: ["phone": phone, "countryCode": countryCode]
            ) != nil {
                return AuthActionResult(ok: true, message: "验证码已发送，请注意查收")
            }
        }
        return await pluginEngine.sendSmsCode(sourceId: sourceId, phone: phone, countryCode: countryCode)
    }

    public func sendSmsCode(sourceId: String, phone: String, countryCode: String = "86") async -> Bool {
        await sendSmsCodeDetailed(sourceId: sourceId, phone: phone, countryCode: countryCode).ok
    }

    public func smsLoginDetailed(sourceId: String, phone: String, code: String, countryCode: String = "86") async -> AuthActionResult {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            if let json = await sendJson(
                method: "POST",
                path: "/api/sources/\(encoded)/auth/sms/login",
                payload: ["phone": phone, "code": code, "countryCode": countryCode]
            ) {
                let prof = json["profile"] as? [String: Any]
                let nick = (prof?["nickname"] as? String) ?? "已认证听友"
                return AuthActionResult(ok: true, nickname: nick, message: "登录成功")
            }
        }
        return await pluginEngine.smsLogin(sourceId: sourceId, phone: phone, code: code, countryCode: countryCode)
    }

    public func smsLogin(sourceId: String, phone: String, code: String, countryCode: String = "86") async -> String? {
        let res = await smsLoginDetailed(sourceId: sourceId, phone: phone, code: code, countryCode: countryCode)
        return res.ok ? res.nickname : nil
    }

    public func passwordLogin(sourceId: String, account: String, password: String, countryCode: String = "86") async -> AuthActionResult {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            if let json = await sendJson(
                method: "POST",
                path: "/api/sources/\(encoded)/auth/password",
                payload: ["account": account, "password": password, "countryCode": countryCode]
            ) {
                let prof = json["profile"] as? [String: Any]
                let nick = (prof?["nickname"] as? String) ?? "已认证听友"
                return AuthActionResult(ok: true, nickname: nick, message: "登录成功")
            }
        }
        return await pluginEngine.passwordLogin(sourceId: sourceId, account: account, password: password, countryCode: countryCode)
    }

    public func cookieLogin(sourceId: String, cookie: String, authorization: PlatformAccountSummary? = nil) async -> String? {
        let endpoint = remoteBridgeOnline ? baseUrl : nil
        if let expected = authorization {
            guard expected.enabled, expected.supported, expected.sourceId == sourceId,
                  expected.authorizationBridgeUrl == endpoint,
                  PluginAuthorizationRequest.endpoint(expected.webLoginAuthorizeUrl) != nil
            else { return nil }
            // 授权期间若切换了 Bridge、卸载了插件或变更了授权站点，不能把凭据交给新接收方。
            if let endpoint {
                let platforms = await fetchAuthSummary()
                guard let current = platforms.first(where: { $0.sourceId == sourceId }),
                      current.enabled, current.supported, current.pluginId == expected.pluginId,
                      current.webLoginAuthorizeUrl == expected.webLoginAuthorizeUrl,
                      current.authorizationBridgeUrl == endpoint
                else { return nil }
            }
        }
        guard !Task.isCancelled, endpoint == (remoteBridgeOnline ? baseUrl : nil) else { return nil }
        if let endpoint {
            guard let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .alphanumerics) else { return nil }
            let response = await sendJson(
                method: "POST", path: "/api/sources/\(encoded)/auth/cookie", payload: ["cookie": cookie],
                pinnedBaseUrl: endpoint
            )
            guard let json = response, json["ok"] as? Bool == true, json["loggedIn"] as? Bool == true else { return nil }
            let prof = json["profile"] as? [String: Any]
            return (prof?["nickname"] as? String) ?? "已认证听友"
        }
        return await pluginEngine.cookieLogin(sourceId: sourceId, cookie: cookie, authorization: authorization)
    }

    public func logoutAuth(sourceId: String) async {
        if remoteBridgeOnline {
            let encoded = sourceId.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? sourceId
            _ = await sendJson(method: "POST", path: "/api/sources/\(encoded)/auth/logout", payload: [:])
        }
        await pluginEngine.logout(sourceId: sourceId)
    }
}
