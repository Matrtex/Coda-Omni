// Apple 全端本地纯插件引擎核心：统筹 JavaScriptCore 插件生命周期、插件中心按需下载/卸载与全平台原生登录态。

import CoreFoundation
import Foundation

public final class LocalPluginEngine {
    let storage: PluginLocalStorage
    private let lock = NSLock()
    private var hosts: [String: JscPluginHost] = [:]
    private var authInspectCache: [String: [String: Any]] = [:]
    private var restoredSessions: Set<String> = []

    public init(storage: PluginLocalStorage = UserDefaultsPluginStorage()) {
        self.storage = storage
    }

    public func listInstalledPlugins() -> [InstalledLocalPlugin] {
        PluginZipInstaller.loadInstalledPlugins(storage)
    }

    public func listPluginSummaries() -> [PluginSummaryModel] {
        listInstalledPlugins().map { p in
            PluginSummaryModel(id: p.id, name: p.name, version: p.version, mode: p.mode, active: p.enabled)
        }
    }

    public func getHubUrl() -> String {
        PluginZipInstaller.loadHubUrl(storage)
    }

    public func fetchBootstrap(refresh: Bool = false) async -> BootstrapCatalogResult {
        let url = PluginZipInstaller.loadHubUrl(storage)
        if url.isEmpty {
            return await CommunityPluginDiscovery.discover(storage, forceRefresh: refresh)
        }
        if let cat = try? await PluginZipInstaller.fetchHubCatalog(storage, rawRepoUrl: url) {
            return cat
        }
        return BootstrapCatalogResult(
            configured: true,
            repoUrl: url,
            catalogName: "自定义扩展目录",
            items: [],
            discoveryMode: "custom",
            disclaimerAccepted: CommunityPluginDiscovery.isDisclaimerAccepted(storage)
        )
    }

