// Apple 端原生 JavaScriptCore .codaplugin（格式 1）完整沙盒宿主：支持 crypto、codec、storage、net 白名单与真实能力调用。

import Foundation
#if canImport(CryptoKit)
import CryptoKit
#endif
#if canImport(JavaScriptCore)
import JavaScriptCore

public struct PluginManifestModel: Codable, Identifiable {
    public let coda: Int
    public let id: String
    public let version: String
    public let main: String
    public let hosts: [String]?
    public let permissions: [String]?
    public let secrets: [String]?

    public init(
        coda: Int,
        id: String,
        version: String,
        main: String,
        hosts: [String]? = nil,
        permissions: [String]? = nil,
        secrets: [String]? = nil
    ) {
        self.coda = coda
        self.id = id
        self.version = version
        self.main = main
        self.hosts = hosts
        self.permissions = permissions
        self.secrets = secrets
    }
}

public final class PluginSandboxRuntime {
    private let context: JSContext
    public let manifest: PluginManifestModel
    private let allowedHosts: [String]
    private let storagePrefix: String
    private let allowedSecrets: Set<String>
    public private(set) var registeredSourceIds: [String] = []
    public private(set) var logs: [String] = []

    public init(manifest: PluginManifestModel, scriptSource: String) throws {
        guard manifest.coda == 1 else {
            throw NSError(domain: "CodaOmniPlugin", code: 1, userInfo: [NSLocalizedDescriptionKey: "仅支持 coda=1 格式插件"])
        }
        guard let ctx = JSContext() else {
            throw NSError(domain: "CodaOmniPlugin", code: 2, userInfo: [NSLocalizedDescriptionKey: "无法初始化 JavaScriptCore 上下文"])
        }
        self.context = ctx
        self.manifest = manifest
        self.allowedHosts = manifest.hosts ?? []
        self.storagePrefix = "coda_plugin_kv_\(manifest.id)_"
        self.allowedSecrets = Set(manifest.secrets ?? [])

        bootstrapHostEnvironment()
        context.evaluateScript("var module = { exports: {} }; var exports = module.exports;")
        context.evaluateScript(scriptSource)
        if let exception = context.exception {
            throw NSError(domain: "CodaOmniPlugin", code: 3, userInfo: [NSLocalizedDescriptionKey: exception.toString() ?? "脚本加载异常"])
        }
    }

    public func isHostAllowed(_ urlString: String) -> Bool {
        guard let url = URL(string: urlString),
              let scheme = url.scheme?.lowercased(),
              scheme == "https" || scheme == "http",
              let host = url.host?.lowercased() else {
            return false
        }
        if host == "localhost" || host == "127.0.0.1" || host.hasPrefix("169.254.") || host.hasPrefix("10.") || host.hasPrefix("192.168.") {
            return false
        }
        return allowedHosts.contains { pattern in
            let p = pattern.trimmingCharacters(in: .whitespaces).lowercased()
            if p == "*" { return true }
            if p.hasPrefix("*.") {
                let suffix = String(p.dropFirst(2))
                return host == suffix || host.hasSuffix(".\(suffix)")
            }
            return host == p
        }
    }

    public func activate() {
        context.evaluateScript("if (typeof module.exports.activate === 'function') { module.exports.activate(__codaHost); }")
    }

    public func invokeSearchSongs(sourceId: String, keyword: String, limit: Int = 20) -> [[String: Any]] {
        let escapedSource = escapeJsString(sourceId)
        let escapedKeyword = escapeJsString(keyword)
        let script = """
        (function() {
            var src = __codaSourceRegistry['\(escapedSource)'];
            if (!src || !src.capabilities || !src.capabilities['search@1']) return '[]';
            var res = src.capabilities['search@1'].searchSongs('\(escapedKeyword)', \(limit), 0);
            if (res && typeof res.then === 'function') return '[]';
            return JSON.stringify((res && res.items) ? res.items : []);
        })();
        """
        guard let jsonStr = context.evaluateScript(script)?.toString(),
              let data = jsonStr.data(using: .utf8),
              let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else {
            return []
        }
        return arr
    }

