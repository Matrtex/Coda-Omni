// Android 端去中心化社区扩展自动发现与双通道下载辅助：基于开放 GitHub Topic 协议与 24h 本地缓存（零硬编码仓库）。

package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.net.URLDecoder

internal object CommunityPluginDiscovery {
    const val COMMUNITY_TOPIC = "coda-omni-plugin"
    const val DEFAULT_DISCOVERY_API =
        "https://api.github.com/search/repositories?q=topic:coda-omni-plugin&sort=stars&order=desc&per_page=10"
    private const val CACHE_KEY = "coda_community_catalog_cache_v2"
    private const val DISCLAIMER_KEY = "coda_community_disclaimer_v1"
    private const val CACHE_TTL_MS = 10L * 60L * 1000L

    fun isDisclaimerAccepted(storage: DirectStorage): Boolean =
        storage.getString(DISCLAIMER_KEY) == "1"

    fun setDisclaimerAccepted(storage: DirectStorage, accepted: Boolean) {
        if (accepted) storage.putString(DISCLAIMER_KEY, "1") else storage.remove(DISCLAIMER_KEY)
    }

    fun deriveFallbackDownloadUrl(rawUrl: String): String? {
        val trimmed = rawUrl.trim()
        val jsdPrefix = "https://cdn.jsdelivr.net/gh/"
        val rawPrefix = "https://raw.githubusercontent.com/"
        if (trimmed.startsWith(jsdPrefix)) {
            val rest = trimmed.removePrefix(jsdPrefix)
            val slash1 = rest.indexOf('/')
            if (slash1 <= 0) return null
            val owner = rest.substring(0, slash1)
            val afterOwner = rest.substring(slash1 + 1)
            val slash2 = afterOwner.indexOf('/')
            if (slash2 <= 0) return null
            val repoAtBranch = afterOwner.substring(0, slash2)
            val pathInRepo = afterOwner.substring(slash2 + 1)
            val at = repoAtBranch.indexOf('@')
            if (at <= 0 || pathInRepo.isEmpty()) return null
            val repo = repoAtBranch.substring(0, at)
            val branch = repoAtBranch.substring(at + 1)
            return "$rawPrefix$owner/$repo/$branch/$pathInRepo"
        }
        if (trimmed.startsWith(rawPrefix)) {
            val parts = trimmed.removePrefix(rawPrefix).split('/', limit = 4)
            if (parts.size == 4 && parts.all { it.isNotEmpty() }) {
                return "$jsdPrefix${parts[0]}/${parts[1]}@${parts[2]}/${parts[3]}"
            }
        }
        return null
    }

    fun normalizeHubOrDeepLink(raw: String): String {
        var candidate = raw.trim()
        if (candidate.isEmpty()) return ""
        if (candidate.startsWith("codaomni://", ignoreCase = true)) {
            val query = runCatching { URI(candidate).rawQuery.orEmpty() }.getOrDefault("")
            val extracted = query.split('&')
                .mapNotNull { seg ->
                    val idx = seg.indexOf('=')
                    if (idx <= 0) null
                    else seg.substring(0, idx) to URLDecoder.decode(seg.substring(idx + 1), "UTF-8")
                }
                .firstOrNull { it.first == "url" || it.first == "repo" || it.first == "source" }
                ?.second
                ?.trim()
                .orEmpty()
            if (extracted.isNotEmpty()) candidate = extracted
        }
        return runCatching {
            val uri = URI(candidate)
            val p = uri.path.orEmpty()
            if (p.isEmpty() || p == "/") "${candidate.trimEnd('/')}/catalog.json" else candidate
        }.getOrDefault(candidate)
    }

