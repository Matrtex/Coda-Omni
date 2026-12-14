// Apple 端原生 JavaScriptCore .codaplugin（格式 1）沙盒宿主引擎（不内置任何商业平台插件）。

import Foundation
#if canImport(JavaScriptCore)
import JavaScriptCore

public struct PluginManifestModel: Codable, Identifiable {
    public let coda: Int
    public let id: String
    public let version: String
    public let main: String
    public let hosts: [String]?

    public init(coda: Int, id: String, version: String, main: String, hosts: [String]? = nil) {
        self.coda = coda
        self.id = id
        self.version = version
        self.main = main
        self.hosts = hosts
    }
}

public final class PluginSandboxRuntime {
    private let context: JSContext
    public let manifest: PluginManifestModel
    private let allowedHosts: [String]
    public private(set) var registeredSourceIds: [String] = []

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
        bootstrapHostEnvironment()
        context.evaluateScript("var module = { exports: {} }; var exports = module.exports;")
        context.evaluateScript(scriptSource)
        if let exception = context.exception {
            throw NSError(domain: "CodaOmniPlugin", code: 3, userInfo: [NSLocalizedDescriptionKey: exception.toString() ?? "脚本加载异常"])
        }
    }

    public func isHostAllowed(_ urlString: String) -> Bool {
        guard let url = URL(string: urlString), let host = url.host?.lowercased() else { return false }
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

    private func bootstrapHostEnvironment() {
        let registerBlock: @convention(block) (JSValue) -> Void = { [weak self] def in
            if let sourceId = def.forProperty("id")?.toString(), !sourceId.isEmpty {
                self?.registeredSourceIds.append(sourceId)
            }
        }
        let hostCheckBlock: @convention(block) (String) -> Bool = { [weak self] url in
            self?.isHostAllowed(url) ?? false
        }

        context.setObject(registerBlock, forKeyedSubscript: "__codaRegisterSource" as NSString)
        context.setObject(hostCheckBlock, forKeyedSubscript: "__codaIsHostAllowed" as NSString)
        context.evaluateScript("""
            var __codaHost = {
                version: '0.2.0',
                sources: {
                    register: function(def) { __codaRegisterSource(def); return { id: def.id, changed: function() {} }; },
                    error: function(code, msg) { var e = new Error(msg || code); e.code = code; return e; }
                },
                net: { isAllowed: function(url) { return __codaIsHostAllowed(url); } },
                device: { platform: 'ios', language: 'zh-Hans' }
            };
        """)
    }

    public func activate() {
        context.evaluateScript("if (typeof module.exports.activate === 'function') { module.exports.activate(__codaHost); }")
    }
}
#endif
