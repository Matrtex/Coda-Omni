// Apple 全端单个 .codaplugin 插件的 JavaScriptCore 隔离沙盒宿主（watchOS 自动降级为空实现）。

import Foundation
#if canImport(JavaScriptCore)
import JavaScriptCore
#endif

struct RegisteredSourceMeta: Sendable {
    let id: String
    let capabilities: Set<String>
    let foreignSongs: Bool
}

#if canImport(JavaScriptCore)
final class JscPluginHost: @unchecked Sendable {
    let plugin: InstalledLocalPlugin
    private let storage: PluginLocalStorage
    private let jscQueue: DispatchQueue
    private var vm: JSVirtualMachine?
    private var ctx: JSContext?
    private var isBooted = false
    private var sources: [String: RegisteredSourceMeta] = [:]
    private var cookies: [[String: Any]] = []
    private var kvMap: [String: Any] = [:]
    private var secretsMap: [String: String] = [:]
    private var pendingCallbacks: [String: JSValue] = [:]
    private var recentBodies: [(id: String, data: Data)] = []
    private let deviceId: String

    init(plugin: InstalledLocalPlugin, storage: PluginLocalStorage) {
        self.plugin = plugin
        self.storage = storage
        self.jscQueue = DispatchQueue(label: "dev.codaomni.jsc.\(plugin.id)", qos: .userInitiated)
        self.deviceId = Self.loadOrCreateDeviceId(storage)
        loadPersistedState()
    }

    var registeredSources: [RegisteredSourceMeta] {
        jscQueue.sync { Array(sources.values) }
    }

    func hasCapability(sourceId: String, cap: String) -> Bool {
        jscQueue.sync { sources[sourceId]?.capabilities.contains(cap) == true }
    }

    func ensureBooted() async throws {
        let already = jscQueue.sync { isBooted }
        if already { return }

        let entryUrl = URL(fileURLWithPath: plugin.dirPath).appendingPathComponent(plugin.entry)
        guard let code = try? String(contentsOf: entryUrl, encoding: .utf8), !code.isEmpty else {
            throw NSError(domain: "CodaJsc", code: 1, userInfo: [NSLocalizedDescriptionKey: "插件入口文件缺失：\(plugin.entry)"])
        }

        let bootResult: [String: Any] = try await withCheckedThrowingContinuation { cont in
            var resumed = false
            let finish: (Result<[String: Any], Error>) -> Void = { outcome in
                guard !resumed else { return }
                resumed = true
                cont.resume(with: outcome)
            }

            jscQueue.async { [weak self] in
                guard let self else {
                    finish(.failure(NSError(domain: "CodaJsc", code: 2, userInfo: [NSLocalizedDescriptionKey: "插件宿主已释放"])))
                    return
                }
                if self.isBooted {
                    finish(.success(["ok": true]))
                    return
                }
                guard let machine = JSVirtualMachine(), let context = JSContext(virtualMachine: machine) else {
                    finish(.failure(NSError(domain: "CodaJsc", code: 3, userInfo: [NSLocalizedDescriptionKey: "无法初始化 JavaScriptCore 上下文"])))
                    return
                }
                context.exceptionHandler = { _, exc in
                    if let msg = exc?.toString(), !msg.isEmpty {
                        finish(.failure(NSError(domain: "CodaJsc", code: 4, userInfo: [NSLocalizedDescriptionKey: msg])))
                    }
                }

                let syncBlock: @convention(block) (String, String) -> String = { [weak self] op, payloadStr in
                    self?.handleHostSync(op: op, payloadStr: payloadStr) ?? "{\"__err\":\"Disposed\",\"message\":\"宿主已释放\"}"
                }
                let asyncBlock: @convention(block) (String, String, JSValue) -> Void = { [weak self] op, payloadStr, callback in
                    guard let self else { return }
                    let reqId = UUID().uuidString
                    self.pendingCallbacks[reqId] = callback
                    Task.detached { [weak self] in
                        guard let self else { return }
                        let out = await self.handleHostAsync(op: op, payloadStr: payloadStr)
                        self.jscQueue.async { [weak self] in
                            guard let self, let cb = self.pendingCallbacks.removeValue(forKey: reqId) else { return }
                            _ = cb.call(withArguments: [out])
                        }
                    }
                }

                context.setObject(syncBlock, forKeyedSubscript: "__host_sync" as NSString)
                context.setObject(asyncBlock, forKeyedSubscript: "__host_async_cb" as NSString)

                _ = context.evaluateScript(PluginShimJs.basePolyfillJs, withSourceURL: URL(string: "coda_polyfill.js"))
                _ = context.evaluateScript(PluginShimJs.codaShimJs, withSourceURL: URL(string: "coda_shim.js"))
                if let exc = context.exception {
                    finish(.failure(NSError(domain: "CodaJsc", code: 5, userInfo: [NSLocalizedDescriptionKey: exc.toString() ?? "垫片初始化失败"])))
                    return
                }

                self.vm = machine
                self.ctx = context

                let doneBlock: @convention(block) (String) -> Void = { [weak self] raw in
                    guard let self else { return }
                    let parsed = Self.parseJsonObject(raw)
                    if let err = parsed["__err"] as? String {
                        let msg = (parsed["message"] as? String) ?? err
                        finish(.failure(NSError(domain: "CodaJsc", code: 6, userInfo: [NSLocalizedDescriptionKey: msg])))
                    } else {
                        self.isBooted = true
                        finish(.success(parsed))
                    }
                }
                guard let bootFn = context.objectForKeyedSubscript("__codaBoot"), !bootFn.isUndefined else {
                    finish(.failure(NSError(domain: "CodaJsc", code: 7, userInfo: [NSLocalizedDescriptionKey: "缺少 __codaBoot 入口"])))
                    return
                }
                let doneVal = JSValue(object: doneBlock, in: context)
                _ = bootFn.call(withArguments: [code, doneVal as Any])
            }
        }
        _ = bootResult
    }