    fun discover(storage: DirectStorage, forceRefresh: Boolean = false): BootstrapCatalogModel {
        val disclaimer = isDisclaimerAccepted(storage)
        if (!forceRefresh) {
            loadCached(storage)?.takeIf { it.first && it.second.items.isNotEmpty() }?.let {
                return enrichInstalledState(storage, it.second.copy(disclaimerAccepted = disclaimer))
            }
        }

        val fresh = runCatching { fetchLiveDiscovery(storage, disclaimer) }.getOrNull()
        if (fresh != null && fresh.items.isNotEmpty()) {
            saveCache(storage, fresh)
            return fresh
        }

        loadCached(storage)?.let {
            return enrichInstalledState(storage, it.second.copy(disclaimerAccepted = disclaimer))
        }
        return fresh ?: BootstrapCatalogModel(
            configured = false,
            repoUrl = "",
            catalogName = "社区扩展目录",
            items = emptyList(),
            discoveryMode = "community",
            disclaimerAccepted = disclaimer,
        )
    }

    private fun fetchLiveDiscovery(storage: DirectStorage, disclaimer: Boolean): BootstrapCatalogModel {
        val apiUrl = System.getProperty("coda.discovery.api.url")?.trim()?.ifEmpty { null } ?: DEFAULT_DISCOVERY_API
        val resp = DirectHttp.get(
            apiUrl,
            headers = mapOf(
                "Accept" to "application/vnd.github+json",
                "User-Agent" to "Coda-Omni-Extension-Discovery/1.0",
            ),
            connectTimeoutMs = 8_000,
            readTimeoutMs = 12_000,
        ) ?: throw IllegalStateException("社区扩展发现网络不可达")
        if (resp.code !in 200..299) throw IllegalStateException("社区扩展发现接口 HTTP ${resp.code}")

        val root = resp.jsonOrNull() ?: throw IllegalStateException("无效发现响应")
        val itemsArr = root.optJSONArray("items") ?: JSONArray()
        val seenIds = LinkedHashSet<String>()
        val merged = mutableListOf<PluginRepoEntryModel>()
        var primaryName = "社区扩展目录"

        var repoCount = 0
        for (i in 0 until itemsArr.length()) {
            if (repoCount >= 6) break
            val repo = itemsArr.optJSONObject(i) ?: continue
            if (repo.optBoolean("archived", false) || repo.optBoolean("disabled", false)) continue
            val fullName = repo.optString("full_name").trim()
            if (fullName.isEmpty() || !fullName.contains('/')) continue
            val branch = repo.optString("default_branch").trim().ifEmpty { "main" }
            repoCount++

            val headSha = resolveBranchHeadSha(fullName, branch)
            val candidates = buildList {
                if (headSha != null) {
                    add("https://cdn.jsdelivr.net/gh/$fullName@$headSha/dist/catalog.json")
                    add("https://raw.githubusercontent.com/$fullName/$headSha/dist/catalog.json")
                }
                add("https://cdn.jsdelivr.net/gh/$fullName@$branch/dist/catalog.json")
                add("https://cdn.jsdelivr.net/gh/$fullName@$branch/catalog.json")
                add("https://raw.githubusercontent.com/$fullName/$branch/dist/catalog.json")
                add("https://raw.githubusercontent.com/$fullName/$branch/catalog.json")
            }
            for (url in candidates) {
                val cat = runCatching { PluginZipInstaller.fetchHubCatalog(storage, url) }.getOrNull()
                if (cat != null && cat.items.isNotEmpty()) {
                    if (primaryName == "社区扩展目录" && cat.catalogName.isNotBlank()) {
                        primaryName = cat.catalogName
                    }
                    for (entry in cat.items) {
                        if (seenIds.add(entry.id)) merged.add(entry)
                    }
                    break
                }
            }
        }

        merged.sortWith(compareBy({ it.order }, { it.id }))
        PluginZipInstaller.syncInstalledOrders(storage, merged)
        return BootstrapCatalogModel(
            configured = merged.isNotEmpty(),
            repoUrl = "",
            catalogName = primaryName,
            items = merged,
            discoveryMode = "community",
            disclaimerAccepted = disclaimer,
        )
    }

