// Apple 全端纯 Swift .codaplugin ZIP 解包、SHA-256 校验、清单解析、插件中心目录拉取与安全安装卸载。

import Compression
import Foundation

public protocol PluginLocalStorage: AnyObject {
    func getString(_ key: String) -> String?
    func putString(_ key: String, _ value: String)
    func remove(_ key: String)
    func pluginsDirectory() -> URL
}

public final class UserDefaultsPluginStorage: PluginLocalStorage {
    private let defaults: UserDefaults
    private let customDir: URL?

    public init(defaults: UserDefaults = .standard, pluginsDir: URL? = nil) {
        self.defaults = defaults
        self.customDir = pluginsDir
    }

    public func getString(_ key: String) -> String? {
        defaults.string(forKey: key)
    }

    public func putString(_ key: String, _ value: String) {
        defaults.set(value, forKey: key)
    }

    public func remove(_ key: String) {
        defaults.removeObject(forKey: key)
    }

    public func pluginsDirectory() -> URL {
        if let customDir {
            try? FileManager.default.createDirectory(at: customDir, withIntermediateDirectories: true)
            return customDir
        }
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.temporaryDirectory
        let dir = base.appendingPathComponent("CodaOmni/plugins", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }
}

public final class MemoryPluginStorage: PluginLocalStorage {
    private var kv: [String: String] = [:]
    private let lock = NSLock()
    private let dir: URL

    public init() {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("coda-omni-test-plugins-\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)
        self.dir = tmp
    }

    deinit {
        try? FileManager.default.removeItem(at: dir)
    }

    public func getString(_ key: String) -> String? {
        lock.lock(); defer { lock.unlock() }
        return kv[key]
    }

    public func putString(_ key: String, _ value: String) {
        lock.lock(); defer { lock.unlock() }
        kv[key] = value
    }

    public func remove(_ key: String) {
        lock.lock(); defer { lock.unlock() }
        kv.removeValue(forKey: key)
    }

    public func pluginsDirectory() -> URL { dir }
}

public struct InstalledLocalPlugin: Codable, Equatable, Sendable {
    public let id: String
    public let name: String
    public let shortName: String
    public let version: String
    public let description: String
    public let entry: String
    public let sourceId: String
    public let brandColor: String
    public let glyph: String
    public let iconPath: String?
    public let overseas: Bool
    public let order: Int
    public let sha256: String
    public let mode: String
    public let dirPath: String
    public let localesJson: String

    public var enabled: Bool { mode != "disabled" }

    public var iconUrl: String? {
        guard let iconPath, !iconPath.isEmpty, FileManager.default.fileExists(atPath: iconPath) else { return nil }
        return URL(fileURLWithPath: iconPath).absoluteString
    }

    public func withMode(_ nextMode: String, order nextOrder: Int? = nil) -> InstalledLocalPlugin {
        InstalledLocalPlugin(
            id: id, name: name, shortName: shortName, version: version,
            description: description, entry: entry, sourceId: sourceId,
            brandColor: brandColor, glyph: glyph, iconPath: iconPath,
            overseas: overseas, order: nextOrder ?? order, sha256: sha256,
            mode: nextMode, dirPath: dirPath, localesJson: localesJson
        )
    }
}

public enum PluginZipInstaller {
    private static let indexKey = "coda_local_plugins_index_v1"
    private static let hubUrlKey = "coda_local_hub_url_v1"

    public static func loadHubUrl(_ storage: PluginLocalStorage) -> String {
        storage.getString(hubUrlKey)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
    }

    public static func saveHubUrl(_ storage: PluginLocalStorage, url: String) {
        let clean = normalizeCatalogUrl(url)
        if clean.isEmpty {
            storage.remove(hubUrlKey)
        } else {
            storage.putString(hubUrlKey, clean)
        }
    }

    public static func normalizeCatalogUrl(_ raw: String) -> String {
        CommunityPluginDiscovery.normalizeHubOrDeepLink(raw)
    }

    public static func resolveRelativeUrl(baseUrl: String, candidate: String?) -> String {
        guard let raw = candidate?.trimmingCharacters(in: .whitespacesAndNewlines), !raw.isEmpty else { return "" }
        let lower = raw.lowercased()
        if lower.hasPrefix("http://") || lower.hasPrefix("https://") || lower.hasPrefix("file://") {
            return raw
        }
        guard let base = URL(string: baseUrl),
              let resolved = URL(string: raw, relativeTo: base)?.absoluteURL else {
            return raw
        }
        return resolved.absoluteString
    }