    public func invokeGetAudioSource(sourceId: String, songJson: String, quality: String) -> [String: Any]? {
        let escapedSource = escapeJsString(sourceId)
        let escapedQuality = escapeJsString(quality)
        let script = """
        (function() {
            var src = __codaSourceRegistry['\(escapedSource)'];
            if (!src || !src.capabilities || !src.capabilities['playback.audio@1']) return '';
            var song = \(songJson);
            var res = src.capabilities['playback.audio@1'].getAudioSource(song, '\(escapedQuality)');
            if (res && typeof res.then === 'function') return '';
            return res ? JSON.stringify(res) : '';
        })();
        """
        guard let jsonStr = context.evaluateScript(script)?.toString(),
              !jsonStr.isEmpty,
              let data = jsonStr.data(using: .utf8),
              let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return nil
        }
        return dict
    }

    private func bootstrapHostEnvironment() {
        let registerBlock: @convention(block) (JSValue) -> Void = { [weak self] def in
            if let sourceId = def.forProperty("id")?.toString(), !sourceId.isEmpty {
                self?.registeredSourceIds.append(sourceId)
            }
        }
        let hostCheckBlock: @convention(block) (String) -> Bool = { [weak self] url in
            self?.isHostAllowed(url) ?? false
        }
        let sha256Block: @convention(block) (String) -> String = { input in
            #if canImport(CryptoKit)
            let digest = SHA256.hash(data: Data(input.utf8))
            return digest.map { String(format: "%02x", $0) }.joined()
            #else
            return ""
            #endif
        }
        let base64EncodeBlock: @convention(block) (String) -> String = { input in
            Data(input.utf8).base64EncodedString()
        }
        let base64DecodeBlock: @convention(block) (String) -> String = { input in
            guard let data = Data(base64Encoded: input) else { return "" }
            return String(data: data, encoding: .utf8) ?? ""
        }
        let storageGetBlock: @convention(block) (String) -> String? = { [weak self] key in
            guard let self else { return nil }
            return UserDefaults.standard.string(forKey: self.storagePrefix + key)
        }
        let storageSetBlock: @convention(block) (String, String) -> Void = { [weak self] key, value in
            guard let self else { return }
            UserDefaults.standard.set(value, forKey: self.storagePrefix + key)
        }
        let logBlock: @convention(block) (String) -> Void = { [weak self] message in
            self?.logs.append(message)
        }

        context.setObject(registerBlock, forKeyedSubscript: "__codaRegisterSource" as NSString)
        context.setObject(hostCheckBlock, forKeyedSubscript: "__codaIsHostAllowed" as NSString)
        context.setObject(sha256Block, forKeyedSubscript: "__codaSha256" as NSString)
        context.setObject(base64EncodeBlock, forKeyedSubscript: "__codaB64Enc" as NSString)
        context.setObject(base64DecodeBlock, forKeyedSubscript: "__codaB64Dec" as NSString)
        context.setObject(storageGetBlock, forKeyedSubscript: "__codaStorageGet" as NSString)
        context.setObject(storageSetBlock, forKeyedSubscript: "__codaStorageSet" as NSString)
        context.setObject(logBlock, forKeyedSubscript: "__codaLog" as NSString)

        context.evaluateScript("""
            var __codaSourceRegistry = {};
            var __codaHost = {
                version: '0.2.0',
                sources: {
                    register: function(def) {
                        __codaSourceRegistry[def.id] = def;
                        __codaRegisterSource(def);
                        return { id: def.id, changed: function() {} };
                    },
                    error: function(code, msg) { var e = new Error(msg || code); e.code = code; return e; }
                },
                crypto: {
                    sha256: function(text) { return __codaSha256(String(text || '')); },
                    uuid: function() { return 'xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx'.replace(/[xy]/g, function(c) { var r = Math.random()*16|0; return (c==='x'?r:(r&0x3|0x8)).toString(16); }); }
                },
                codec: {
                    toBase64: function(text) { return __codaB64Enc(String(text || '')); },
                    fromBase64: function(b64) { return __codaB64Dec(String(b64 || '')); }
                },
                storage: {
                    get: function(key) {
                        var raw = __codaStorageGet(String(key));
                        if (!raw) return undefined;
                        try { return JSON.parse(raw); } catch (e) { return raw; }
                    },
                    set: function(key, val) {
                        __codaStorageSet(String(key), JSON.stringify(val));
                    }
                },
                log: {
                    info: function(msg) { __codaLog('[INFO] ' + msg); },
                    warn: function(msg) { __codaLog('[WARN] ' + msg); }
                },
                net: { isAllowed: function(url) { return __codaIsHostAllowed(url); } },
                device: { platform: 'apple', language: 'zh-Hans' }
            };
        """)
    }

    private func escapeJsString(_ raw: String) -> String {
        raw.replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "'", with: "\\'")
            .replacingOccurrences(of: "\n", with: "\\n")
    }
}
#endif