    func invoke(sourceId: String, capability: String, method: String, args: [Any] = []) async throws -> Any? {
        try await ensureBooted()
        let argsData = (try? JSONSerialization.data(withJSONObject: args)) ?? Data("[]".utf8)
        let argsJson = String(data: argsData, encoding: .utf8) ?? "[]"

        return try await withCheckedThrowingContinuation { cont in
            var resumed = false
            let finish: (Result<Any?, Error>) -> Void = { outcome in
                guard !resumed else { return }
                resumed = true
                cont.resume(with: outcome)
            }

            jscQueue.async { [weak self] in
                guard let self, let context = self.ctx else {
                    finish(.failure(NSError(domain: "CodaJsc", code: 10, userInfo: [NSLocalizedDescriptionKey: "插件沙盒未就绪"])))
                    return
                }
                let doneBlock: @convention(block) (String) -> Void = { raw in
                    let parsed = Self.parseJsonObject(raw)
                    if let err = parsed["__err"] as? String {
                        let msg = (parsed["message"] as? String) ?? err
                        finish(.failure(NSError(domain: "CodaJsc", code: 11, userInfo: [NSLocalizedDescriptionKey: msg])))
                    } else {
                        let val = parsed["ok"]
                        finish(.success(val is NSNull ? nil : val))
                    }
                }
                guard let invFn = context.objectForKeyedSubscript("__codaInvoke"), !invFn.isUndefined else {
                    finish(.failure(NSError(domain: "CodaJsc", code: 12, userInfo: [NSLocalizedDescriptionKey: "缺少 __codaInvoke 入口"])))
                    return
                }
                let doneVal = JSValue(object: doneBlock, in: context)
                _ = invFn.call(withArguments: [sourceId, capability, method, argsJson, doneVal as Any])
            }
        }
    }