    public static func loadInstalledPlugins(_ storage: PluginLocalStorage) -> [InstalledLocalPlugin] {
        guard let raw = storage.getString(indexKey),
              let data = raw.data(using: .utf8),
              let decoded = try? JSONDecoder().decode([InstalledLocalPlugin].self, from: data) else {
            return []
        }
        return decoded
            .filter { FileManager.default.fileExists(atPath: $0.dirPath) }
            .sorted { a, b in
                if a.order != b.order { return a.order < b.order }
                if a.name != b.name { return a.name < b.name }
                return a.id < b.id
            }
    }

    public static func saveInstalledPlugins(_ storage: PluginLocalStorage, _ list: [InstalledLocalPlugin]) {
        guard let data = try? JSONEncoder().encode(list),
              let str = String(data: data, encoding: .utf8) else { return }
        storage.putString(indexKey, str)
    }

    public static func installFromUrl(
        _ storage: PluginLocalStorage,
        url: String,
        expectedSha256: String? = nil
    ) async throws -> InstalledLocalPlugin {
        var candidates = [url.trimmingCharacters(in: .whitespacesAndNewlines)]
        if let fb = CommunityPluginDiscovery.deriveFallbackDownloadUrl(url) {
            candidates.append(fb)
        }
        var lastError: Error?
        for target in candidates {
            if let resp = await DirectHttp.get(target, timeout: 25),
               (200...299).contains(resp.statusCode),
               !resp.data.isEmpty {
                return try installFromZipData(storage, zipData: resp.data, expectedSha256: expectedSha256)
            } else {
                lastError = NSError(domain: "CodaPlugin", code: 101, userInfo: [NSLocalizedDescriptionKey: "下载插件包失败：\(target)"])
            }
        }
        throw lastError ?? NSError(domain: "CodaPlugin", code: 101, userInfo: [NSLocalizedDescriptionKey: "下载插件包失败：\(url)"])
    }

