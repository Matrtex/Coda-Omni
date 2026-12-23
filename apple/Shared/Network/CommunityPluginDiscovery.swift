// Apple 全端去中心化社区扩展自动发现与双通道下载辅助：基于开放 GitHub Topic 协议与 24h 本地缓存（零硬编码仓库）。

import Foundation

public enum CommunityPluginDiscovery {
    public static let communityTopic = "coda-omni-plugin"
    public static let defaultDiscoveryApi =
        "https://api.github.com/search/repositories?q=topic:coda-omni-plugin&sort=stars&order=desc&per_page=10"
    private static let cacheKey = "coda_community_catalog_cache_v2"
    private static let disclaimerKey = "coda_community_disclaimer_v1"
    private static let cacheTtlMs: Int64 = 10 * 60 * 1000

    public static func isDisclaimerAccepted(_ storage: PluginLocalStorage) -> Bool {
        storage.getString(disclaimerKey) == "1"
    }

    public static func setDisclaimerAccepted(_ storage: PluginLocalStorage, accepted: Bool) {
        if accepted {
            storage.putString(disclaimerKey, "1")
        } else {
            storage.remove(disclaimerKey)
        }
    }

    public static func deriveFallbackDownloadUrl(_ rawUrl: String) -> String? {
        let trimmed = rawUrl.trimmingCharacters(in: .whitespacesAndNewlines)
        let jsdPrefix = "https://cdn.jsdelivr.net/gh/"
        let rawPrefix = "https://raw.githubusercontent.com/"
        if trimmed.hasPrefix(jsdPrefix) {
            let rest = String(trimmed.dropFirst(jsdPrefix.count))
            let parts = rest.split(separator: "/", maxSplits: 2, omittingEmptySubsequences: false)
            guard parts.count == 3 else { return nil }
            let owner = String(parts[0])
            let repoBranch = String(parts[1]).split(separator: "@", maxSplits: 1, omittingEmptySubsequences: false)
            guard repoBranch.count == 2 else { return nil }
            let pathInRepo = String(parts[2])
            guard !owner.isEmpty, !repoBranch[0].isEmpty, !repoBranch[1].isEmpty, !pathInRepo.isEmpty else { return nil }
            return "\(rawPrefix)\(owner)/\(repoBranch[0])/\(repoBranch[1])/\(pathInRepo)"
        }
        if trimmed.hasPrefix(rawPrefix) {
            let rest = String(trimmed.dropFirst(rawPrefix.count))
            let parts = rest.split(separator: "/", maxSplits: 3, omittingEmptySubsequences: false)
            guard parts.count == 4, parts.allSatisfy({ !$0.isEmpty }) else { return nil }
            return "\(jsdPrefix)\(parts[0])/\(parts[1])@\(parts[2])/\(parts[3])"
        }
        return nil
    }

    public static func normalizeHubOrDeepLink(_ raw: String) -> String {
        var candidate = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !candidate.isEmpty else { return "" }
        if candidate.lowercased().hasPrefix("codaomni://"),
           let comps = URLComponents(string: candidate),
           let items = comps.queryItems,
           let extracted = items.first(where: { $0.name == "url" || $0.name == "repo" || $0.name == "source" })?.value?
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !extracted.isEmpty {
            candidate = extracted
        }
        guard let url = URL(string: candidate) else { return candidate }
        if url.path.isEmpty || url.path == "/" {
            let base = candidate.hasSuffix("/") ? String(candidate.dropLast()) : candidate
            return "\(base)/catalog.json"
        }
        return candidate
    }

    public static func discover(_ storage: PluginLocalStorage, forceRefresh: Bool = false) async -> BootstrapCatalogResult {
        let disclaimer = isDisclaimerAccepted(storage)
        if !forceRefresh, let cached = loadCached(storage), cached.fresh, !cached.result.items.isEmpty {
            return enrichInstalledState(storage, cached.result, disclaimer: disclaimer)
        }
        if let fresh = try? await fetchLiveDiscovery(storage, disclaimer: disclaimer), !fresh.items.isEmpty {
            saveCache(storage, fresh)
            return fresh
        }
        if let stale = loadCached(storage) {
            return enrichInstalledState(storage, stale.result, disclaimer: disclaimer)
        }
        return BootstrapCatalogResult(
            configured: false,
            repoUrl: "",
            catalogName: "社区扩展目录",
            items: [],
            discoveryMode: "community",
            disclaimerAccepted: disclaimer
        )
    }