    func inspectAuth(sourceId: String) async throws -> [String: Any] {
        try await ensureBooted()
        return try await withCheckedThrowingContinuation { cont in
            var resumed = false
            let finish: (Result<[String: Any], Error>) -> Void = { outcome in
                guard !resumed else { return }
                resumed = true
                cont.resume(with: outcome)
            }

            jscQueue.async { [weak self] in
                guard let self, let context = self.ctx else {
                    finish(.success(["supported": false]))
                    return
                }
                let doneBlock: @convention(block) (String) -> Void = { raw in
                    let parsed = Self.parseJsonObject(raw)
                    finish(.success((parsed["ok"] as? [String: Any]) ?? ["supported": false]))
                }
                guard let fn = context.objectForKeyedSubscript("__codaInspectAuth"), !fn.isUndefined else {
                    finish(.success(["supported": false]))
                    return
                }
                let doneVal = JSValue(object: doneBlock, in: context)
                _ = fn.call(withArguments: [sourceId, doneVal as Any])
            }
        }
    }

    func close() {
        jscQueue.async { [weak self] in
            guard let self else { return }
            self.pendingCallbacks.removeAll()
            self.ctx = nil
            self.vm = nil
            self.isBooted = false
        }
    }

    private func handleHostSync(op: String, payloadStr: String) -> String {
        do {
            let p = Self.parseJsonObject(payloadStr)
            let res: Any
            switch op {
            case "log":
                res = true
            case "get_manifest_info":
                let locales = Self.parseJsonObject(plugin.localesJson)
                #if os(macOS)
                let platformName = "macos"
                #else
                let platformName = "ios"
                #endif
                res = [
                    "id": plugin.id,
                    "version": plugin.version,
                    "deviceId": deviceId,
                    "platform": platformName,
                    "locales": locales,
                ] as [String: Any]
            case "register_source":
                let sid = jsonStr(p, "id")
                let caps = Set((p["capabilities"] as? [String]) ?? [])
                if !sid.isEmpty {
                    sources[sid] = RegisteredSourceMeta(
                        id: sid,
                        capabilities: caps,
                        foreignSongs: (p["foreignSongs"] as? Bool) ?? false
                    )
                }
                res = true
            case "cookie_list":
                res = listCookies(domain: (p["domain"] as? String).flatMap { $0.isEmpty ? nil : $0 })
            case "cookie_get":
                res = getCookie(name: jsonStr(p, "name"), domain: (p["domain"] as? String).flatMap { $0.isEmpty ? nil : $0 }) ?? NSNull()
            case "cookie_set":
                if let c = p["cookie"] as? [String: Any] { setCookie(c) }
                res = true
            case "cookie_remove":
                removeCookies(
                    name: (p["name"] as? String).flatMap { $0.isEmpty ? nil : $0 },
                    domain: (p["domain"] as? String).flatMap { $0.isEmpty ? nil : $0 }
                )
                res = true
            case "cookie_clear":
                cookies.removeAll()
                saveCookies()
                res = true
            case "storage_get":
                let k = jsonStr(p, "key")
                if let val = kvMap[k] {
                    res = ["found": true, "value": val] as [String: Any]
                } else {
                    res = ["found": false] as [String: Any]
                }
            case "storage_set":
                let k = jsonStr(p, "key")
                if let val = p["value"], !(val is NSNull) {
                    kvMap[k] = val
                } else {
                    kvMap.removeValue(forKey: k)
                }
                saveKv()
                res = true
            case "storage_remove":
                kvMap.removeValue(forKey: jsonStr(p, "key"))
                saveKv()
                res = true
            case "storage_keys":
                res = Array(kvMap.keys)
            case "secret_get":
                res = secretsMap[jsonStr(p, "slot")] ?? NSNull()
            case "secret_set":
                secretsMap[jsonStr(p, "slot")] = jsonStr(p, "value")
                saveSecrets()
                res = true
            case "secret_remove":
                secretsMap.removeValue(forKey: jsonStr(p, "slot"))
                saveSecrets()
                res = true
            case "net_read_body_b64":
                let bid = jsonStr(p, "bodyId")
                res = recentBodies.last(where: { $0.id == bid })?.data.base64EncodedString() ?? ""
            default:
                if let handled = try PluginCryptoOps.handleSyncOp(op: op, payload: p) {
                    res = handled
                } else {
                    throw NSError(domain: "CodaJsc", code: 20, userInfo: [NSLocalizedDescriptionKey: "未知同步操作: \(op)"])
                }
            }
            return Self.encodeJsonObject(["ok": res])
        } catch {
            return Self.encodeJsonObject(["__err": "Error", "message": error.localizedDescription])
        }
    }