    public static func installFromZipData(
        _ storage: PluginLocalStorage,
        zipData: Data,
        expectedSha256: String? = nil
    ) throws -> InstalledLocalPlugin {
        let actualSha = DirectHttp.sha256Hex(zipData)
        let expected = expectedSha256?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() ?? ""
        if !expected.isEmpty && actualSha != expected {
            throw NSError(domain: "CodaPlugin", code: 103, userInfo: [NSLocalizedDescriptionKey: "插件包 SHA-256 校验失败，已拒绝安装"])
        }

        let entries = try extractZipEntries(from: zipData)
        guard let manifestData = entries["plugin.json"],
              let manifest = (try? JSONSerialization.jsonObject(with: manifestData)) as? [String: Any] else {
            throw NSError(domain: "CodaPlugin", code: 104, userInfo: [NSLocalizedDescriptionKey: "插件包缺少有效的 plugin.json 清单"])
        }

        let pluginId = jsonStr(manifest, "id")
        let validId = !pluginId.isEmpty && pluginId.count <= 64
            && pluginId.allSatisfy { $0.isLetter || $0.isNumber || $0 == "." || $0 == "_" || $0 == "-" }
        guard validId else {
            throw NSError(domain: "CodaPlugin", code: 105, userInfo: [NSLocalizedDescriptionKey: "非法插件 ID: \(pluginId)"])
        }

        let mainStr = jsonStr(manifest, "main")
        let entryStr = jsonStr(manifest, "entry")
        let entryFile = !mainStr.isEmpty ? mainStr : (!entryStr.isEmpty ? entryStr : "main.js")
        guard entries[entryFile] != nil else {
            throw NSError(domain: "CodaPlugin", code: 106, userInfo: [NSLocalizedDescriptionKey: "插件包缺少入口脚本: \(entryFile)"])
        }

        let rootDir = storage.pluginsDirectory()
        let pluginDir = rootDir.appendingPathComponent(pluginId, isDirectory: true).standardizedFileURL
        try? FileManager.default.removeItem(at: pluginDir)
        try FileManager.default.createDirectory(at: pluginDir, withIntermediateDirectories: true)

        let rootPrefix = pluginDir.path.hasSuffix("/") ? pluginDir.path : "\(pluginDir.path)/"
        for (relPath, content) in entries {
            let clean = relPath.replacingOccurrences(of: "\\", with: "/").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            if clean.isEmpty || clean.contains("..") { continue }
            let target = pluginDir.appendingPathComponent(clean).standardizedFileURL
            guard target.path.hasPrefix(rootPrefix) else { continue }
            try FileManager.default.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
            try content.write(to: target)
        }

        let firstSrc = (manifest["sources"] as? [[String: Any]])?.first
        let firstMark = firstSrc?["mark"] as? [String: Any]
        let sourceId = jsonStr(firstSrc, "id").isEmpty ? pluginId : jsonStr(firstSrc, "id")
        let name = extractLocalized(manifest["name"]) ?? pluginId
        let shortName = extractLocalized(firstSrc?["shortName"])
            ?? extractLocalized(manifest["shortName"])
            ?? name
        let desc = extractLocalized(manifest["description"]) ?? ""
        let palette = (firstMark?["palette"] as? [String])
            ?? (firstSrc?["palette"] as? [String])
            ?? (manifest["palette"] as? [String])
            ?? []
        let brandColor = !jsonStr(manifest, "brandColor").isEmpty
            ? jsonStr(manifest, "brandColor")
            : (!jsonStr(firstSrc, "brandColor").isEmpty ? jsonStr(firstSrc, "brandColor") : (palette.first ?? "#5E9EFF"))
        let glyph = !jsonStr(manifest, "glyph").isEmpty
            ? jsonStr(manifest, "glyph")
            : (!jsonStr(firstMark, "glyph").isEmpty
                ? jsonStr(firstMark, "glyph")
                : (!jsonStr(firstSrc, "glyph").isEmpty ? jsonStr(firstSrc, "glyph") : String(shortName.prefix(1))))
        let iconRel = !jsonStr(manifest, "icon").isEmpty
            ? jsonStr(manifest, "icon")
            : (!jsonStr(firstMark, "image").isEmpty
                ? jsonStr(firstMark, "image")
                : (!jsonStr(firstSrc, "icon").isEmpty ? jsonStr(firstSrc, "icon") : (entries["assets/icon.png"] != nil ? "assets/icon.png" : "")))
        let iconPath: String? = iconRel.isEmpty ? nil : {
            let p = pluginDir.appendingPathComponent(iconRel).standardizedFileURL.path
            return FileManager.default.fileExists(atPath: p) ? p : nil
        }()
        let localesJson = entries["locales/zh-Hans.json"].flatMap { String(data: $0, encoding: .utf8) } ?? "{}"

        var existing = loadInstalledPlugins(storage)
        let prevMode = existing.first(where: { $0.id == pluginId })?.mode ?? "enabled"
        let record = InstalledLocalPlugin(
            id: pluginId,
            name: name,
            shortName: shortName,
            version: jsonStr(manifest, "version").isEmpty ? "1.0.0" : jsonStr(manifest, "version"),
            description: desc,
            entry: entryFile,
            sourceId: sourceId,
            brandColor: brandColor,
            glyph: glyph.isEmpty ? "♪" : glyph,
            iconPath: iconPath,
            overseas: (manifest["overseas"] as? Bool) ?? false,
            order: jsonInt(manifest, "order", fallback: 100),
            sha256: actualSha,
            mode: prevMode,
            dirPath: pluginDir.path,
            localesJson: localesJson
        )
        existing.removeAll { $0.id == pluginId }
        existing.append(record)
        saveInstalledPlugins(storage, existing)
        return record
    }

    public static func uninstall(_ storage: PluginLocalStorage, pluginId: String) -> Bool {
        var list = loadInstalledPlugins(storage)
        guard let target = list.first(where: { $0.id == pluginId || $0.sourceId == pluginId }) else {
            return false
        }
        list.removeAll { $0.id == target.id }
        saveInstalledPlugins(storage, list)
        try? FileManager.default.removeItem(atPath: target.dirPath)
        storage.remove("coda_plugin_auth_\(target.sourceId)")
        storage.remove("coda_plugin_cookies_\(target.id)")
        storage.remove("coda_plugin_kv_\(target.id)")
        storage.remove("coda_plugin_sec_\(target.id)")
        return true
    }

