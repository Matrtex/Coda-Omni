// Android 端 .codaplugin 插件包下载、SHA-256 校验、安全解压、清单解析与插件中心目录管理。

package dev.codaomni.shared

import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.withLock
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
    val stateId: String = id,
    val packageName: String = name,
    val nativeFingerprint: String = "",
) {
    val enabled: Boolean get() = mode != "disabled"
    val iconUrl: String? get() = iconPath?.takeIf { File(it).let { f -> f.isFile && f.length() > 0L } }?.let { "file://$it" }
}

internal object PluginZipInstaller {
    private const val INDEX_KEY = PluginInstallJournal.INDEX
    private const val HUB_URL_KEY = "coda_local_hub_url_v1"
    internal const val MAX_ZIP_FILES = 512
    internal const val MAX_SINGLE_FILE_BYTES = 16L * 1024L * 1024L
    internal const val MAX_TOTAL_BYTES = 64L * 1024L * 1024L

    fun loadHubUrl(storage: DirectStorage): String = storage.getString(HUB_URL_KEY)?.trim().orEmpty()

    fun saveHubUrl(storage: DirectStorage, url: String) {
        val clean = normalizeCatalogUrl(url)
        if (clean.isBlank()) storage.remove(HUB_URL_KEY) else storage.putString(HUB_URL_KEY, clean)
    }

    fun normalizeCatalogUrl(raw: String): String =
        CommunityPluginDiscovery.normalizeHubOrDeepLink(raw)

