// Android 端去中心化社区扩展自动发现与双通道下载辅助：基于开放 GitHub Topic 协议与 24h 本地缓存（零硬编码仓库）。

package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.ensureActive
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.net.URLDecoder

internal object CommunityPluginDiscovery {
    const val COMMUNITY_TOPIC = "coda-omni-plugin"
    const val DEFAULT_DISCOVERY_API =
        "https://api.github.com/search/repositories?q=topic:coda-omni-plugin&sort=stars&order=desc&per_page=10"
    private val JSDELIVR_MIRROR_HOSTS = listOf(
        "cdn.jsdelivr.net",
        "fastly.jsdelivr.net",
        "gcore.jsdelivr.net",
    )
    private const val CACHE_KEY = "coda_community_catalog_cache_v2"
    private const val REPOS_KEY = "coda_community_repos_v1"
    private const val DISCLAIMER_KEY = "coda_community_disclaimer_v1"
    private const val CACHE_TTL_MS = 10L * 60L * 1000L

    fun isValidSha256Hex(raw: String?): Boolean {
        val s = raw?.trim().orEmpty()
        return s.length == 64 && s.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }
    }

    fun isValidPluginId(id: String): Boolean {
        val s = id.trim()
        return s.isNotEmpty() && s.length <= 64 && s != "." && s != ".." && s.matches(Regex("[a-zA-Z0-9._-]+"))
    }

    fun isLoopbackUrl(rawUrl: String): Boolean = runCatching {
        val uri = URI(rawUrl.trim())
        val scheme = uri.scheme?.lowercase() ?: return false
        if (scheme != "http" && scheme != "https") return false
        val host = uri.host?.trim('[', ']')?.trimEnd('.')?.lowercase().orEmpty()
        host == "127.0.0.1" || host == "localhost" || host == "::1" || host.startsWith("127.")
    }.getOrDefault(false)

    private fun extractMappedIpv4(host: String): String? {
        val dotted = Regex("^(?:::ffff:|(?:0+:){5}ffff:)(\\d{1,3}\\.\\d{1,3}\\.\\d{1,3}\\.\\d{1,3})$", RegexOption.IGNORE_CASE)
            .matchEntire(host)
        if (dotted != null) return dotted.groupValues[1]
        val hex = Regex("^(?:::ffff:|(?:0+:){5}ffff:)([0-9a-f]{1,4}):([0-9a-f]{1,4})$", RegexOption.IGNORE_CASE)
            .matchEntire(host) ?: return null
        val hi = hex.groupValues[1].toInt(16)
        val lo = hex.groupValues[2].toInt(16)
        return "${(hi shr 8) and 0xff}.${hi and 0xff}.${(lo shr 8) and 0xff}.${lo and 0xff}"
    }

    private fun isUnsafeIpv4(ip: String): Boolean {
        val m = Regex("^(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})$").matchEntire(ip) ?: return false
        val a = m.groupValues[1].toInt()
        val b = m.groupValues[2].toInt()
        val c = m.groupValues[3].toInt()
        val d = m.groupValues[4].toInt()
        if (a > 255 || b > 255 || c > 255 || d > 255) return true
        return a == 0 || a == 10 || a == 127 ||
            (a == 100 && b in 64..127) ||
            (a == 169 && b == 254) ||
            (a == 172 && b in 16..31) ||
            (a == 192 && b == 168) ||
            (a == 198 && (b == 18 || b == 19)) ||
            a >= 224
    }

    /** 校验扩展目录与下载/图标地址：禁止 file://、凭据、私网、IPv4-mapped IPv6 及公网明文 HTTP（仅本机回环测试显式放行）。 */
    fun isSafeCatalogUrl(rawUrl: String, allowLoopback: Boolean = false): Boolean = runCatching {
        val uri = URI(rawUrl.trim())
        val scheme = uri.scheme?.lowercase() ?: return false
        if (uri.rawUserInfo != null) return false
        val host = uri.host?.trim('[', ']')?.trimEnd('.')?.lowercase().orEmpty()
        if (host.isEmpty()) return false
        val mapped = extractMappedIpv4(host)
        if (mapped != null) {
            return scheme == "https" && !isUnsafeIpv4(mapped)
        }
        val loopback = host == "localhost" || host.endsWith(".localhost") || host.startsWith("localhost.") ||
            host == "::1" || host == "0.0.0.0" || host.startsWith("127.")
        if (loopback) {
            return allowLoopback && (scheme == "http" || scheme == "https")
        }
        if (scheme != "https") return false
        if (isUnsafeIpv4(host)) return false
        if (host == "::" || host.endsWith(".local") || host.endsWith(".internal") ||
            Regex("^(fc|fd|fe[89ab])[0-9a-f]{0,2}:", RegexOption.IGNORE_CASE).containsMatchIn(host)
        ) {
            return false
        }
        true
    }.getOrDefault(false)

    fun isDisclaimerAccepted(storage: DirectStorage): Boolean =
        storage.getString(DISCLAIMER_KEY) == "1"

    fun setDisclaimerAccepted(storage: DirectStorage, accepted: Boolean) {
        if (accepted) storage.putString(DISCLAIMER_KEY, "1") else storage.remove(DISCLAIMER_KEY)
    }

    private fun parseGithubCdnCoords(rawUrl: String): List<String>? {
        val uri = runCatching { URI(rawUrl.trim()) }.getOrNull() ?: return null
        // 禁止对含查询参数、凭据、片段或非标准端口的地址派生第三方镜像，防止签名或令牌泄露。
        if (!uri.scheme.equals("https", ignoreCase = true) ||
            uri.rawUserInfo != null ||
            uri.rawQuery != null ||
            uri.rawFragment != null ||
            uri.port != -1
        ) {
            return null
        }
        val host = uri.host?.trimEnd('.')?.lowercase() ?: return null
        val rawPath = uri.rawPath ?: return null
        val coords = when {
            host in JSDELIVR_MIRROR_HOSTS -> {
                if (!rawPath.startsWith("/gh/")) return null
                val rest = rawPath.removePrefix("/gh/")
                val slash1 = rest.indexOf('/')
                if (slash1 <= 0) return null
                val owner = rest.substring(0, slash1)
                val afterOwner = rest.substring(slash1 + 1)
                val slash2 = afterOwner.indexOf('/')
                if (slash2 <= 0) return null
                val repoAtRef = afterOwner.substring(0, slash2)
                val pathInRepo = afterOwner.substring(slash2 + 1)
                val at = repoAtRef.indexOf('@')
                if (at <= 0 || pathInRepo.isEmpty()) return null
                val repo = repoAtRef.substring(0, at)
                val ref = repoAtRef.substring(at + 1)
                listOf(owner, repo, ref, pathInRepo)
            }
            host == "raw.githubusercontent.com" -> {
                val parts = rawPath.removePrefix("/").split('/', limit = 4)
                if (parts.size != 4) return null
                parts
            }
            else -> return null
        }
        if (coords.any { it.isEmpty() }) return null
        val pathSegs = coords[3].split('/')
        if (pathSegs.any { it.isEmpty() || it == ".." }) return null
        return coords
    }

    fun deriveFallbackDownloadUrls(rawUrl: String): List<String> {
        val trimmed = rawUrl.trim()
        val coords = parseGithubCdnCoords(trimmed) ?: return emptyList()
        val (owner, repo, ref, pathInRepo) = coords
        return buildList {
            for (host in JSDELIVR_MIRROR_HOSTS) {
                val candidate = "https://$host/gh/$owner/$repo@$ref/$pathInRepo"
                if (candidate != trimmed) add(candidate)
            }
            val rawCandidate = "https://raw.githubusercontent.com/$owner/$repo/$ref/$pathInRepo"
            if (rawCandidate != trimmed) add(rawCandidate)
        }
    }

    fun deriveFallbackDownloadUrl(rawUrl: String): String? {
        val trimmed = rawUrl.trim()
        val coords = parseGithubCdnCoords(trimmed) ?: return null
        val (owner, repo, ref, pathInRepo) = coords
        return if (trimmed.startsWith("https://raw.githubusercontent.com/")) {
            "https://cdn.jsdelivr.net/gh/$owner/$repo@$ref/$pathInRepo"
        } else {
            "https://raw.githubusercontent.com/$owner/$repo/$ref/$pathInRepo"
        }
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

    fun discover(
        storage: DirectStorage,
        forceRefresh: Boolean = false,
        url: String = "",
        job: Job? = null,
        repository: (String, String) -> BootstrapCatalogModel? = { name, branch ->
            fetchRepository(storage, name, branch, job)
        },
    ): BootstrapCatalogModel {
        val cached = loadCached(storage, url)
        val custom = url.isNotBlank()
        val key = cacheKey(url) + "_failure"
        val failure = storage.getString(key)
        if (!forceRefresh && cached?.first == true) {
            val model = cached.second
            return enrichInstalledState(storage, if (failure == null) model else model.failed(failure))
        }
        return try {
            val result = if (custom) PluginZipInstaller.fetchHubCatalog(storage, url)
                else fetchLiveDiscovery(storage, isDisclaimerAccepted(storage), job, repository)
            job?.ensureActive()
            val fresh = result.copy(fetchedAt = System.currentTimeMillis())
            saveCache(storage, fresh)
            storage.remove(key)
            fresh
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            job?.ensureActive()
            val reason = (e as? IllegalStateException)?.message ?: "目录响应无效，请检查地址或网络"
            storage.putString(key, reason)
            val fallback = cached?.second ?: BootstrapCatalogModel(
                configured = custom, repoUrl = url,
                catalogName = if (custom) "自定义扩展目录" else "社区扩展目录",
                discoveryMode = if (custom) "custom" else "community",
                disclaimerAccepted = isDisclaimerAccepted(storage),
            )
            enrichInstalledState(storage, fallback.failed(reason))
        }
    }

    private fun cacheKey(url: String) =
        if (url.isEmpty()) CACHE_KEY else "coda_custom_catalog_" + DirectHttp.sha256Hex(url.toByteArray())

    private fun loadPersistedRepos(storage: DirectStorage): List<Pair<String, String>> {
        val raw = storage.getString(REPOS_KEY)?.trim().orEmpty()
        if (raw.isEmpty()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val full = o.optString("fullName").trim()
                    if (full.isNotEmpty() && full.contains('/')) {
                        add(full to o.optString("branch", "main").trim().ifEmpty { "main" })
                    }
                }
            }.take(6)
        }.getOrDefault(emptyList())
    }

    private fun savePersistedRepos(storage: DirectStorage, repos: List<Pair<String, String>>) {
        if (repos.isEmpty()) return
        val arr = JSONArray()
        repos.forEach { (full, branch) -> arr.put(JSONObject().put("fullName", full).put("branch", branch)) }
        storage.putString(REPOS_KEY, arr.toString())
    }

    private fun fetchLiveDiscovery(
        storage: DirectStorage,
        disclaimer: Boolean,
        job: Job?,
        repository: (String, String) -> BootstrapCatalogModel?,
    ): BootstrapCatalogModel {
        val apiUrl = System.getProperty("coda.discovery.api.url")?.trim()?.ifEmpty { null } ?: DEFAULT_DISCOVERY_API
        val resp = DirectHttp.get(
            apiUrl,
            headers = mapOf(
                "Accept" to "application/vnd.github+json",
                "User-Agent" to "Coda-Omni-Extension-Discovery/1.0",
            ),
            connectTimeoutMs = 8_000,
            readTimeoutMs = 12_000,
        )
        var githubApiOk = false
        val repos: List<Pair<String, String>> = if (resp != null && resp.code in 200..299) {
            val root = resp.jsonOrNull() ?: throw IllegalStateException("无效发现响应")
            val itemsArr = root.optJSONArray("items") ?: error("发现响应缺少仓库列表")
            val parsed = buildList {
                for (i in 0 until itemsArr.length()) {
                    if (size >= 6) break
                    val repo = itemsArr.optJSONObject(i) ?: error("仓库信息无效")
                    if (repo.optBoolean("archived", false) || repo.optBoolean("disabled", false)) continue
                    val fullName = repo.optString("full_name").trim()
                    if (fullName.isEmpty() || !fullName.contains('/')) error("仓库名称无效")
                    val branch = repo.optString("default_branch").trim().ifEmpty { "main" }
                    add(fullName to branch)
                }
            }
            savePersistedRepos(storage, parsed)
            githubApiOk = true
            parsed
        } else {
            val fallbackRepos = loadPersistedRepos(storage)
            if (fallbackRepos.isEmpty()) {
                if (resp == null) throw IllegalStateException("社区扩展发现网络不可达")
                throw IllegalStateException("社区扩展发现接口 HTTP ${resp.code}")
            }
            fallbackRepos
        }

        val seenIds = LinkedHashSet<String>()
        val merged = mutableListOf<PluginRepoEntryModel>()
        var primaryName = "社区扩展目录"
        var successful = 0
        for ((fullName, branch) in repos) {
            job?.ensureActive()
            val cat = repository(fullName, branch) ?: continue
            successful++
            if (primaryName == "社区扩展目录" && cat.catalogName.isNotBlank()) primaryName = cat.catalogName
            merged.addAll(cat.items.filter { seenIds.add(it.id) })
        }

        if ((repos.isNotEmpty() || !githubApiOk) && successful == 0) error("社区仓库目录不可达或响应无效")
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

    private fun fetchRepository(
        storage: DirectStorage, fullName: String, branch: String, job: Job?,
    ): BootstrapCatalogModel? {
        val headSha = resolveBranchHeadSha(fullName, branch)
        val candidates = buildList {
            if (headSha != null) {
                JSDELIVR_MIRROR_HOSTS.forEach { add("https://$it/gh/$fullName@$headSha/dist/catalog.json") }
                add("https://raw.githubusercontent.com/$fullName/$headSha/dist/catalog.json")
            }
            JSDELIVR_MIRROR_HOSTS.forEach { add("https://$it/gh/$fullName@$branch/dist/catalog.json") }
            add("https://cdn.jsdelivr.net/gh/$fullName@$branch/catalog.json")
            add("https://fastly.jsdelivr.net/gh/$fullName@$branch/catalog.json")
            add("https://raw.githubusercontent.com/$fullName/$branch/dist/catalog.json")
            add("https://raw.githubusercontent.com/$fullName/$branch/catalog.json")
        }
        for (url in candidates) {
            job?.ensureActive()
            runCatching { PluginZipInstaller.fetchHubCatalog(storage, url) }.getOrNull()?.let { return it }
        }
        return null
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
                    .put("nativeVariant", it.nativeVariant)
                    .put("minVersion", it.minVersion)
                    .put("required", it.required)
                    .put("forceUpdate", it.forceUpdate)
                    .put("order", it.order),
            )
        }
        val payload = JSONObject()
            .put("processAbi", storage.nativeAbi().orEmpty())
            .put("variantError", model.error)
            .put("fetchedAt", model.fetchedAt)
            .put("catalogName", model.catalogName)
            .put("plugins", arr)
        storage.putString(cacheKey(model.repoUrl), payload.toString())
    }

    private fun loadCached(storage: DirectStorage, url: String): Pair<Boolean, BootstrapCatalogModel>? {
        val raw = storage.getString(cacheKey(url))?.trim().orEmpty()
        if (raw.isEmpty()) return null
        val apiOverride = System.getProperty("coda.discovery.api.url")?.trim().orEmpty()
        val allowLoopback = (url.isNotEmpty() && isLoopbackUrl(url)) ||
            (url.isEmpty() && apiOverride.isNotEmpty() && isLoopbackUrl(apiOverride))
        return runCatching {
            val root = JSONObject(raw)
            if (root.opt("processAbi") != storage.nativeAbi().orEmpty()) return null
            val fetchedAt = root.optLong("fetchedAt", 0L)
            val fresh = System.currentTimeMillis() - fetchedAt in 0 until CACHE_TTL_MS
            val name = root.optString("catalogName", "社区扩展目录")
            val arr = root.optJSONArray("plugins") ?: return null
            val items = buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: return null
                    val id = o.optString("id").trim()
                    val itemUrl = o.optString("url").trim()
                    val sha = o.optString("sha256").trim()
                    if (!isValidPluginId(id) ||
                        !isSafeCatalogUrl(itemUrl, allowLoopback) ||
                        !isValidSha256Hex(sha)
                    ) {
                        return null
                    }
                    val rawIcon = o.optString("iconUrl").trim()
                    val safeIcon = rawIcon.takeIf { it.isNotEmpty() && isSafeCatalogUrl(it, allowLoopback) }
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
                            iconUrl = safeIcon,
                            authBadges = badges,
                            url = itemUrl,
                            sha256 = sha,
                            nativeVariant = o.getBoolean("nativeVariant"),
                            order = o.optInt("order", 100),
                            minVersion = o.optString("minVersion", "").trim(),
                            required = o.optBoolean("required", false),
                            forceUpdate = o.optBoolean("forceUpdate", false),
                        ),
                    )
                }
            }.sortedWith(compareBy({ it.order }, { it.id }))
            fresh to BootstrapCatalogModel(
                configured = url.isNotEmpty() || items.isNotEmpty(),
                repoUrl = url,
                fetchedAt = fetchedAt,
                error = root.optCleanStringOrNull("variantError"),
                catalogName = name,
                items = items,
                discoveryMode = if (url.isEmpty()) "community" else "custom",
                disclaimerAccepted = isDisclaimerAccepted(storage),
            )
        }.getOrNull()
    }

    private fun enrichInstalledState(storage: DirectStorage, model: BootstrapCatalogModel): BootstrapCatalogModel {
        PluginZipInstaller.syncInstalledOrders(storage, model.items)
        val installedMap = PluginZipInstaller.loadInstalledPlugins(storage).associateBy { it.id }
        val updated = model.items.map { item ->
            val inst = installedMap[item.id]
            val upd = !model.stale && inst != null &&
                (PluginZipInstaller.compareSemver(item.version, inst.version) > 0 ||
                    inst.needsRepair(item.version, item.nativeVariant, storage.nativeAbi()))
            val belowMin = !model.stale && inst != null && item.minVersion.isNotEmpty() &&
                PluginZipInstaller.compareSemver(item.minVersion, inst.version) > 0
            val forceUpd = upd || belowMin
            item.copy(
                installed = inst != null,
                installedVersion = inst?.version.orEmpty(),
                updateAvailable = upd,
                belowMinVersion = belowMin,
                forceUpdate = forceUpd,
                required = forceUpd || item.required,
                enabled = inst?.enabled ?: false,
            )
        }
        return model.copy(items = updated)
    }
}
