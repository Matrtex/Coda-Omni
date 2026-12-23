// Android 端 .codaplugin 插件包下载、SHA-256 校验、安全解压、清单解析与插件中心目录管理。

package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FileOutputStream
import java.net.URI
import java.util.zip.ZipInputStream

data class InstalledLocalPlugin(
    val id: String,
    val name: String,
    val shortName: String,
    val version: String,
    val description: String,
    val entry: String,
    val sourceId: String,
    val brandColor: String,
    val glyph: String,
    val iconPath: String?,
    val overseas: Boolean,
    val order: Int,
    val sha256: String,
    val mode: String,
    val dirPath: String,
    val localesJson: String,
) {
    val enabled: Boolean get() = mode != "disabled"
    val iconUrl: String? get() = iconPath?.takeIf { File(it).let { f -> f.isFile && f.length() > 0L } }?.let { "file://$it" }
}

internal object PluginZipInstaller {
    private const val INDEX_KEY = "coda_local_plugins_index_v1"
    private const val HUB_URL_KEY = "coda_local_hub_url_v1"

    fun loadHubUrl(storage: DirectStorage): String = storage.getString(HUB_URL_KEY)?.trim().orEmpty()

    fun saveHubUrl(storage: DirectStorage, url: String) {
        val clean = normalizeCatalogUrl(url)
        if (clean.isBlank()) storage.remove(HUB_URL_KEY) else storage.putString(HUB_URL_KEY, clean)
    }

    fun normalizeCatalogUrl(raw: String): String =
        CommunityPluginDiscovery.normalizeHubOrDeepLink(raw)

    fun resolveRelativeUrl(baseUrl: String, candidate: String?): String {
        val raw = candidate?.trim().orEmpty()
        if (raw.isEmpty()) return ""
        if (raw.startsWith("http://", true) || raw.startsWith("https://", true) || raw.startsWith("file://", true)) {
            return raw
        }
        return runCatching { URI(baseUrl).resolve(raw).toString() }.getOrDefault(raw)
    }