    private func handleHostAsync(op: String, payloadStr: String) async -> String {
        do {
            let p = Self.parseJsonObject(payloadStr)
            let res: Any
            switch op {
            case "sleep":
                let ms = min(max(jsonInt(p, "ms", fallback: 0), 0), 30_000)
                try? await Task.sleep(nanoseconds: UInt64(ms) * 1_000_000)
                res = true
            case "coda_fetch":
                res = try await performPluginFetch(p)
            default:
                throw NSError(domain: "CodaJsc", code: 21, userInfo: [NSLocalizedDescriptionKey: "未知异步操作: \(op)"])
            }
            return Self.encodeJsonObject(["ok": res])
        } catch {
            return Self.encodeJsonObject(["__err": "Error", "message": error.localizedDescription])
        }
    }

    private func performPluginFetch(_ p: [String: Any]) async throws -> [String: Any] {
        var rawUrl = jsonStr(p, "url")
        if let query = p["query"] as? [String: Any], !query.isEmpty {
            let pairs = query.compactMap { k, v -> String? in
                if v is NSNull { return nil }
                return "\(DirectHttp.urlEncode(k))=\(DirectHttp.urlEncode("\(v)"))"
            }
            if !pairs.isEmpty {
                rawUrl += (rawUrl.contains("?") ? "&" : "?") + pairs.joined(separator: "&")
            }
        }
        let method = (jsonStr(p, "method").isEmpty ? "GET" : jsonStr(p, "method")).uppercased()
        var headers: [String: String] = [:]
        if let hdrObj = p["headers"] as? [String: Any] {
            for (k, v) in hdrObj { headers[k] = "\(v)" }
        }
        if let ua = p["userAgent"] as? String, !ua.isEmpty {
            headers["User-Agent"] = ua
        }

        let useCookies = (p["cookies"] as? Bool) ?? true
        let host = URL(string: rawUrl)?.host ?? ""
        if useCookies && !host.isEmpty {
            let jarHeader = jscQueue.sync { buildCookieHeader(forHost: host) }
            if !jarHeader.isEmpty {
                if let existingKey = headers.keys.first(where: { $0.lowercased() == "cookie" }) {
                    headers[existingKey] = DirectHttp.mergeCookies(jarHeader, headers[existingKey] ?? "")
                } else {
                    headers["Cookie"] = jarHeader
                }
            }
        }

        var contentType: String?
        var bodyData: Data?
        if let jsonVal = p["json"], !(jsonVal is NSNull) {
            contentType = "application/json; charset=utf-8"
            bodyData = try? JSONSerialization.data(withJSONObject: jsonVal)
        } else if let formVal = p["form"], !(formVal is NSNull) {
            contentType = "application/x-www-form-urlencoded; charset=utf-8"
            if let formDict = formVal as? [String: Any] {
                let encoded = formDict.map { "\(DirectHttp.urlEncode($0.key))=\(DirectHttp.urlEncode("\($0.value)"))" }.joined(separator: "&")
                bodyData = Data(encoded.utf8)
            } else {
                bodyData = Data("\(formVal)".utf8)
            }
        } else if let b64 = p["bodyBase64"] as? String, !b64.isEmpty {
            bodyData = PluginCryptoOps.decodeBase64Flexible(b64)
        }

        let followRedirects = jsonStr(p, "redirect").lowercased() != "manual"
        let insecureLocalTls = (p["insecureLocalTls"] as? Bool) ?? false
        let timeoutSec = Double(min(max(jsonInt(p, "timeout", fallback: 20_000), 2_000), 30_000)) / 1000.0

        guard let resp = await DirectHttp.send(
            method: method,
            urlStr: rawUrl,
            contentType: contentType,
            body: bodyData,
            headers: headers,
            timeout: timeoutSec,
            followRedirects: followRedirects,
            insecureLocalTls: insecureLocalTls
        ) else {
            throw NSError(domain: "CodaJsc", code: 22, userInfo: [NSLocalizedDescriptionKey: "网络请求失败：\(rawUrl)"])
        }

        if useCookies && !host.isEmpty && !resp.setCookieLines.isEmpty {
            jscQueue.sync { ingestSetCookies(defaultHost: host, lines: resp.setCookieLines) }
        }

        let bodyId = UUID().uuidString
        jscQueue.sync {
            if recentBodies.count >= 12 { recentBodies.removeFirst(recentBodies.count - 11) }
            recentBodies.append((id: bodyId, data: resp.data))
        }
        return [
            "status": resp.statusCode,
            "statusText": resp.statusText,
            "url": resp.finalUrl,
            "redirected": resp.finalUrl != rawUrl,
            "headers": resp.headers,
            "setCookies": resp.setCookieLines,
            "bodyId": bodyId,
            "text": resp.text,
        ]
    }