    fun resolveRelativeUrl(baseUrl: String, candidate: String?): String {
        val raw = candidate?.trim().orEmpty()
        if (raw.isEmpty() || raw.startsWith("file://", true)) return ""
        val resolved = if (raw.startsWith("http://", true) || raw.startsWith("https://", true)) {
            raw
        } else {
            runCatching { URI(baseUrl).resolve(raw).toString() }.getOrDefault("")
        }
        return if (resolved.startsWith("http://", true) || resolved.startsWith("https://", true)) resolved else ""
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
                    val rec = InstalledLocalPlugin(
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
                        nativeFingerprint = o.optString("nativeFingerprint", ""),
                        mode = o.optString("mode", "enabled"),
                        dirPath = dir,
                        stateId = o.optString("stateId", o.optString("id")),
                        packageName = o.optString("packageName", o.optString("name")),
                        localesJson = o.optString("localesJson", "{}"),
                    )
                    // 旧索引仅保存首个音源，从安装清单恢复同包的其他声明。
                    if (o.has("stateId")) add(rec) else addAll(runCatching {
                        val manifest = JSONObject(File(rec.dirPath, "plugin.json").readText())
                        expandSources(rec, manifest.getJSONArray("sources"))
                    }.getOrDefault(listOf(rec)))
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
                    .put("stateId", p.stateId)
                    .put("packageName", p.packageName)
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
                    .put("nativeFingerprint", p.nativeFingerprint)
                    .put("mode", p.mode)
                    .put("dirPath", p.dirPath)
                    .put("localesJson", p.localesJson),
            )
        }
        storage.commitPluginIndex(arr.toString())
    }

    suspend fun installFromUrl(
        storage: DirectStorage,
        url: String,
        expectedSha256: String? = null,
        progress: ((Long, Long) -> Unit)? = null,
        expectedId: String? = null,
        expectedVersion: String? = null,
        requireUpgrade: Boolean = false,
        nativeVariant: Boolean = false,
        hooks: PluginInstallHooks = PluginInstallHooks(),
    ): InstalledLocalPlugin {
        if (!CommunityPluginDiscovery.isValidSha256Hex(expectedSha256)) {
            throw IllegalStateException("插件包缺少有效的 64 位 SHA-256 摘要，已拒绝安装")
        }
        val primary = url.trim()
        val allowLoopback = CommunityPluginDiscovery.isLoopbackUrl(primary)
        val candidates = buildList {
            add(primary)
            addAll(CommunityPluginDiscovery.deriveFallbackDownloadUrls(primary))
        }
        var lastError: Throwable? = null
        val retryBackoffsMs = longArrayOf(400L, 1_000L)
        for (target in candidates) {
            if (!CommunityPluginDiscovery.isSafeCatalogUrl(target, allowLoopback)) {
                throw IllegalStateException("插件下载地址不受信任，已拒绝安装")
            }
            for (attempt in 0..retryBackoffsMs.size) {
                val resp = DirectHttp.sendSafeCatalog(
                    url = target,
                    allowLoopback = allowLoopback,
                    connectTimeoutMs = 15_000,
                    readTimeoutMs = 45_000,
                    progress = progress,
                )
                if (resp != null && resp.code in 200..299 && resp.bytes.isNotEmpty()) {
                    return installFromZipBytes(
                        storage = storage,
                        zipBytes = resp.bytes,
                        expectedSha256 = expectedSha256,
                        expectedId = expectedId,
                        expectedVersion = expectedVersion,
                        requireSha256 = true,
                        requireUpgrade = requireUpgrade,
                        nativeVariant = nativeVariant,
                        hooks = hooks,
                    )
                }
                lastError = IllegalStateException(
                    if (resp == null) "下载插件包失败：$target" else "插件包下载返回异常状态 HTTP ${resp.code}",
                )
                val retryable = resp == null || resp.code >= 500 || resp.code == 429
                if (!retryable || attempt == retryBackoffsMs.size) break
                delay(retryBackoffsMs[attempt])
            }
        }
        throw lastError ?: IllegalStateException("下载插件包失败：$url")
    }

    private fun normalizeZipEntryPath(rawName: String): String {
        val raw = rawName.replace('\\', '/')
        if (raw.isEmpty() || raw.startsWith('/') || raw.contains(':') || raw.contains('\u0000')) {
            throw IllegalStateException("插件包包含非法路径：$rawName")
        }
        val segs = raw.split('/')
        if (segs.any { it.isEmpty() || it == "." || it == ".." }) {
            throw IllegalStateException("插件包包含越界或非法路径：$rawName")
        }
        return segs.joinToString("/")
    }

    suspend fun installFromZipBytes(
        storage: DirectStorage,
        zipBytes: ByteArray,
        expectedSha256: String? = null,
        expectedId: String? = null,
        expectedVersion: String? = null,
        requireSha256: Boolean = false,
        requireUpgrade: Boolean = false,
        nativeVariant: Boolean = false,
        hooks: PluginInstallHooks = PluginInstallHooks(),
    ): InstalledLocalPlugin {
        val gate = PluginStorageGate.forStorage(storage)
        return gate.mutex.withLock {
            gate.requireReady(storage)
            installLocked(storage, zipBytes, expectedSha256, expectedId, expectedVersion, requireSha256, requireUpgrade, nativeVariant, hooks)
        }
    }

    private suspend fun installLocked(
        storage: DirectStorage, zipBytes: ByteArray, expectedSha256: String?, expectedId: String?,
        expectedVersion: String?, requireSha256: Boolean, requireUpgrade: Boolean, nativeVariant: Boolean, hooks: PluginInstallHooks,
    ): InstalledLocalPlugin {
        val actualSha = DirectHttp.sha256Hex(zipBytes)
        val expected = expectedSha256?.trim()?.lowercase().orEmpty()
        if (requireSha256 && !CommunityPluginDiscovery.isValidSha256Hex(expected)) {
            throw IllegalStateException("插件包缺少有效的 64 位 SHA-256 摘要，已拒绝安装")
        }
        if (expected.isNotEmpty() && (!CommunityPluginDiscovery.isValidSha256Hex(expected) || actualSha != expected)) {
            throw IllegalStateException("插件包 SHA-256 校验失败，已拒绝安装")
        }

        val entries = linkedMapOf<String, ByteArray>()
        var entryCount = 0
        var totalBytes = 0L
        val buf = ByteArray(8192)
        ZipInputStream(ByteArrayInputStream(zipBytes)).use { zis ->
            while (true) {
                val entry = zis.nextEntry ?: break
                entryCount += 1
                if (entryCount > MAX_ZIP_FILES) {
                    throw IllegalStateException("插件包条目数量超过 $MAX_ZIP_FILES 上限，已拒绝安装")
                }
                if (entry.isDirectory) {
                    val dirRaw = entry.name.trimEnd('/', '\\')
                    if (dirRaw.isNotEmpty()) normalizeZipEntryPath(dirRaw)
                } else {
                    val clean = normalizeZipEntryPath(entry.name)
                    if (entries.containsKey(clean)) {
                        throw IllegalStateException("插件包存在重复文件路径：$clean")
                    }
                    val baos = java.io.ByteArrayOutputStream()
                    var singleBytes = 0L
                    while (true) {
                        val read = zis.read(buf)
                        if (read <= 0) break
                        singleBytes += read
                        if (singleBytes > MAX_SINGLE_FILE_BYTES) {
                            throw IllegalStateException("单文件解压体积超过 16 MiB 上限，已拒绝安装")
                        }
                        totalBytes += read
                        if (totalBytes > MAX_TOTAL_BYTES) {
                            throw IllegalStateException("插件包总解压体积超过 64 MiB 上限，已拒绝安装")
                        }
                        baos.write(buf, 0, read)
                    }
                    entries[clean] = baos.toByteArray()
                }
                zis.closeEntry()
            }
        }
        val manifestBytes = entries["plugin.json"]
            ?: throw IllegalStateException("插件包缺少 plugin.json 清单")
        val manifest = JSONObject(manifestBytes.toString(Charsets.UTF_8))
        val pluginId = manifest.optString("id").trim()
        if (pluginId.startsWith(".") || pluginId.isEmpty() || !pluginId.matches(Regex("[a-zA-Z0-9._-]{1,64}"))) {
            throw IllegalStateException("非法插件 ID: $pluginId")
        }
        require(expectedId == null || pluginId == expectedId) { "插件包标识与目录不匹配" }
        val manifestVersion = manifest.optString("version", "").trim()
        if (expectedVersion != null) {
            val cmp = compareSemverStrict(manifestVersion, expectedVersion)
                ?: throw IllegalStateException("插件包版本号格式无效，已拒绝安装")
            if (cmp != 0 || manifestVersion != expectedVersion) {
                throw IllegalStateException("插件包版本（$manifestVersion）与目录声明版本（$expectedVersion）不一致，已拒绝安装")
            }
        }
        val entryFile = normalizeZipEntryPath(
            manifest.optString("main").trim()
                .ifEmpty { manifest.optString("entry", "main.js").trim() }
                .ifEmpty { "main.js" },
        )
        if (!entries.containsKey(entryFile)) {
            throw IllegalStateException("插件包缺少入口脚本: $entryFile")
        }

        val existing = loadInstalledPlugins(storage).toMutableList()
        val existingPkg = existing.firstOrNull { it.id == pluginId }
        if (nativeVariant || (requireSha256 && !existingPkg?.nativeFingerprint.isNullOrEmpty())) {
            check(expected.isNotEmpty())
            manifest.requireAndroidModule(storage, entries)
        }
        if (requireUpgrade) {
            val localVer = existingPkg?.version
                ?: throw IllegalStateException("插件已在更新途中被卸载，已中止覆盖")
            val diff = compareSemverStrict(manifestVersion, localVer)
                ?: throw IllegalStateException("插件版本号格式无效，已拒绝升级")
            if (diff < 0 || (diff == 0 && !existingPkg.needsRepair(manifestVersion, nativeVariant, storage.nativeAbi()))) {
                throw IllegalStateException("插件包版本未高于本机已安装版本，已保留本机插件")
            }
        } else if ((expectedVersion != null || requireSha256) && existingPkg != null) {
            val diff = compareSemverStrict(manifestVersion, existingPkg.version)
            if (diff == null || diff < 0 || (diff == 0 && manifestVersion != existingPkg.version)) {
                throw IllegalStateException("插件包版本低于已安装版本，已保留本机插件")
            }
        }
        val declarations = manifest.optJSONArray("sources") ?: JSONArray()
        val ids = (0 until declarations.length()).map { declarations.getJSONObject(it).getString("id").trim() }
            .ifEmpty { listOf(pluginId) }
        require(ids.distinctBy { it.lowercase() }.size == ids.size && ids.all { sid ->
            sid.matches(Regex("[a-zA-Z0-9._-]{1,128}")) &&
                existing.none { it.id != pluginId && it.sourceId.equals(sid, true) }
        }) { "音源标识无效或与已安装音源冲突" }

        val pluginsRoot = storage.getPluginsDir()
            ?: File(System.getProperty("java.io.tmpdir"), "coda-omni-plugins").apply { mkdirs() }
        val pluginDir = File(pluginsRoot, pluginId)
        val nonce = java.util.UUID.randomUUID().toString()
        val stagingDir = File(pluginsRoot, ".staging-$pluginId-$nonce").apply { mkdirs() }

        try {
            val canonicalStaging = stagingDir.canonicalFile
            for ((relPath, data) in entries) {
                val target = File(stagingDir, relPath).canonicalFile
                if (!target.path.startsWith(canonicalStaging.path + File.separator)) {
                    throw IllegalStateException("越界写入路径被拦截：$relPath")
                }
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
            val sourceId = ids.first()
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
            val iconFile = iconRel.takeIf { it.isNotBlank() }?.let { File(pluginDir, it) }?.takeIf { File(stagingDir, iconRel).isFile }
            val localesJson = entries["locales/zh-Hans.json"]?.toString(Charsets.UTF_8) ?: "{}"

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
                nativeFingerprint = NativeModule.fingerprint(expected, manifest, manifestBytes, entries.getValue(entryFile)),
                mode = "enabled",
                dirPath = pluginDir.absolutePath,
                localesJson = localesJson,
            )
            val records = expandSources(record, declarations).map { source ->
                val old = existing.find { it.id == pluginId && it.sourceId == source.sourceId }
                source.copy(mode = old?.mode ?: "enabled")
            }
            PluginInstallJournal.install(storage, hooks, stagingDir, records, existing)
            return records.first()
        } finally {
            runCatching { stagingDir.deleteRecursively() }
        }
    }

    fun uninstall(storage: DirectStorage, pluginId: String): Boolean {
        val list = loadInstalledPlugins(storage).toMutableList()
        val target = list.firstOrNull { it.id == pluginId } ?: return false
        val siblings = list.filter { it.id == target.id }
        list.removeAll { it.id == target.id }
        saveInstalledPlugins(storage, list)
        runCatching { File(target.dirPath).deleteRecursively() }
        siblings.forEach { clearSourceState(storage, it) }
        return true
    }

    fun clearSourceState(storage: DirectStorage, rec: InstalledLocalPlugin) {
        storage.remove("coda_plugin_auth_${rec.sourceId}")
        for (kind in listOf("cookies", "kv", "sec")) storage.remove("coda_plugin_${kind}_${rec.stateId}")
    }

    private fun expandSources(pkg: InstalledLocalPlugin, sources: JSONArray): List<InstalledLocalPlugin> {
        if (sources.length() < 2) return listOf(pkg)
        return (0 until sources.length()).map { index ->
            val src = sources.getJSONObject(index)
            val id = src.getString("id").trim()
            val mark = src.optJSONObject("mark")
            fun label(key: String): String = when (val value = src.opt(key)) {
                is String -> value
                is JSONObject -> value.optCleanString("zh-Hans").ifBlank { value.optCleanString("en") }
                else -> ""
            }
            val name = label("name").ifBlank { label("shortName") }.ifBlank { "${pkg.packageName} · $id" }
            pkg.copy(
                sourceId = id, stateId = "${pkg.id}:$id", name = name,
                shortName = label("shortName").ifBlank { name },
                description = label("description").ifBlank { pkg.description },
                glyph = mark?.optCleanStringOrNull("glyph") ?: name.take(1),
                brandColor = mark?.optJSONArray("palette")?.optString(0) ?: pkg.brandColor,
                order = src.optInt("order", pkg.order),
            )
        }
    }

    fun fetchHubCatalog(storage: DirectStorage, rawRepoUrl: String): BootstrapCatalogModel {
        val normalized = normalizeCatalogUrl(rawRepoUrl)
        if (normalized.isBlank()) return BootstrapCatalogModel(false, "", "", emptyList())
        val allowLoopback = CommunityPluginDiscovery.isLoopbackUrl(normalized)
        if (!CommunityPluginDiscovery.isSafeCatalogUrl(normalized, allowLoopback)) {
            throw IllegalStateException("插件目录地址不受信任，请使用 HTTPS 地址")
        }
        val resp = DirectHttp.sendSafeCatalog(
            url = normalized,
            allowLoopback = allowLoopback,
            connectTimeoutMs = 8_000,
            readTimeoutMs = 12_000,
        )
            ?: throw IllegalStateException("无法连接插件中心，请检查网络或目录地址")
        if (resp.code !in 200..299) {
            throw IllegalStateException("插件中心返回 HTTP ${resp.code}")
        }
        val root = resp.jsonOrNull() ?: throw IllegalStateException("插件中心返回非 JSON 格式")
        val catalogName = root.optString("name").ifBlank { root.optString("catalogName", "音乐平台扩展中心") }
        val arr = root.optJSONArray("plugins") ?: root.optJSONArray("availablePlatforms") ?: error("目录缺少插件列表")
        val installedMap = loadInstalledPlugins(storage).associateBy { it.id }

        val items = buildList {
            for (i in 0 until arr.length()) {
                val row = arr.optJSONObject(i) ?: error("插件目录条目无效")
                val id = row.optCleanString("id")
                val selected = row.selectPackage(normalized, storage.nativeAbi(), allowLoopback) ?: continue
                val dl = selected.url
                if (!CommunityPluginDiscovery.isValidPluginId(id) ||
                    !CommunityPluginDiscovery.isSafeCatalogUrl(dl, allowLoopback)
                ) {
                    error("目录条目标识或下载地址不受信任")
                }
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
                val resolvedIcon = resolveRelativeUrl(normalized, row.optString("iconUrl"))
                val safeIcon = resolvedIcon.takeIf {
                    it.isNotBlank() && CommunityPluginDiscovery.isSafeCatalogUrl(it, allowLoopback)
                }
                val minVer = row.optString("minVersion").trim()
                val updateAvail = inst != null && (compareSemver(ver, inst.version) > 0 ||
                    inst.needsRepair(ver, selected.native, storage.nativeAbi()))
                val belowMin = inst != null && minVer.isNotEmpty() && compareSemver(minVer, inst.version) > 0
                val forceUpd = updateAvail || belowMin
                val reqFlag = forceUpd || row.optBoolean("required", false) || row.optBoolean("forceUpdate", false)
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
                        iconUrl = safeIcon,
                        authBadges = badges,
                        url = dl,
                        sha256 = selected.sha,
                        nativeVariant = selected.native,
                        order = row.optInt("order", 100),
                        installed = inst != null,
                        updateAvailable = updateAvail,
                        enabled = inst?.enabled ?: false,
                        minVersion = minVer,
                        required = reqFlag,
                        forceUpdate = forceUpd,
                        belowMinVersion = belowMin,
                    ),
                )
            }
        }.distinctBy { it.id }.sortedWith(compareBy({ it.order }, { it.id }))

        syncInstalledOrders(storage, items)
        return BootstrapCatalogModel(
            configured = true,
            repoUrl = normalized,
            catalogName = catalogName,
            error = if (items.isEmpty() && arr.length() > 0) "没有适用于当前架构且通过校验的插件变体" else null,
            items = items,
            discoveryMode = "custom",
            disclaimerAccepted = CommunityPluginDiscovery.isDisclaimerAccepted(storage),
        )
    }

    /** 将远端扩展目录的最新 order 权重同步至本地已安装插件索引（无需重装即可即时生效）。 */
    fun syncInstalledOrders(storage: DirectStorage, items: List<PluginRepoEntryModel>): Boolean {
        if (items.isEmpty()) return false
        val gate = PluginStorageGate.forStorage(storage)
        if (!gate.mutex.tryLock()) return false
        try {
            if (gate.blocked(storage)) return false
            return syncOrdersLocked(storage, items)
        } finally {
            gate.mutex.unlock()
        }
    }

    private fun syncOrdersLocked(storage: DirectStorage, items: List<PluginRepoEntryModel>): Boolean {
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

    fun compareSemverStrict(a: String, b: String): Int? {
        val pa = parseSemverSegments(a) ?: return null
        val pb = parseSemverSegments(b) ?: return null
        val len = maxOf(pa.size, pb.size)
        for (i in 0 until len) {
            val diff = (pa.getOrNull(i) ?: 0L).compareTo(pb.getOrNull(i) ?: 0L)
            if (diff != 0) return diff
        }
        return 0
    }

    fun compareSemver(a: String, b: String): Int = compareSemverStrict(a, b) ?: 0
}