    fun loadInstalledPlugins(storage: DirectStorage): List<InstalledLocalPlugin> {
        val raw = storage.getString(INDEX_KEY)?.trim().orEmpty()
        if (raw.isEmpty()) return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    val dir = o.optString("dirPath")
                    val entry = o.optString("entry", "main.js")
                    if (dir.isBlank() || !File(dir).isDirectory) continue
                    val entryFile = File(dir, entry)
                    if (!entryFile.isFile || entryFile.length() <= 0L) continue
                    val rawIcon = o.optString("iconPath").ifBlank { null }
                    val validIcon = rawIcon?.takeIf { File(it).let { f -> f.isFile && f.length() > 0L } }
                    add(
                        InstalledLocalPlugin(
                            id = o.optString("id"),
                            name = o.optString("name"),
                            shortName = o.optString("shortName", o.optString("name")),
                            version = o.optString("version", "1.0.0"),
                            description = o.optString("description", ""),
                            entry = entry,
                            sourceId = o.optString("sourceId", o.optString("id")),
                            brandColor = o.optString("brandColor", "#5E9EFF"),
                            glyph = o.optString("glyph", "♪"),
                            iconPath = validIcon,
                            overseas = o.optBoolean("overseas", false),
                            order = o.optInt("order", 100),
                            sha256 = o.optString("sha256", ""),
                            mode = o.optString("mode", "enabled"),
                            dirPath = dir,
                            localesJson = o.optString("localesJson", "{}"),
                        ),
                    )
                }
            }.sortedWith(compareBy({ it.order }, { it.name }, { it.id }))
        }.getOrDefault(emptyList())
    }

    fun saveInstalledPlugins(storage: DirectStorage, list: List<InstalledLocalPlugin>) {
        val arr = JSONArray()
        list.forEach { p ->
            arr.put(
                JSONObject()
                    .put("id", p.id)
                    .put("name", p.name)
                    .put("shortName", p.shortName)
                    .put("version", p.version)
                    .put("description", p.description)
                    .put("entry", p.entry)
                    .put("sourceId", p.sourceId)
                    .put("brandColor", p.brandColor)
                    .put("glyph", p.glyph)
                    .put("iconPath", p.iconPath ?: "")
                    .put("overseas", p.overseas)
                    .put("order", p.order)
                    .put("sha256", p.sha256)
                    .put("mode", p.mode)
                    .put("dirPath", p.dirPath)
                    .put("localesJson", p.localesJson),
            )
        }
        storage.putString(INDEX_KEY, arr.toString())
    }

    fun installFromUrl(
        storage: DirectStorage,
        url: String,
        expectedSha256: String? = null,
    ): InstalledLocalPlugin {
        val candidates = buildList {
            add(url.trim())
            CommunityPluginDiscovery.deriveFallbackDownloadUrl(url)?.let { add(it) }
        }
        var lastError: Throwable? = null
        for (target in candidates) {
            val resp = DirectHttp.get(target, connectTimeoutMs = 12_000, readTimeoutMs = 25_000)
            if (resp != null && resp.code in 200..299 && resp.bytes.isNotEmpty()) {
                return installFromZipBytes(storage, resp.bytes, expectedSha256)
            }
            lastError = IllegalStateException(
                if (resp == null) "下载插件包失败：$target" else "插件包下载返回异常状态 HTTP ${resp.code}",
            )
        }
        throw lastError ?: IllegalStateException("下载插件包失败：$url")
    }

    fun installFromZipBytes(
        storage: DirectStorage,
        zipBytes: ByteArray,
        expectedSha256: String? = null,
    ): InstalledLocalPlugin {
        val actualSha = DirectHttp.sha256Hex(zipBytes)
        val expected = expectedSha256?.trim()?.lowercase().orEmpty()
        if (expected.isNotEmpty() && actualSha != expected) {
            throw IllegalStateException("插件包 SHA-256 校验失败，已拒绝安装")
        }

        val entries = linkedMapOf<String, ByteArray>()
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            while (true) {
                val entry = zis.nextEntry ?: break
                if (!entry.isDirectory) {
                    val clean = entry.name.replace('\\', '/').trimStart('/')
                    if (clean.isNotEmpty() && !clean.contains("..")) {
                        entries[clean] = zis.readBytes()
                    }
                }
                zis.closeEntry()
            }
        }
        val manifestBytes = entries["plugin.json"]
            ?: throw IllegalStateException("插件包缺少 plugin.json 清单")
        val manifest = JSONObject(manifestBytes.toString(Charsets.UTF_8))
        val pluginId = manifest.optString("id").trim()
        if (pluginId.isEmpty() || !pluginId.matches(Regex("[a-zA-Z0-9._-]{1,64}"))) {
            throw IllegalStateException("非法插件 ID: $pluginId")
        }
        val entryFile = manifest.optString("main").trim()
            .ifEmpty { manifest.optString("entry", "main.js").trim() }
            .ifEmpty { "main.js" }
        if (!entries.containsKey(entryFile)) {
            throw IllegalStateException("插件包缺少入口脚本: $entryFile")
        }

        val pluginsRoot = storage.getPluginsDir()
            ?: File(System.getProperty("java.io.tmpdir"), "coda-omni-plugins").apply { mkdirs() }
        val pluginDir = File(pluginsRoot, pluginId)
        if (pluginDir.exists()) pluginDir.deleteRecursively()
        pluginDir.mkdirs()

        val canonicalRoot = pluginDir.canonicalFile
        for ((relPath, data) in entries) {
            val target = File(pluginDir, relPath).canonicalFile
            if (!target.path.startsWith(canonicalRoot.path)) continue
            target.parentFile?.mkdirs()
            FileOutputStream(target).use { fos ->
                fos.write(data)
                fos.fd.sync()
            }
        }

        fun localizedText(raw: Any?, fallback: String = ""): String = when (raw) {
            is JSONObject -> raw.optString("zh-Hans").ifBlank { raw.optString("zh").ifBlank { raw.optString("en", fallback) } }
            is String -> raw.ifBlank { fallback }
            else -> fallback
        }

        val srcArr = manifest.optJSONArray("sources")
        val firstSrc = srcArr?.optJSONObject(0)
        val firstMark = firstSrc?.optJSONObject("mark")
        val sourceId = firstSrc?.optString("id")?.ifBlank { null } ?: pluginId
        val name = localizedText(manifest.opt("name"), pluginId)
        val shortName = localizedText(firstSrc?.opt("shortName"), "")
            .ifBlank { localizedText(manifest.opt("shortName"), name) }
        val desc = localizedText(manifest.opt("description"), "")
        val paletteArr = firstMark?.optJSONArray("palette")
            ?: firstSrc?.optJSONArray("palette")
            ?: manifest.optJSONArray("palette")
        val brandColor = manifest.optString("brandColor").ifBlank {
            firstSrc?.optString("brandColor").orEmpty().ifBlank { paletteArr?.optString(0).orEmpty().ifBlank { "#5E9EFF" } }
        }
        val glyph = manifest.optString("glyph").ifBlank {
            firstMark?.optString("glyph").orEmpty()
                .ifBlank { firstSrc?.optString("glyph").orEmpty() }
                .ifBlank { shortName.take(1).ifEmpty { "♪" } }
        }
        val iconRel = manifest.optString("icon").ifBlank {
            firstMark?.optString("image").orEmpty()
                .ifBlank { firstSrc?.optString("icon").orEmpty() }
                .ifBlank { if (entries.containsKey("assets/icon.png")) "assets/icon.png" else "" }
        }
        val iconFile = iconRel.takeIf { it.isNotBlank() }?.let { File(pluginDir, it) }?.takeIf { it.isFile }
        val localesJson = entries["locales/zh-Hans.json"]?.toString(Charsets.UTF_8) ?: "{}"

        val existing = loadInstalledPlugins(storage).toMutableList()
        val prevMode = existing.firstOrNull { it.id == pluginId }?.mode ?: "enabled"
        val record = InstalledLocalPlugin(
            id = pluginId,
            name = name,
            shortName = shortName,
            version = manifest.optString("version", "1.0.0"),
            description = desc,
            entry = entryFile,
            sourceId = sourceId,
            brandColor = brandColor,
            glyph = glyph,
            iconPath = iconFile?.absolutePath,
            overseas = manifest.optBoolean("overseas", false),
            order = manifest.optInt("order", 100),
            sha256 = actualSha,
            mode = prevMode,
            dirPath = pluginDir.absolutePath,
            localesJson = localesJson,
        )
        existing.removeAll { it.id == pluginId }
        existing.add(record)
        saveInstalledPlugins(storage, existing)
        return record
    }

    fun uninstall(storage: DirectStorage, pluginId: String): Boolean {
        val list = loadInstalledPlugins(storage).toMutableList()
        val target = list.firstOrNull { it.id == pluginId || it.sourceId == pluginId } ?: return false
        list.removeAll { it.id == target.id }
        saveInstalledPlugins(storage, list)
        runCatching { File(target.dirPath).deleteRecursively() }
        storage.remove("coda_plugin_auth_${target.sourceId}")
        storage.remove("coda_plugin_cookies_${target.id}")
        storage.remove("coda_plugin_kv_${target.id}")
        storage.remove("coda_plugin_sec_${target.id}")
        return true
    }

    fun fetchHubCatalog(storage: DirectStorage, rawRepoUrl: String): BootstrapCatalogModel {
        val normalized = normalizeCatalogUrl(rawRepoUrl)
        if (normalized.isBlank()) return BootstrapCatalogModel(false, "", "", emptyList())
        val resp = DirectHttp.get(normalized, connectTimeoutMs = 8_000, readTimeoutMs = 12_000)
            ?: throw IllegalStateException("无法连接插件中心：$normalized")
        if (resp.code !in 200..299) {
            throw IllegalStateException("插件中心返回 HTTP ${resp.code}")
        }
        val root = resp.jsonOrNull() ?: throw IllegalStateException("插件中心返回非 JSON 格式")
        val catalogName = root.optString("name").ifBlank { root.optString("catalogName", "音乐平台扩展中心") }
        val arr = root.optJSONArray("plugins") ?: root.optJSONArray("availablePlatforms") ?: JSONArray()
        val installedMap = loadInstalledPlugins(storage).associateBy { it.id }

        val items = buildList {
            for (i in 0 until arr.length()) {
                val row = arr.optJSONObject(i) ?: continue
                val id = row.optString("id").trim()
                val dl = resolveRelativeUrl(normalized, row.optString("url"))
                if (id.isEmpty() || dl.isEmpty()) continue
                val ver = row.optString("version", "1.0.0")
                val inst = installedMap[id]
                val badgesArr = row.optJSONArray("authBadges")
                val badges = buildList {
                    if (badgesArr != null) {
                        for (j in 0 until badgesArr.length()) {
                            val b = badgesArr.optString(j).trim()
                            if (b.isNotEmpty()) add(b)
                        }
                    }
                }
                add(
                    PluginRepoEntryModel(
                        id = id,
                        name = row.optString("name", id),
                        shortName = row.optString("shortName", row.optString("name", id)),
                        version = ver,
                        installedVersion = inst?.version.orEmpty(),
                        description = row.optString("description", "按需下载至本地沙盒运行"),
                        brandColor = row.optString("brandColor", "#5E9EFF"),
                        glyph = row.optString("glyph", "♪"),
                        iconUrl = resolveRelativeUrl(normalized, row.optString("iconUrl")).ifBlank { null },
                        authBadges = badges,
                        url = dl,
                        sha256 = row.optString("sha256").ifBlank { null },
                        order = row.optInt("order", 100),
                        installed = inst != null,
                        updateAvailable = inst != null && compareSemver(ver, inst.version) > 0,
                        enabled = inst?.enabled ?: false,
                    ),
                )
            }
        }.sortedWith(compareBy({ it.order }, { it.id }))
        syncInstalledOrders(storage, items)
        return BootstrapCatalogModel(
            configured = true,
            repoUrl = normalized,
            catalogName = catalogName,
            items = items,
            discoveryMode = "custom",
            disclaimerAccepted = CommunityPluginDiscovery.isDisclaimerAccepted(storage),
        )
    }

    /** 将远端扩展目录的最新 order 权重同步至本地已安装插件索引（无需重装即可即时生效）。 */
    fun syncInstalledOrders(storage: DirectStorage, items: List<PluginRepoEntryModel>): Boolean {
        if (items.isEmpty()) return false
        val orderMap = items.associate { it.id to it.order }
        val installed = loadInstalledPlugins(storage)
        if (installed.isEmpty()) return false
        var changed = false
        val updated = installed.map { rec ->
            val nextOrder = orderMap[rec.id]
            if (nextOrder != null && rec.order != nextOrder) {
                changed = true
                rec.copy(order = nextOrder)
            } else {
                rec
            }
        }
        if (changed) {
            saveInstalledPlugins(storage, updated)
        }
        return changed
    }

    fun compareSemver(a: String, b: String): Int {
        val pa = a.trimStart('v', 'V').split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        val pb = b.trimStart('v', 'V').split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        val len = maxOf(pa.size, pb.size)
        for (i in 0 until len) {
            val diff = (pa.getOrNull(i) ?: 0) - (pb.getOrNull(i) ?: 0)
            if (diff != 0) return diff
        }
        return 0
    }
}