    private func domainMatches(_ cookieDomain: String, host: String) -> Bool {
        let d = cookieDomain.trimmingCharacters(in: CharacterSet(charactersIn: ". ")).lowercased()
        let h = host.trimmingCharacters(in: .whitespaces).lowercased()
        if d.isEmpty || h.isEmpty { return true }
        return h == d || h.hasSuffix(".\(d)")
    }

    private func buildCookieHeader(forHost host: String) -> String {
        cookies.compactMap { c in
            let dom = jsonStr(c, "domain")
            let name = jsonStr(c, "name")
            let val = jsonStr(c, "value")
            guard !name.isEmpty, !val.isEmpty, dom.isEmpty || domainMatches(dom, host: host) else { return nil }
            return "\(name)=\(val)"
        }.joined(separator: "; ")
    }

    private func ingestSetCookies(defaultHost: String, lines: [String]) {
        for line in lines {
            let parts = line.split(separator: ";")
            guard let pair = parts.first else { continue }
            let trimmed = String(pair).trimmingCharacters(in: .whitespaces)
            guard let eq = trimmed.firstIndex(of: "=") else { continue }
            let name = String(trimmed[..<eq]).trimmingCharacters(in: .whitespaces)
            let value = String(trimmed[trimmed.index(after: eq)...]).trimmingCharacters(in: .whitespaces)
            var domain = defaultHost
            for attr in parts.dropFirst() {
                let a = String(attr).trimmingCharacters(in: .whitespaces)
                if a.lowercased().hasPrefix("domain=") {
                    domain = String(a.dropFirst(7)).trimmingCharacters(in: CharacterSet(charactersIn: ". "))
                }
            }
            guard !name.isEmpty else { continue }
            cookies.removeAll { jsonStr($0, "name") == name && jsonStr($0, "domain").lowercased() == domain.lowercased() }
            if !value.isEmpty {
                cookies.append(["name": name, "value": value, "domain": domain])
            }
        }
        saveCookies()
    }

    private func listCookies(domain: String?) -> [[String: Any]] {
        cookies.filter { domain == nil || domainMatches(jsonStr($0, "domain"), host: domain!) }
    }