    public static func fetchHubCatalog(_ storage: PluginLocalStorage, rawRepoUrl: String) async throws -> BootstrapCatalogResult {
        let normalized = normalizeCatalogUrl(rawRepoUrl)
        guard !normalized.isEmpty else {
            return BootstrapCatalogResult(configured: false, repoUrl: "", catalogName: "", items: [])
        }
        guard let resp = await DirectHttp.get(normalized, timeout: 12) else {
            throw NSError(domain: "CodaPlugin", code: 201, userInfo: [NSLocalizedDescriptionKey: "无法连接插件中心：\(normalized)"])
        }
        guard (200...299).contains(resp.statusCode), let root = resp.jsonObject() else {
            throw NSError(domain: "CodaPlugin", code: 202, userInfo: [NSLocalizedDescriptionKey: "插件中心返回异常 HTTP \(resp.statusCode)"])
        }
        let catalogName = !jsonStr(root, "name").isEmpty
            ? jsonStr(root, "name")
            : (!jsonStr(root, "catalogName").isEmpty ? jsonStr(root, "catalogName") : "音乐平台扩展中心")
        let rows = (root["plugins"] as? [[String: Any]]) ?? (root["availablePlatforms"] as? [[String: Any]]) ?? []
        let installedMap = Dictionary(uniqueKeysWithValues: loadInstalledPlugins(storage).map { ($0.id, $0) })

        let items: [PluginRepoEntry] = rows.compactMap { row in
            let id = jsonStr(row, "id")
            let dl = resolveRelativeUrl(baseUrl: normalized, candidate: jsonStr(row, "url"))
            guard !id.isEmpty, !dl.isEmpty else { return nil }
            let ver = jsonStr(row, "version").isEmpty ? "1.0.0" : jsonStr(row, "version")
            let inst = installedMap[id]
            let badges = (row["authBadges"] as? [String]) ?? []
            let rawIcon = resolveRelativeUrl(baseUrl: normalized, candidate: row["iconUrl"] as? String)
            return PluginRepoEntry(
                id: id,
                name: jsonStr(row, "name").isEmpty ? id : jsonStr(row, "name"),
                shortName: jsonStr(row, "shortName").isEmpty ? (jsonStr(row, "name").isEmpty ? id : jsonStr(row, "name")) : jsonStr(row, "shortName"),
                version: ver,
                installedVersion: inst?.version ?? "",
                description: jsonStr(row, "description").isEmpty ? "按需下载至本地沙盒运行" : jsonStr(row, "description"),
                brandColor: jsonStr(row, "brandColor").isEmpty ? "#5E9EFF" : jsonStr(row, "brandColor"),
                glyph: jsonStr(row, "glyph").isEmpty ? "♪" : jsonStr(row, "glyph"),
                iconUrl: rawIcon.isEmpty ? nil : rawIcon,
                authBadges: badges,
                url: dl,
                sha256: jsonStr(row, "sha256").isEmpty ? nil : jsonStr(row, "sha256"),
                order: jsonInt(row, "order", fallback: 100),
                installed: inst != nil,
                updateAvailable: inst != nil && compareSemver(ver, inst?.version ?? "0.0.0") > 0,
                enabled: inst?.enabled ?? false
            )
        }.sorted { $0.order != $1.order ? $0.order < $1.order : $0.id < $1.id }
        CommunityPluginDiscovery.syncInstalledOrders(storage, items: items)
        return BootstrapCatalogResult(
            configured: true,
            repoUrl: normalized,
            catalogName: catalogName,
            items: items,
            discoveryMode: "custom",
            disclaimerAccepted: CommunityPluginDiscovery.isDisclaimerAccepted(storage)
        )
    }

    public static func compareSemver(_ a: String, _ b: String) -> Int {
        func parse(_ s: String) -> [Int] {
            let trimmed = s.trimmingCharacters(in: CharacterSet(charactersIn: "vV "))
            return trimmed.split(separator: ".").map { part in
                Int(part.prefix(while: { $0.isNumber })) ?? 0
            }
        }
        let pa = parse(a)
        let pb = parse(b)
        let count = max(pa.count, pb.count)
        for i in 0..<count {
            let diff = (i < pa.count ? pa[i] : 0) - (i < pb.count ? pb[i] : 0)
            if diff != 0 { return diff }
        }
        return 0
    }