    private fun resolveBranchHeadSha(fullName: String, branch: String): String? {
        val resp = DirectHttp.get(
            "https://api.github.com/repos/$fullName/commits/$branch",
            headers = mapOf(
                "Accept" to "application/vnd.github.sha",
                "User-Agent" to "Coda-Omni-Extension-Discovery/1.0",
            ),
            connectTimeoutMs = 4_000,
            readTimeoutMs = 5_000,
        ) ?: return null
        if (resp.code !in 200..299) return null
        val sha = resp.text.trim()
        return if (sha.length == 40 && sha.all { it.isDigit() || it in 'a'..'f' || it in 'A'..'F' }) sha else null
    }

    private fun saveCache(storage: DirectStorage, model: BootstrapCatalogModel) {
        val arr = JSONArray()
        model.items.forEach { it ->
            arr.put(
                JSONObject()
                    .put("id", it.id)
                    .put("name", it.name)
                    .put("shortName", it.shortName)
                    .put("version", it.version)
                    .put("description", it.description)
                    .put("brandColor", it.brandColor)
                    .put("glyph", it.glyph)
                    .put("iconUrl", it.iconUrl ?: "")
                    .put("authBadges", JSONArray(it.authBadges))
                    .put("url", it.url)
                    .put("sha256", it.sha256 ?: "")
                    .put("order", it.order),
            )
        }
        val payload = JSONObject()
            .put("fetchedAt", System.currentTimeMillis())
            .put("catalogName", model.catalogName)
            .put("plugins", arr)
        storage.putString(CACHE_KEY, payload.toString())
    }

    private fun loadCached(storage: DirectStorage): Pair<Boolean, BootstrapCatalogModel>? {
        val raw = storage.getString(CACHE_KEY)?.trim().orEmpty()
        if (raw.isEmpty()) return null
        return runCatching {
            val root = JSONObject(raw)
            val fetchedAt = root.optLong("fetchedAt", 0L)
            val fresh = (System.currentTimeMillis() - fetchedAt) < CACHE_TTL_MS
            val name = root.optString("catalogName", "社区扩展目录")
            val arr = root.optJSONArray("plugins") ?: JSONArray()
            val items = buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val id = o.optString("id")
                    val url = o.optString("url")
                    if (id.isBlank() || url.isBlank()) continue
                    val bArr = o.optJSONArray("authBadges")
                    val badges = buildList {
                        if (bArr != null) {
                            for (j in 0 until bArr.length()) {
                                val b = bArr.optString(j).trim()
                                if (b.isNotEmpty()) add(b)
                            }
                        }
                    }
                    add(
                        PluginRepoEntryModel(
                            id = id,
                            name = o.optString("name", id),
                            shortName = o.optString("shortName", id),
                            version = o.optString("version", "1.0.0"),
                            description = o.optString("description", ""),
                            brandColor = o.optString("brandColor", "#5E9EFF"),
                            glyph = o.optString("glyph", "♪"),
                            iconUrl = o.optString("iconUrl").ifBlank { null },
                            authBadges = badges,
                            url = url,
                            sha256 = o.optString("sha256").ifBlank { null },
                            order = o.optInt("order", 100),
                        ),
                    )
                }
            }.sortedWith(compareBy({ it.order }, { it.id }))
            fresh to BootstrapCatalogModel(
                configured = items.isNotEmpty(),
                repoUrl = "",
                catalogName = name,
                items = items,
                discoveryMode = "community",
                disclaimerAccepted = isDisclaimerAccepted(storage),
            )
        }.getOrNull()
    }

    private fun enrichInstalledState(storage: DirectStorage, model: BootstrapCatalogModel): BootstrapCatalogModel {
        PluginZipInstaller.syncInstalledOrders(storage, model.items)
        val installedMap = PluginZipInstaller.loadInstalledPlugins(storage).associateBy { it.id }
        val updated = model.items.map { item ->
            val inst = installedMap[item.id]
            item.copy(
                installed = inst != null,
                installedVersion = inst?.version.orEmpty(),
                updateAvailable = inst != null && PluginZipInstaller.compareSemver(item.version, inst.version) > 0,
                enabled = inst?.enabled ?: false,
            )
        }
        return model.copy(items = updated)
    }
}