    private static func fetchLiveDiscovery(_ storage: PluginLocalStorage, disclaimer: Bool) async throws -> BootstrapCatalogResult {
        let envUrl = ProcessInfo.processInfo.environment["CODA_DISCOVERY_API_URL"]?.trimmingCharacters(in: .whitespacesAndNewlines)
        let apiUrl = (envUrl?.isEmpty == false) ? envUrl! : defaultDiscoveryApi
        guard let resp = await DirectHttp.get(
            apiUrl,
            headers: [
                "Accept": "application/vnd.github+json",
                "User-Agent": "Coda-Omni-Extension-Discovery/1.0",
            ],
            timeout: 12
        ), (200...299).contains(resp.statusCode), let root = resp.jsonObject() else {
            throw NSError(domain: "CodaDiscovery", code: 1, userInfo: [NSLocalizedDescriptionKey: "社区扩展发现网络不可达"])
        }
        let rows = (root["items"] as? [[String: Any]]) ?? []
        var seenIds = Set<String>()
        var merged: [PluginRepoEntry] = []
        var primaryName = "社区扩展目录"
        var repoCount = 0

        for row in rows {
            if repoCount >= 6 { break }
            if (row["archived"] as? Bool) == true || (row["disabled"] as? Bool) == true { continue }
            let fullName = jsonStr(row, "full_name")
            guard !fullName.isEmpty, fullName.contains("/") else { continue }
            let branch = jsonStr(row, "default_branch").isEmpty ? "main" : jsonStr(row, "default_branch")
            repoCount += 1

            let headSha = await resolveBranchHeadSha(fullName: fullName, branch: branch)
            var candidates: [String] = []
            if let headSha {
                candidates.append("https://cdn.jsdelivr.net/gh/\(fullName)@\(headSha)/dist/catalog.json")
                candidates.append("https://raw.githubusercontent.com/\(fullName)/\(headSha)/dist/catalog.json")
            }
            candidates.append(contentsOf: [
                "https://cdn.jsdelivr.net/gh/\(fullName)@\(branch)/dist/catalog.json",
                "https://cdn.jsdelivr.net/gh/\(fullName)@\(branch)/catalog.json",
                "https://raw.githubusercontent.com/\(fullName)/\(branch)/dist/catalog.json",
                "https://raw.githubusercontent.com/\(fullName)/\(branch)/catalog.json",
            ])
            for url in candidates {
                if let cat = try? await PluginZipInstaller.fetchHubCatalog(storage, rawRepoUrl: url), !cat.items.isEmpty {
                    if primaryName == "社区扩展目录" && !cat.catalogName.isEmpty {
                        primaryName = cat.catalogName
                    }
                    for item in cat.items where seenIds.insert(item.id).inserted {
                        merged.append(item)
                    }
                    break
                }
            }
        }

        merged.sort { $0.order != $1.order ? $0.order < $1.order : $0.id < $1.id }
        syncInstalledOrders(storage, items: merged)
        return BootstrapCatalogResult(
            configured: !merged.isEmpty,
            repoUrl: "",
            catalogName: primaryName,
            items: merged,
            discoveryMode: "community",
            disclaimerAccepted: disclaimer
        )
    }

    private static func resolveBranchHeadSha(fullName: String, branch: String) async -> String? {
        guard let resp = await DirectHttp.get(
            "https://api.github.com/repos/\(fullName)/commits/\(branch)",
            headers: [
                "Accept": "application/vnd.github.sha",
                "User-Agent": "Coda-Omni-Extension-Discovery/1.0",
            ],
            timeout: 5
        ), (200...299).contains(resp.statusCode), let text = String(data: resp.data, encoding: .utf8) else {
            return nil
        }
        let sha = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let isHex = sha.count == 40 && sha.allSatisfy { $0.isHexDigit }
        return isHex ? sha : nil
    }

    /// 将远端目录的最新 order 权重同步至本地已安装插件索引（免重装即生效）。
    public static func syncInstalledOrders(_ storage: PluginLocalStorage, items: [PluginRepoEntry]) {
        guard !items.isEmpty else { return }
        let orderMap = Dictionary(uniqueKeysWithValues: items.map { ($0.id, $0.order) })
        let installed = PluginZipInstaller.loadInstalledPlugins(storage)
        guard !installed.isEmpty else { return }
        var changed = false
        let updated = installed.map { rec -> InstalledLocalPlugin in
            if let nextOrder = orderMap[rec.id], rec.order != nextOrder {
                changed = true
                return rec.withMode(rec.mode, order: nextOrder)
            }
            return rec
        }
        if changed {
            PluginZipInstaller.saveInstalledPlugins(storage, updated)
        }
    }