    /// 纯 Swift ZIP 解包器（读取中央目录，支持 STORED 与 DEFLATE 两种压缩算法）。
    public static func extractZipEntries(from data: Data) throws -> [String: Data] {
        let bytes = [UInt8](data)
        guard bytes.count >= 22 else {
            throw NSError(domain: "CodaZip", code: 1, userInfo: [NSLocalizedDescriptionKey: "无效 ZIP 文件"])
        }
        let minOffset = max(0, bytes.count - 65557)
        var eocdOffset = -1
        for i in stride(from: bytes.count - 22, through: minOffset, by: -1) {
            if bytes[i] == 0x50 && bytes[i + 1] == 0x4B && bytes[i + 2] == 0x05 && bytes[i + 3] == 0x06 {
                eocdOffset = i
                break
            }
        }
        guard eocdOffset >= 0 else {
            throw NSError(domain: "CodaZip", code: 2, userInfo: [NSLocalizedDescriptionKey: "ZIP 缺少中央目录结束标记"])
        }
        let totalEntries = Int(readU16(bytes, eocdOffset + 10))
        let cdOffset = Int(readU32(bytes, eocdOffset + 16))
        var cursor = cdOffset
        var result: [String: Data] = [:]

        for _ in 0..<totalEntries {
            guard cursor + 46 <= bytes.count, readU32(bytes, cursor) == 0x0201_4B50 else { break }
            let method = readU16(bytes, cursor + 10)
            let compSize = Int(readU32(bytes, cursor + 20))
            let uncompSize = Int(readU32(bytes, cursor + 24))
            let nameLen = Int(readU16(bytes, cursor + 28))
            let extraLen = Int(readU16(bytes, cursor + 30))
            let commentLen = Int(readU16(bytes, cursor + 32))
            let localOffset = Int(readU32(bytes, cursor + 42))

            let nameStart = cursor + 46
            guard nameStart + nameLen <= bytes.count else { break }
            let rawName = String(bytes: bytes[nameStart..<(nameStart + nameLen)], encoding: .utf8) ?? ""
            cursor = nameStart + nameLen + extraLen + commentLen

            let cleanName = rawName.replacingOccurrences(of: "\\", with: "/").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
            if cleanName.isEmpty || rawName.hasSuffix("/") || cleanName.contains("..") { continue }

            guard localOffset + 30 <= bytes.count, readU32(bytes, localOffset) == 0x0403_4B50 else { continue }
            let localNameLen = Int(readU16(bytes, localOffset + 26))
            let localExtraLen = Int(readU16(bytes, localOffset + 28))
            let dataStart = localOffset + 30 + localNameLen + localExtraLen
            guard dataStart + compSize <= bytes.count else { continue }

            let payload = Data(bytes[dataStart..<(dataStart + compSize)])
            if method == 0 {
                result[cleanName] = payload
            } else if method == 8 {
                result[cleanName] = try rawInflate(payload, expectedSize: max(uncompSize, 1024))
            }
        }
        return result
    }

    /// 纯 Swift STORED ZIP 打包器（供单元测试与本地打包使用）。
    public static func createStoredZip(entries: [String: Data]) -> Data {
        var out = Data()
        var centralDir = Data()
        let sortedKeys = entries.keys.sorted()

        for name in sortedKeys {
            guard let body = entries[name], let nameData = name.data(using: .utf8) else { continue }
            let localOffset = UInt32(out.count)
            let crc = crc32(body)
            let size = UInt32(body.count)

            appendU32(&out, 0x0403_4B50)
            appendU16(&out, 20)
            appendU16(&out, 0)
            appendU16(&out, 0)
            appendU16(&out, 0)
            appendU16(&out, 0)
            appendU32(&out, crc)
            appendU32(&out, size)
            appendU32(&out, size)
            appendU16(&out, UInt16(nameData.count))
            appendU16(&out, 0)
            out.append(nameData)
            out.append(body)

            appendU32(&centralDir, 0x0201_4B50)
            appendU16(&centralDir, 20)
            appendU16(&centralDir, 20)
            appendU16(&centralDir, 0)
            appendU16(&centralDir, 0)
            appendU16(&centralDir, 0)
            appendU16(&centralDir, 0)
            appendU32(&centralDir, crc)
            appendU32(&centralDir, size)
            appendU32(&centralDir, size)
            appendU16(&centralDir, UInt16(nameData.count))
            appendU16(&centralDir, 0)
            appendU16(&centralDir, 0)
            appendU16(&centralDir, 0)
            appendU16(&centralDir, 0)
            appendU32(&centralDir, 0)
            appendU32(&centralDir, localOffset)
            centralDir.append(nameData)
        }

        let cdOffset = UInt32(out.count)
        let cdSize = UInt32(centralDir.count)
        out.append(centralDir)

        appendU32(&out, 0x0605_4B50)
        appendU16(&out, 0)
        appendU16(&out, 0)
        appendU16(&out, UInt16(sortedKeys.count))
        appendU16(&out, UInt16(sortedKeys.count))
        appendU32(&out, cdSize)
        appendU32(&out, cdOffset)
        appendU16(&out, 0)
        return out
    }