    public func setBootstrapConfig(repoUrl: String, reset: Bool = false) async throws -> BootstrapCatalogResult {
        if reset || repoUrl.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            PluginZipInstaller.saveHubUrl(storage, url: "")
            return await CommunityPluginDiscovery.discover(storage, forceRefresh: true)
        }
        let normalized = PluginZipInstaller.normalizeCatalogUrl(repoUrl)
        let catalog = try await PluginZipInstaller.fetchHubCatalog(storage, rawRepoUrl: normalized)
        PluginZipInstaller.saveHubUrl(storage, url: normalized)
        return catalog
    }

    public func downloadBootstrapPlatforms(
        ids: [String],
        force: Bool = false,
        acceptDisclaimer: Bool = false
    ) async -> (installed: [String], errors: [String]) {
        if acceptDisclaimer {
            CommunityPluginDiscovery.setDisclaimerAccepted(storage, accepted: true)
        }
        let catalog = await fetchBootstrap(refresh: false)
        let byId = Dictionary(uniqueKeysWithValues: catalog.items.map { ($0.id, $0) })
        var installed: [String] = []
        var errors: [String] = []
        for id in ids {
            guard let item = byId[id] else {
                errors.append("\(id): 目录中未找到该插件")
                continue
            }
            if item.installed && !force && !item.updateAvailable {
                installed.append(id)
                continue
            }
            do {
                let rec = try await PluginZipInstaller.installFromUrl(storage, url: item.url, expectedSha256: item.sha256)
                try await reloadHost(rec)
                installed.append(rec.id)
            } catch {
                errors.append("\(item.name): \(error.localizedDescription)")
            }
        }
        return (installed, errors)
    }

    public func installPluginFromUrl(_ url: String, sha256: String? = nil) async throws -> InstalledLocalPlugin {
        let rec = try await PluginZipInstaller.installFromUrl(storage, url: url, expectedSha256: sha256)
        try await reloadHost(rec)
        return rec
    }

    public func installPluginZipData(_ data: Data, sha256: String? = nil) async throws -> InstalledLocalPlugin {
        let rec = try PluginZipInstaller.installFromZipData(storage, zipData: data, expectedSha256: sha256)
        try await reloadHost(rec)
        return rec
    }

    public func uninstallPlugin(_ pluginId: String) -> Bool {
        let existing = listInstalledPlugins().first(where: { $0.id == pluginId || $0.sourceId == pluginId })
        let targetId = existing?.id ?? pluginId
        lock.lock()
        let old = hosts.removeValue(forKey: targetId)
        if let srcId = existing?.sourceId {
            authInspectCache.removeValue(forKey: srcId)
            restoredSessions.remove("\(targetId):\(srcId)")
        }
        lock.unlock()
        old?.close()
        return PluginZipInstaller.uninstall(storage, pluginId: targetId)
    }

    public func setPluginMode(pluginId: String, mode: String) -> Bool {
        var list = listInstalledPlugins()
        guard let idx = list.firstIndex(where: { $0.id == pluginId || $0.sourceId == pluginId }) else { return false }
        let updated = list[idx].withMode(mode)
        list[idx] = updated
        PluginZipInstaller.saveInstalledPlugins(storage, list)
        if !updated.enabled {
            lock.lock()
            let old = hosts.removeValue(forKey: updated.id)
            lock.unlock()
            old?.close()
        }
        return true
    }

    public func togglePlatform(sourceId: String, enabled: Bool) -> Bool {
        setPluginMode(pluginId: sourceId, mode: enabled ? "enabled" : "disabled")
    }

    func reloadHost(_ rec: InstalledLocalPlugin) async throws {
        lock.lock()
        let old = hosts.removeValue(forKey: rec.id)
        authInspectCache.removeValue(forKey: rec.sourceId)
        restoredSessions.remove("\(rec.id):\(rec.sourceId)")
        lock.unlock()
        old?.close()
        if rec.enabled {
            let host = try await getOrBootHost(rec)
            await restoreSavedSession(host: host, sourceId: rec.sourceId)
        }
    }

    func getOrBootHost(_ rec: InstalledLocalPlugin) async throws -> JscPluginHost {
        let host: JscPluginHost = {
            lock.lock()
            defer { lock.unlock() }
            if let existing = hosts[rec.id] { return existing }
            let created = JscPluginHost(plugin: rec, storage: storage)
            hosts[rec.id] = created
            return created
        }()
        try await host.ensureBooted()
        return host
    }

    func findHost(forSource sourceId: String, includeDisabled: Bool = false) async -> (InstalledLocalPlugin, JscPluginHost)? {
        guard let rec = listInstalledPlugins().first(where: {
            ($0.sourceId.lowercased() == sourceId.lowercased() || $0.id.lowercased() == sourceId.lowercased())
                && (includeDisabled || $0.enabled)
        }) else { return nil }
        guard let host = try? await getOrBootHost(rec) else { return nil }
        await restoreSavedSession(host: host, sourceId: rec.sourceId)
        return (rec, host)
    }

    func enabledHosts() async -> [(InstalledLocalPlugin, JscPluginHost)] {
        var out: [(InstalledLocalPlugin, JscPluginHost)] = []
        for rec in listInstalledPlugins() where rec.enabled {
            if let host = try? await getOrBootHost(rec) {
                await restoreSavedSession(host: host, sourceId: rec.sourceId)
                out.append((rec, host))
            }
        }
        return out
    }

    private func restoreSavedSession(host: JscPluginHost, sourceId: String) async {
        let key = "\(host.plugin.id):\(sourceId)"
        let shouldRestore: Bool = {
            lock.lock()
            defer { lock.unlock() }
            if restoredSessions.contains(key) { return false }
            restoredSessions.insert(key)
            return true
        }()
        guard shouldRestore, let session = loadAuthSession(sourceId) else { return }
        let cred = jsonStr(session, "credential")
        guard !cred.isEmpty else { return }
        _ = try? await host.invoke(sourceId: sourceId, capability: "auth@1", method: "restoreSession", args: [["cookie": cred]])
    }

    private func loadAuthSession(_ sourceId: String) -> [String: Any]? {
        guard let raw = storage.getString("coda_plugin_auth_\(sourceId)"),
              let data = raw.data(using: .utf8),
              let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return nil
        }
        return dict
    }

    private func saveAuthSession(sourceId: String, credential: String, profile: [String: Any]?, membership: [String: Any]?) {
        var obj: [String: Any] = [
            "credential": credential,
            "updatedAt": Int64(Date().timeIntervalSince1970 * 1000),
        ]
        if let profile { obj["profile"] = profile }
        if let membership { obj["membership"] = membership }
        if let data = try? JSONSerialization.data(withJSONObject: obj),
           let str = String(data: data, encoding: .utf8) {
            storage.putString("coda_plugin_auth_\(sourceId)", str)
        }
    }

    public func listPlatformAccounts() async -> [PlatformAccountSummary] {
        let installed = listInstalledPlugins()
        var out: [PlatformAccountSummary] = []
        for rec in installed {
            var inspect: [String: Any] = {
                lock.lock(); defer { lock.unlock() }
                return authInspectCache[rec.sourceId] ?? [:]
            }()
            if rec.enabled, let host = try? await getOrBootHost(rec) {
                await restoreSavedSession(host: host, sourceId: rec.sourceId)
                if let fresh = try? await host.inspectAuth(sourceId: rec.sourceId) {
                    inspect = fresh
                    lock.lock()
                    authInspectCache[rec.sourceId] = fresh
                    lock.unlock()
                }
            }
            let session = loadAuthSession(rec.sourceId)
            let prof = session?["profile"] as? [String: Any]
            let mem = session?["membership"] as? [String: Any]
            let channels = ((inspect["qrChannels"] as? [[String: Any]]) ?? []).compactMap { ch -> QrChannelOption? in
                let cid = jsonStr(ch, "id")
                guard !cid.isEmpty else { return nil }
                let label = !jsonStr(ch, "label").isEmpty ? jsonStr(ch, "label") : (!jsonStr(ch, "name").isEmpty ? jsonStr(ch, "name") : cid)
                return QrChannelOption(id: cid, label: label)
            }
            let rawAvatar = !jsonStr(prof, "avatarUrl").isEmpty ? jsonStr(prof, "avatarUrl") : jsonStr(prof, "avatar")
            out.append(
                PlatformAccountSummary(
                    sourceId: rec.sourceId,
                    pluginId: rec.id,
                    name: rec.name,
                    shortName: rec.shortName,
                    description: rec.description,
                    brandColor: rec.brandColor,
                    glyph: rec.glyph,
                    iconUrl: rec.iconUrl,
                    order: rec.order,
                    enabled: rec.enabled,
                    supported: (inspect["supported"] as? Bool) ?? false,
                    loggedIn: !jsonStr(session, "credential").isEmpty,
                    supportsQr: (inspect["qr"] as? Bool) ?? false,
                    supportsSms: (inspect["sms"] as? Bool) ?? false,
                    supportsPassword: (inspect["password"] as? Bool) ?? false,
                    supportsCookie: (inspect["cookie"] as? Bool) ?? false,
                    supportsWebLogin: (inspect["webLogin"] as? Bool) ?? false,
                    webLoginAuthorizeUrl: inspect["webLoginAuthorizeUrl"] as? String,
                    webLoginUrl: jsonStr(inspect, "webLoginUrl").isEmpty ? nil : jsonStr(inspect, "webLoginUrl"),
                    webLoginTitle: jsonStr(inspect, "webLoginTitle").isEmpty ? nil : jsonStr(inspect, "webLoginTitle"),
                    webLoginHint: jsonStr(inspect, "webLoginHint").isEmpty ? nil : jsonStr(inspect, "webLoginHint"),
                    webLoginTokenLabel: jsonStr(inspect, "webLoginTokenLabel").isEmpty ? nil : jsonStr(inspect, "webLoginTokenLabel"),
                    loginButtonLabel: jsonStr(inspect, "loginButtonLabel").isEmpty ? nil : jsonStr(inspect, "loginButtonLabel"),
                    hasLibrary: (inspect["hasLibrary"] as? Bool) ?? false,
                    nickname: jsonStr(prof, "nickname"),
                    avatarUrl: DirectHttp.normalizeHttps(rawAvatar),
                    membershipLabel: jsonStr(mem, "label"),
                    qrChannels: channels
                )
            )
        }
        return out
    }

    public func createQrLogin(sourceId: String, channel: String? = nil) async -> QrSessionResult? {
        guard let (rec, host) = await findHost(forSource: sourceId) else { return nil }
        let args: [Any] = (channel?.isEmpty == false) ? [channel!] : []
        guard let res = (try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "createQr", args: args)) as? [String: Any] else {
            return nil
        }
        let key = !jsonStr(res, "key").isEmpty ? jsonStr(res, "key") : jsonStr(res, "token")
        guard !key.isEmpty else { return nil }
        let url = jsonStr(res, "url").isEmpty ? nil : jsonStr(res, "url")
        let b64 = !jsonStr(res, "imageBase64").isEmpty ? jsonStr(res, "imageBase64") : (jsonStr(res, "qrImageBase64").isEmpty ? nil : jsonStr(res, "qrImageBase64"))
        let prompt = jsonStr(res, "prompt").isEmpty ? nil : jsonStr(res, "prompt")
        return QrSessionResult(key: key, url: url, imageBase64: b64, prompt: prompt)
    }

    public func pollQrLogin(sourceId: String, key: String) async -> QrPollResult? {
        guard let (rec, host) = await findHost(forSource: sourceId) else { return nil }
        guard let res = (try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "checkLogin", args: [key])) as? [String: Any] else {
            return QrPollResult(status: "waiting", nickname: nil, message: nil)
        }
        let status = jsonStr(res, "status").isEmpty ? "waiting" : jsonStr(res, "status")
        if status == "confirmed" || status == "success" {
            let cred = extractCookieCredential(res)
            let credsArg: [String: Any] = ["cookie": cred]
            if !cred.isEmpty {
                _ = try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "restoreSession", args: [credsArg])
            }
            var prof = res["profile"] as? [String: Any]
            if prof == nil {
                prof = (try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "getProfile", args: [credsArg])) as? [String: Any]
            }
            var mem = res["membership"] as? [String: Any]
            if mem == nil {
                mem = (try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "getMembership", args: [credsArg])) as? [String: Any]
            }
            saveAuthSession(sourceId: rec.sourceId, credential: cred.isEmpty ? "logged_in" : cred, profile: prof, membership: mem)
            let fallbackNick = jsonStr(res, "nickname")
            let nick = !jsonStr(prof, "nickname").isEmpty ? jsonStr(prof, "nickname") : (fallbackNick.isEmpty ? "已认证听友" : fallbackNick)
            return QrPollResult(status: "confirmed", nickname: nick, message: "登录成功")
        }
        let msg = jsonStr(res, "message").isEmpty ? nil : jsonStr(res, "message")
        return QrPollResult(status: status, nickname: nil, message: msg)
    }

    public func cancelQrLogin(sourceId: String, key: String) async {
        guard let (rec, host) = await findHost(forSource: sourceId) else { return }
        _ = try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "cancelQr", args: [key])
    }

    public func sendSmsCode(sourceId: String, phone: String, countryCode: String = "86") async -> AuthActionResult {
        guard let (rec, host) = await findHost(forSource: sourceId) else {
            return AuthActionResult(ok: false, message: "平台插件未下载或未启用")
        }
        do {
            let res = (try await host.invoke(
                sourceId: rec.sourceId,
                capability: "auth@1",
                method: "sendSmsCode",
                args: [["phone": phone, "countryCode": countryCode]]
            )) as? [String: Any]
            let msg = jsonStr(res, "message").isEmpty ? "验证码已发送，请注意查收" : jsonStr(res, "message")
            return AuthActionResult(ok: true, message: msg)
        } catch {
            return AuthActionResult(ok: false, message: error.localizedDescription)
        }
    }

    public func smsLogin(sourceId: String, phone: String, code: String, countryCode: String = "86") async -> AuthActionResult {
        guard let (rec, host) = await findHost(forSource: sourceId) else {
            return AuthActionResult(ok: false, message: "平台插件未下载或未启用")
        }
        do {
            let res = (try await host.invoke(
                sourceId: rec.sourceId,
                capability: "auth@1",
                method: "smsLogin",
                args: [["phone": phone, "code": code, "countryCode": countryCode]]
            )) as? [String: Any]
            return await finalizeAuthResult(host: host, sourceId: rec.sourceId, res: res)
        } catch {
            return AuthActionResult(ok: false, message: error.localizedDescription)
        }
    }

    public func passwordLogin(sourceId: String, account: String, password: String, countryCode: String = "86") async -> AuthActionResult {
        guard let (rec, host) = await findHost(forSource: sourceId) else {
            return AuthActionResult(ok: false, message: "平台插件未下载或未启用")
        }
        do {
            let res = (try await host.invoke(
                sourceId: rec.sourceId,
                capability: "auth@1",
                method: "passwordLogin",
                args: [["phone": account, "account": account, "password": password, "countryCode": countryCode]]
            )) as? [String: Any]
            return await finalizeAuthResult(host: host, sourceId: rec.sourceId, res: res)
        } catch {
            return AuthActionResult(ok: false, message: error.localizedDescription)
        }
    }

    public func cookieLogin(sourceId: String, cookie: String, authorization: PlatformAccountSummary? = nil) async -> String? {
        let trimmed = cookie.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, !Task.isCancelled,
              let (rec, host) = await findHost(forSource: sourceId),
              let inspect = try? await host.inspectAuth(sourceId: rec.sourceId),
              inspect["cookie"] as? Bool == true,
              let hasValidate = inspect["hasValidate"] as? Bool
        else { return nil }
        if !jsonStr(inspect, "webLoginAuthorizeUrl").isEmpty,
           !hasValidate || inspect["hasRestoreSession"] as? Bool != true { return nil }
        if let expected = authorization {
            guard expected.authorizationBridgeUrl == nil, expected.pluginId == rec.id, expected.sourceId == rec.sourceId,
                  let address = inspect["webLoginAuthorizeUrl"] as? String, address == expected.webLoginAuthorizeUrl
            else { return nil }
        }
        let credsObj: [String: Any] = ["cookie": trimmed]
        do {
            // 声明校验能力的插件必须明确确认成功，异常、空返回及旧回调均不能写入会话。
            try Task.checkCancellation()
            if hasValidate {
                let valid = try await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "validate", args: [credsObj])
                guard let number = valid as? NSNumber, CFGetTypeID(number) == CFBooleanGetTypeID(), number.boolValue else { return nil }
            }
            try Task.checkCancellation()
            var res: [String: Any]?
            if inspect["hasCredentialLogin"] as? Bool == true {
                let reply = try await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "credentialLogin", args: [trimmed])
                res = reply as? [String: Any]
                if reply as? Bool == false || res?["ok"] as? Bool == false { return nil }
            }
            let fin = await finalizeAuthResult(
                host: host, sourceId: rec.sourceId, res: res, fallbackCredential: trimmed,
                requireRestore: inspect["hasRestoreSession"] as? Bool == true
            )
            return fin.ok ? fin.nickname : nil
        } catch {
            return nil
        }
    }

    public func logout(sourceId: String) async {
        if let (rec, host) = await findHost(forSource: sourceId, includeDisabled: true) {
            _ = try? await host.invoke(sourceId: rec.sourceId, capability: "auth@1", method: "logout")
        }
        storage.remove("coda_plugin_auth_\(sourceId)")
    }

    private func extractCookieCredential(_ res: [String: Any]?) -> String {
        guard let res else { return "" }
        if let nested = res["credentials"] as? [String: Any] {
            let ck = !jsonStr(nested, "cookie").isEmpty ? jsonStr(nested, "cookie") : jsonStr(nested, "token")
            if !ck.isEmpty { return ck }
        }
        return !jsonStr(res, "credential").isEmpty ? jsonStr(res, "credential") : jsonStr(res, "cookie")
    }

    private func finalizeAuthResult(
        host: JscPluginHost,
        sourceId: String,
        res: [String: Any]?,
        fallbackCredential: String = "",
        requireRestore: Bool = false
    ) async -> AuthActionResult {
        let extracted = extractCookieCredential(res)
        let cred = extracted.isEmpty ? fallbackCredential : extracted
        guard !cred.isEmpty else {
            return AuthActionResult(ok: false, message: jsonStr(res, "message").isEmpty ? "平台未返回有效凭据" : jsonStr(res, "message"))
        }
        let credsArg: [String: Any] = ["cookie": cred]
        guard !Task.isCancelled else { return AuthActionResult(ok: false) }
        do {
            let restored = try await host.invoke(sourceId: sourceId, capability: "auth@1", method: "restoreSession", args: [credsArg])
            if requireRestore && (restored as? Bool == false || (restored as? [String: Any])?["ok"] as? Bool == false) {
                return AuthActionResult(ok: false)
            }
        } catch {
            if requireRestore { return AuthActionResult(ok: false) }
        }
        var prof = res?["profile"] as? [String: Any]
        if prof == nil {
            prof = (try? await host.invoke(sourceId: sourceId, capability: "auth@1", method: "getProfile", args: [credsArg])) as? [String: Any]
        }
        var mem = res?["membership"] as? [String: Any]
        if mem == nil {
            mem = (try? await host.invoke(sourceId: sourceId, capability: "auth@1", method: "getMembership", args: [credsArg])) as? [String: Any]
        }
        // 网络等待期间插件可能已被停用、卸载或替换，旧实例不得回写凭据。
        let saved: Bool = {
            lock.lock()
            defer { lock.unlock() }
            guard !Task.isCancelled, hosts[host.plugin.id] === host else { return false }
            saveAuthSession(sourceId: sourceId, credential: cred, profile: prof, membership: mem)
            return true
        }()
        guard saved else { return AuthActionResult(ok: false) }
        let fallbackNick = jsonStr(res, "nickname")
        let nick = !jsonStr(prof, "nickname").isEmpty ? jsonStr(prof, "nickname") : (fallbackNick.isEmpty ? "已认证听友" : fallbackNick)
        return AuthActionResult(ok: true, nickname: nick, message: "登录成功")
    }
}