    private static func saveCache(_ storage: PluginLocalStorage, _ result: BootstrapCatalogResult) {
        let rows: [[String: Any]] = result.items.map { item in
            [
                "id": item.id,
                "name": item.name,
                "shortName": item.shortName,
                "version": item.version,
                "description": item.description,
                "brandColor": item.brandColor,
                "glyph": item.glyph,
                "iconUrl": item.iconUrl ?? "",
                "authBadges": item.authBadges,
                "url": item.url,
                "sha256": item.sha256 ?? "",
                "order": item.order,
            ]
        }
        let payload: [String: Any] = [
            "fetchedAt": Int64(Date().timeIntervalSince1970 * 1000),
            "catalogName": result.catalogName,
            "plugins": rows,
        ]
        if let data = try? JSONSerialization.data(withJSONObject: payload),
           let str = String(data: data, encoding: .utf8) {
            storage.putString(cacheKey, str)
        }
    }

    private static func loadCached(_ storage: PluginLocalStorage) -> (fresh: Bool, result: BootstrapCatalogResult)? {
        guard let raw = storage.getString(cacheKey),
              let data = raw.data(using: .utf8),
              let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            return nil
        }
        let fetchedAt = (root["fetchedAt"] as? Int64) ?? Int64(jsonInt(root, "fetchedAt", fallback: 0))
        let nowMs = Int64(Date().timeIntervalSince1970 * 1000)
        let fresh = (nowMs - fetchedAt) < cacheTtlMs
        let name = jsonStr(root, "catalogName").isEmpty ? "社区扩展目录" : jsonStr(root, "catalogName")
        let rows = (root["plugins"] as? [[String: Any]]) ?? []
        let items: [PluginRepoEntry] = rows.compactMap { row in
            let id = jsonStr(row, "id")
            let url = jsonStr(row, "url")
            guard !id.isEmpty, !url.isEmpty else { return nil }
            let icon = jsonStr(row, "iconUrl")
            let sha = jsonStr(row, "sha256")
            return PluginRepoEntry(
                id: id,
                name: jsonStr(row, "name").isEmpty ? id : jsonStr(row, "name"),
                shortName: jsonStr(row, "shortName").isEmpty ? id : jsonStr(row, "shortName"),
                version: jsonStr(row, "version").isEmpty ? "1.0.0" : jsonStr(row, "version"),
                description: jsonStr(row, "description"),
                brandColor: jsonStr(row, "brandColor").isEmpty ? "#5E9EFF" : jsonStr(row, "brandColor"),
                glyph: jsonStr(row, "glyph").isEmpty ? "♪" : jsonStr(row, "glyph"),
                iconUrl: icon.isEmpty ? nil : icon,
                authBadges: (row["authBadges"] as? [String]) ?? [],
                url: url,
                sha256: sha.isEmpty ? nil : sha,
                order: jsonInt(row, "order", fallback: 100)
            )
        }.sorted { $0.order != $1.order ? $0.order < $1.order : $0.id < $1.id }
        let res = BootstrapCatalogResult(
            configured: !items.isEmpty,
            repoUrl: "",
            catalogName: name,
            items: items,
            discoveryMode: "community",
            disclaimerAccepted: isDisclaimerAccepted(storage)
        )
        return (fresh, res)
    }

    private static func enrichInstalledState(
        _ storage: PluginLocalStorage,
        _ result: BootstrapCatalogResult,
        disclaimer: Bool
    ) -> BootstrapCatalogResult {
        syncInstalledOrders(storage, items: result.items)
        let installedMap = Dictionary(uniqueKeysWithValues: PluginZipInstaller.loadInstalledPlugins(storage).map { ($0.id, $0) })
        let items = result.items.map { item -> PluginRepoEntry in
            let inst = installedMap[item.id]
            return PluginRepoEntry(
                id: item.id,
                name: item.name,
                shortName: item.shortName,
                version: item.version,
                installedVersion: inst?.version ?? "",
                description: item.description,
                brandColor: item.brandColor,
                glyph: item.glyph,
                iconUrl: item.iconUrl,
                authBadges: item.authBadges,
                url: item.url,
                sha256: item.sha256,
                order: item.order,
                installed: inst != nil,
                updateAvailable: inst != nil && PluginZipInstaller.compareSemver(item.version, inst?.version ?? "0.0.0") > 0,
                enabled: inst?.enabled ?? false
            )
        }
        return BootstrapCatalogResult(
            configured: result.configured,
            repoUrl: result.repoUrl,
            catalogName: result.catalogName,
            items: items,
            discoveryMode: result.discoveryMode,
            disclaimerAccepted: disclaimer
        )
    }
}