    static func rawInflate(_ input: Data, expectedSize: Int = 65536) throws -> Data {
        if input.isEmpty { return Data() }
        var capacity = max(expectedSize + 64, input.count * 4, 4096)
        for _ in 0..<8 {
            var dst = [UInt8](repeating: 0, count: capacity)
            let decodedCount: Int = input.withUnsafeBytes { rawBuf in
                guard let srcPtr = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return 0 }
                return compression_decode_buffer(&dst, capacity, srcPtr, input.count, nil, COMPRESSION_ZLIB)
            }
            if decodedCount > 0 && decodedCount < capacity {
                return Data(dst.prefix(decodedCount))
            }
            if decodedCount == 0 {
                throw NSError(domain: "CodaZip", code: 3, userInfo: [NSLocalizedDescriptionKey: "DEFLATE 解压失败"])
            }
            capacity *= 2
        }
        throw NSError(domain: "CodaZip", code: 4, userInfo: [NSLocalizedDescriptionKey: "DEFLATE 解压超出缓冲区上限"])
    }

    static func rawDeflate(_ input: Data) throws -> Data {
        if input.isEmpty { return Data([0x03, 0x00]) }
        let capacity = max(input.count + 512, 1024)
        var dst = [UInt8](repeating: 0, count: capacity)
        let encodedCount: Int = input.withUnsafeBytes { rawBuf in
            guard let srcPtr = rawBuf.bindMemory(to: UInt8.self).baseAddress else { return 0 }
            return compression_encode_buffer(&dst, capacity, srcPtr, input.count, nil, COMPRESSION_ZLIB)
        }
        guard encodedCount > 0 else {
            throw NSError(domain: "CodaZip", code: 5, userInfo: [NSLocalizedDescriptionKey: "DEFLATE 压缩失败"])
        }
        return Data(dst.prefix(encodedCount))
    }

    static func crc32(_ data: Data) -> UInt32 {
        var crc: UInt32 = 0xFFFF_FFFF
        for b in data {
            crc ^= UInt32(b)
            for _ in 0..<8 {
                crc = (crc & 1) != 0 ? ((crc >> 1) ^ 0xEDB8_8320) : (crc >> 1)
            }
        }
        return crc ^ 0xFFFF_FFFF
    }

    private static func extractLocalized(_ raw: Any?) -> String? {
        if let s = raw as? String, !s.isEmpty { return s }
        if let dict = raw as? [String: Any] {
            return (dict["zh-Hans"] as? String) ?? (dict["en"] as? String) ?? (dict.values.first as? String)
        }
        return nil
    }

    private static func readU16(_ b: [UInt8], _ o: Int) -> UInt16 {
        UInt16(b[o]) | (UInt16(b[o + 1]) << 8)
    }

    private static func readU32(_ b: [UInt8], _ o: Int) -> UInt32 {
        UInt32(b[o]) | (UInt32(b[o + 1]) << 8) | (UInt32(b[o + 2]) << 16) | (UInt32(b[o + 3]) << 24)
    }

    private static func appendU16(_ d: inout Data, _ v: UInt16) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
    }

    private static func appendU32(_ d: inout Data, _ v: UInt32) {
        d.append(UInt8(v & 0xFF))
        d.append(UInt8((v >> 8) & 0xFF))
        d.append(UInt8((v >> 16) & 0xFF))
        d.append(UInt8((v >> 24) & 0xFF))
    }
}