    private func getCookie(name: String, domain: String?) -> String? {
        cookies.first(where: {
            jsonStr($0, "name") == name && (domain == nil || domainMatches(jsonStr($0, "domain"), host: domain!))
        }).map { jsonStr($0, "value") }
    }

    private func setCookie(_ obj: [String: Any]) {
        let name = jsonStr(obj, "name")
        let domain = jsonStr(obj, "domain").trimmingCharacters(in: CharacterSet(charactersIn: ". "))
        guard !name.isEmpty else { return }
        cookies.removeAll { jsonStr($0, "name") == name && jsonStr($0, "domain").lowercased() == domain.lowercased() }
        cookies.append(["name": name, "value": jsonStr(obj, "value"), "domain": domain, "path": jsonStr(obj, "path").isEmpty ? "/" : jsonStr(obj, "path")])
        saveCookies()
    }

    private func removeCookies(name: String?, domain: String?) {
        cookies.removeAll { c in
            (name == nil || jsonStr(c, "name") == name) && (domain == nil || domainMatches(jsonStr(c, "domain"), host: domain!))
        }
        saveCookies()
    }

    private func loadPersistedState() {
        if let raw = storage.getString("coda_plugin_cookies_\(plugin.id)"),
           let data = raw.data(using: .utf8),
           let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] {
            cookies = arr
        }
        if let raw = storage.getString("coda_plugin_kv_\(plugin.id)") {
            kvMap = Self.parseJsonObject(raw)
        }
        if let raw = storage.getString("coda_plugin_sec_\(plugin.id)"),
           let data = raw.data(using: .utf8),
           let dict = try? JSONSerialization.jsonObject(with: data) as? [String: String] {
            secretsMap = dict
        }
    }

    private func saveCookies() {
        if let data = try? JSONSerialization.data(withJSONObject: cookies),
           let str = String(data: data, encoding: .utf8) {
            storage.putString("coda_plugin_cookies_\(plugin.id)", str)
        }
    }

    private func saveKv() {
        storage.putString("coda_plugin_kv_\(plugin.id)", Self.encodeJsonObject(kvMap))
    }

    private func saveSecrets() {
        storage.putString("coda_plugin_sec_\(plugin.id)", Self.encodeJsonObject(secretsMap))
    }

    private static func loadOrCreateDeviceId(_ storage: PluginLocalStorage) -> String {
        let k = "coda_device_id_v1"
        if let existing = storage.getString(k), !existing.isEmpty { return existing }
        let id = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
        storage.putString(k, id)
        return id
    }

    private static func parseJsonObject(_ raw: String) -> [String: Any] {
        guard let data = raw.data(using: .utf8),
              let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return [:]
        }
        return dict
    }

    private static func encodeJsonObject(_ dict: [String: Any]) -> String {
        guard let data = try? JSONSerialization.data(withJSONObject: dict),
              let str = String(data: data, encoding: .utf8) else {
            return "{}"
        }
        return str
    }
}
#else
final class JscPluginHost: @unchecked Sendable {
    let plugin: InstalledLocalPlugin

    init(plugin: InstalledLocalPlugin, storage: PluginLocalStorage) {
        self.plugin = plugin
    }

    var registeredSources: [RegisteredSourceMeta] { [] }
    func hasCapability(sourceId: String, cap: String) -> Bool { false }
    func ensureBooted() async throws {
        throw NSError(domain: "CodaJsc", code: 99, userInfo: [NSLocalizedDescriptionKey: "当前平台不支持本地 JavaScriptCore 插件引擎"])
    }
    func invoke(sourceId: String, capability: String, method: String, args: [Any] = []) async throws -> Any? { nil }
    func inspectAuth(sourceId: String) async throws -> [String: Any] { ["supported": false] }
    func close() {}
}
#endif
