// Android 端本地纯插件引擎核心：统筹 QuickJS 插件生命周期、插件中心按需下载/卸载与全平台原生登录态。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap

class LocalPluginEngine(
    internal val storage: DirectStorage = MemoryDirectStorage(),
) {
    internal val playbackCache = PlaybackCache()
    private val hostMutex = Mutex()
    private val hosts = linkedMapOf<String, QuickJsPluginHost>()
    private val authInspectCache = ConcurrentHashMap<String, JSONObject>()

    fun listInstalledPlugins(): List<InstalledLocalPlugin> = PluginZipInstaller.loadInstalledPlugins(storage)

    fun listPluginSummaries(): List<PluginSummaryModel> = listInstalledPlugins().map { p ->
        PluginSummaryModel(
            id = p.id,
            name = p.name,
            version = p.version,
            mode = p.mode,
            active = p.enabled,
        )
    }

    fun getHubUrl(): String = PluginZipInstaller.loadHubUrl(storage)

    fun fetchBootstrap(refresh: Boolean = false): BootstrapCatalogModel {
        val url = PluginZipInstaller.loadHubUrl(storage)
        if (url.isBlank()) {
            return CommunityPluginDiscovery.discover(storage, forceRefresh = refresh)
        }
        return runCatching { PluginZipInstaller.fetchHubCatalog(storage, url) }
            .getOrDefault(
                BootstrapCatalogModel(
                    configured = true,
                    repoUrl = url,
                    catalogName = "自定义扩展目录",
                    items = emptyList(),
                    discoveryMode = "custom",
                    disclaimerAccepted = CommunityPluginDiscovery.isDisclaimerAccepted(storage),
                ),
            )
    }

    fun setBootstrapConfig(repoUrl: String, reset: Boolean = false): BootstrapCatalogModel {
        if (reset || repoUrl.isBlank()) {
            PluginZipInstaller.saveHubUrl(storage, "")
            return CommunityPluginDiscovery.discover(storage, forceRefresh = true)
        }
        val normalized = PluginZipInstaller.normalizeCatalogUrl(repoUrl)
        val catalog = PluginZipInstaller.fetchHubCatalog(storage, normalized)
        PluginZipInstaller.saveHubUrl(storage, normalized)
        return catalog
    }

    suspend fun downloadBootstrapPlatforms(
        ids: List<String>,
        force: Boolean = false,
        acceptDisclaimer: Boolean = false,
    ): Pair<List<String>, List<String>> {
        if (acceptDisclaimer) {
            CommunityPluginDiscovery.setDisclaimerAccepted(storage, true)
        }
        val catalog = fetchBootstrap(refresh = false)
        val byId = catalog.items.associateBy { it.id }
        val installed = mutableListOf<String>()
        val errors = mutableListOf<String>()
        for (id in ids) {
            val item = byId[id]
            if (item == null) {
                errors.add("$id: 目录中未找到该插件")
                continue
            }
            if (item.installed && !force && !item.updateAvailable) {
                installed.add(id)
                continue
            }
            runCatching {
                val rec = PluginZipInstaller.installFromUrl(storage, item.url, item.sha256)
                reloadHost(rec)
                installed.add(rec.id)
            }.onFailure { err ->
                errors.add("${item.name}: ${err.message ?: "下载失败"}")
            }
        }
        return installed to errors
    }

    suspend fun installPluginFromUrl(url: String, sha256: String? = null): InstalledLocalPlugin {
        val rec = PluginZipInstaller.installFromUrl(storage, url, sha256)
        reloadHost(rec)
        return rec
    }

    suspend fun installPluginZipBytes(zipBytes: ByteArray, sha256: String? = null): InstalledLocalPlugin {
        val rec = PluginZipInstaller.installFromZipBytes(storage, zipBytes, sha256)
        reloadHost(rec)
        return rec
    }

    suspend fun uninstallPlugin(pluginId: String): Boolean {
        val existing = listInstalledPlugins().firstOrNull { it.id == pluginId || it.sourceId == pluginId }
        val targetId = existing?.id ?: pluginId
        hostMutex.withLock {
            hosts.remove(targetId)?.close()
        }
        existing?.let { authInspectCache.remove(it.sourceId) }
        return PluginZipInstaller.uninstall(storage, targetId).also { playbackCache.invalidate() }
    }

    suspend fun setPluginMode(pluginId: String, mode: String): Boolean {
        val list = listInstalledPlugins().toMutableList()
        val idx = list.indexOfFirst { it.id == pluginId || it.sourceId == pluginId }
        if (idx < 0) return false
        val updated = list[idx].copy(mode = mode)
        list[idx] = updated
        PluginZipInstaller.saveInstalledPlugins(storage, list)
        playbackCache.invalidate()
        if (!updated.enabled) {
            hostMutex.withLock { hosts.remove(updated.id)?.close() }
        }
        return true
    }

    suspend fun togglePlatform(sourceId: String, enabled: Boolean): Boolean =
        setPluginMode(sourceId, if (enabled) "enabled" else "disabled")

    internal suspend fun reloadHost(rec: InstalledLocalPlugin) {
        playbackCache.invalidate()
        hostMutex.withLock {
            hosts.remove(rec.id)?.close()
        }
        authInspectCache.remove(rec.sourceId)
        if (rec.enabled) {
            val host = getOrBootHost(rec)
            restoreSavedSession(host, rec.sourceId)
        }
    }

    internal suspend fun getOrBootHost(rec: InstalledLocalPlugin): QuickJsPluginHost {
        val host = hostMutex.withLock {
            hosts.getOrPut(rec.id) { QuickJsPluginHost(rec, storage) }
        }
        host.ensureBooted()
        return host
    }

    internal suspend fun findHostForSource(sourceId: String, includeDisabled: Boolean = false): Pair<InstalledLocalPlugin, QuickJsPluginHost>? {
        val rec = listInstalledPlugins().firstOrNull {
            (it.sourceId.equals(sourceId, true) || it.id.equals(sourceId, true)) && (includeDisabled || it.enabled)
        } ?: return null
        val host = getOrBootHost(rec)
        restoreSavedSession(host, rec.sourceId)
        return rec to host
    }

    internal suspend fun enabledHosts(): List<Pair<InstalledLocalPlugin, QuickJsPluginHost>> = coroutineScope {
        listInstalledPlugins()
            .filter { it.enabled }
            .map { rec ->
                async(Dispatchers.IO) {
                    runCatching {
                        val host = getOrBootHost(rec)
                        restoreSavedSession(host, rec.sourceId)
                        rec to host
                    }.getOrNull()
                }
            }
            .awaitAll()
            .filterNotNull()
    }

    private val restoredSessions = ConcurrentHashMap.newKeySet<String>()

    private suspend fun restoreSavedSession(host: QuickJsPluginHost, sourceId: String) {
        val session = loadAuthSession(sourceId) ?: return
        val cred = session.optCleanString("credential").ifBlank { return }
        val key = "${host.plugin.id}:$sourceId:${cred.hashCode()}"
        if (!restoredSessions.add(key)) return
        val ok = runCatching {
            host.invoke(sourceId, "auth@1", "restoreSession", JSONArray().put(JSONObject().put("cookie", cred)))
            true
        }.getOrDefault(false)
        if (!ok) restoredSessions.remove(key)
    }

    internal fun loadAuthSession(sourceId: String): JSONObject? {
        val raw = storage.getString("coda_plugin_auth_$sourceId")?.trim().orEmpty()
        if (raw.isEmpty()) return null
        return runCatching { JSONObject(raw) }.getOrNull()
    }

    private fun saveAuthSession(sourceId: String, credential: String, profile: JSONObject?, membership: JSONObject?) {
        val obj = JSONObject()
            .put("credential", credential)
            .put("updatedAt", System.currentTimeMillis())
        if (profile != null) obj.put("profile", profile)
        if (membership != null) obj.put("membership", membership)
        storage.putString("coda_plugin_auth_$sourceId", obj.toString())
        playbackCache.invalidate()
        restoredSessions.removeIf { it.contains(":$sourceId:") }
    }

    suspend fun listPlatformAccounts(): List<PlatformAccountModel> = coroutineScope {
        val installed = listInstalledPlugins()
        installed.map { rec ->
            async(Dispatchers.IO) {
                val inspect = if (rec.enabled) {
                    authInspectCache[rec.sourceId] ?: runCatching {
                        val host = getOrBootHost(rec)
                        restoreSavedSession(host, rec.sourceId)
                        host.inspectAuth(rec.sourceId).also { authInspectCache[rec.sourceId] = it }
                    }.getOrDefault(JSONObject())
                } else {
                    authInspectCache[rec.sourceId] ?: JSONObject()
                }
                val session = loadAuthSession(rec.sourceId)
                val prof = session?.optJSONObject("profile")
                val mem = session?.optJSONObject("membership")
                val channelsArr = inspect.optJSONArray("qrChannels")
                val channels = buildList {
                    if (channelsArr != null) {
                        for (i in 0 until channelsArr.length()) {
                            val ch = channelsArr.optJSONObject(i) ?: continue
                            val cid = ch.optCleanString("id")
                            if (cid.isNotBlank()) add(QrChannelModel(cid, ch.optCleanString("label").ifBlank { ch.optCleanString("name", cid) }))
                        }
                    }
                }
                val rawAvatar = prof?.optCleanStringOrNull("avatarUrl") ?: prof?.optCleanStringOrNull("avatar")
                PlatformAccountModel(
                    sourceId = rec.sourceId,
                    pluginId = rec.id,
                    name = rec.name,
                    shortName = rec.shortName,
                    description = rec.description,
                    brandColor = rec.brandColor,
                    glyph = rec.glyph,
                    iconUrl = rec.iconUrl,
                    order = rec.order,
                    enabled = rec.enabled,
                    supported = inspect.optBoolean("supported", false),
                    loggedIn = session != null && session.optCleanString("credential").isNotBlank(),
                    supportsQr = inspect.optBoolean("qr", false),
                    supportsSms = inspect.optBoolean("sms", false),
                    supportsPassword = inspect.optBoolean("password", false),
                    supportsCookie = inspect.optBoolean("cookie", false),
                    supportsWebLogin = inspect.optBoolean("webLogin", false),
                    webLoginAuthorizeUrl = inspect.optCleanStringOrNull("webLoginAuthorizeUrl"),
                    localPluginSha256 = rec.sha256,
                    webLoginUrl = inspect.optCleanStringOrNull("webLoginUrl"),
                    webLoginTitle = inspect.optCleanStringOrNull("webLoginTitle"),
                    webLoginHint = inspect.optCleanStringOrNull("webLoginHint"),
                    webLoginExtractScript = inspect.optCleanStringOrNull("webLoginExtractScript"),
                    webLoginTokenLabel = inspect.optCleanStringOrNull("webLoginTokenLabel"),
                    loginButtonLabel = inspect.optCleanStringOrNull("loginButtonLabel"),
                    hasLibrary = inspect.optBoolean("hasLibrary", false),
                    nickname = prof?.optCleanString("nickname").orEmpty(),
                    avatarUrl = DirectHttp.normalizeHttpsUrl(rawAvatar),
                    membershipLabel = mem?.optCleanString("label").orEmpty(),
                    qrChannels = channels,
                    qualityCatalog = parseTrackQualitiesJson(null, rec.sourceId, rec.name, readPluginProfileJson(rec)),
                )
            }
        }.awaitAll()
    }

    suspend fun createQrLogin(sourceId: String, channel: String? = null): QrSessionModel? {
        val (rec, host) = findHostForSource(sourceId) ?: return null
        val args = JSONArray().apply {
            if (!channel.isNullOrBlank()) put(channel)
        }
        val res = runCatching { host.invoke(rec.sourceId, "auth@1", "createQr", args) as? JSONObject }.getOrNull() ?: return null
        val key = res.optString("key").ifBlank { res.optString("token") }
        if (key.isBlank()) return null
        return QrSessionModel(
            key = key,
            url = res.optString("url").ifBlank { null },
            imageBase64 = res.optString("imageBase64").ifBlank { res.optString("qrImageBase64") }.ifBlank { null },
            prompt = res.optString("prompt").ifBlank { null },
        )
    }

    suspend fun pollQrLogin(sourceId: String, key: String): QrPollModel? {
        val (rec, host) = findHostForSource(sourceId) ?: return null
        val res = runCatching {
            host.invoke(rec.sourceId, "auth@1", "checkLogin", JSONArray().put(key)) as? JSONObject
        }.getOrNull() ?: return null
        val status = res.optString("status", "waiting")
        if (status == "confirmed" || status == "success") {
            playbackCache.invalidate()
            val cred = extractCookieCredential(res)
            if (cred.isNotBlank()) {
                runCatching {
                    host.invoke(rec.sourceId, "auth@1", "restoreSession", JSONArray().put(JSONObject().put("cookie", cred)))
                }
            }
            val profile = fetchProfileSafe(host, rec.sourceId, cred) ?: res.optJSONObject("profile")
            val membership = fetchMembershipSafe(host, rec.sourceId, cred) ?: res.optJSONObject("membership")
            if (cred.isNotBlank()) saveAuthSession(rec.sourceId, cred, profile, membership)
            return QrPollModel(
                "confirmed",
                profile?.optString("nickname")?.ifBlank { res.optString("nickname").ifBlank { "已认证听友" } } ?: "已认证听友",
                "登录成功",
            )
        }
        return QrPollModel(status, res.optString("nickname").ifBlank { null }, res.optString("message").ifBlank { null })
    }

    suspend fun cancelQrLogin(sourceId: String, key: String) {
        val (rec, host) = findHostForSource(sourceId) ?: return
        runCatching { host.invoke(rec.sourceId, "auth@1", "cancelQr", JSONArray().put(key)) }
    }

    suspend fun sendSmsCode(sourceId: String, phone: String, countryCode: String): AuthActionResult {
        val (rec, host) = findHostForSource(sourceId) ?: return AuthActionResult(false, message = "未安装该平台插件")
        return runCatching {
            val payload = JSONObject().put("phone", phone.trim()).put("countryCode", countryCode.trim().ifEmpty { "86" })
            host.invoke(rec.sourceId, "auth@1", "sendSmsCode", JSONArray().put(payload))
            AuthActionResult(true, message = "验证码已发送，请注意查收")
        }.getOrElse { AuthActionResult(false, message = it.message ?: "发送验证码失败") }
    }

    suspend fun smsLogin(sourceId: String, phone: String, code: String, countryCode: String): AuthActionResult {
        val (rec, host) = findHostForSource(sourceId) ?: return AuthActionResult(false, message = "未安装该平台插件")
        return runCatching {
            val payload = JSONObject()
                .put("phone", phone.trim())
                .put("code", code.trim())
                .put("countryCode", countryCode.trim().ifEmpty { "86" })
            val res = host.invoke(rec.sourceId, "auth@1", "smsLogin", JSONArray().put(payload)) as? JSONObject
            finalizeCredentialLogin(host, rec.sourceId, res)
        }.getOrElse { AuthActionResult(false, message = it.message ?: "短信登录失败") }
    }

    suspend fun passwordLogin(sourceId: String, account: String, password: String, countryCode: String): AuthActionResult {
        val (rec, host) = findHostForSource(sourceId) ?: return AuthActionResult(false, message = "未安装该平台插件")
        return runCatching {
            val payload = JSONObject()
                .put("phone", account.trim())
                .put("account", account.trim())
                .put("password", password)
                .put("countryCode", countryCode.trim().ifEmpty { "86" })
            val res = host.invoke(rec.sourceId, "auth@1", "passwordLogin", JSONArray().put(payload)) as? JSONObject
            finalizeCredentialLogin(host, rec.sourceId, res)
        }.getOrElse { AuthActionResult(false, message = it.message ?: "密码登录失败") }
    }

    suspend fun cookieLogin(sourceId: String, cookie: String, expected: PlatformAccountModel? = null): String? {
        val (rec, host) = findHostForSource(sourceId) ?: return null
        val clean = cookie.trim()
        if (clean.isEmpty()) return null
        if (expected != null && (expected.pluginId != rec.id || expected.sourceId != rec.sourceId ||
            expected.authorizationBridgeUrl != null || expected.localPluginSha256 != rec.sha256)
        ) return null
        return runCatching {
            val inspect = host.inspectAuth(rec.sourceId)
            val address = inspect.optCleanStringOrNull("webLoginAuthorizeUrl")
            val hasValidate = inspect.getBoolean("hasValidate")
            val hasRestore = inspect.getBoolean("hasRestoreSession")
            if (!inspect.optBoolean("cookie") || (expected != null && address != expected.webLoginAuthorizeUrl)) return@runCatching null
            if (address != null && (!hasValidate || !hasRestore)) return@runCatching null
            val credsObj = JSONObject().put("cookie", clean)
            currentCoroutineContext().ensureActive()
            if (hasValidate) {
                val valid = host.invoke(rec.sourceId, "auth@1", "validate", JSONArray().put(credsObj))
                if (valid != true) return@runCatching null
            }
            currentCoroutineContext().ensureActive()
            val res = if (inspect.optBoolean("hasCredentialLogin")) {
                val reply = host.invoke(rec.sourceId, "auth@1", "credentialLogin", JSONArray().put(clean))
                if (reply == false || (reply is JSONObject && reply.opt("ok") == false)) return@runCatching null
                reply as? JSONObject
            } else null
            val finalRes = finalizeCredentialLogin(host, rec.sourceId, res, clean, hasRestore)
            if (finalRes.ok) finalRes.nickname else null
        }.getOrNull()
    }

    private fun extractCookieCredential(res: JSONObject?): String {
        if (res == null) return ""
        val nested = res.optJSONObject("credentials")
        if (nested != null) {
            val ck = nested.optString("cookie").ifBlank { nested.optString("token") }
            if (ck.isNotBlank()) return ck
        }
        return res.optString("credential").ifBlank { res.optString("cookie") }
    }

    private suspend fun finalizeCredentialLogin(
        host: QuickJsPluginHost,
        sourceId: String,
        res: JSONObject?,
        fallbackCredential: String = "",
        requireRestore: Boolean = false,
    ): AuthActionResult {
        val cred = extractCookieCredential(res).ifBlank { fallbackCredential }
        if (cred.isBlank()) return AuthActionResult(false, message = res?.optString("message").orEmpty().ifBlank { "未返回有效登录凭据" })
        currentCoroutineContext().ensureActive()
        playbackCache.invalidate()
        val restored = runCatching {
            host.invoke(sourceId, "auth@1", "restoreSession", JSONArray().put(JSONObject().put("cookie", cred)))
        }
        val reply = restored.getOrNull()
        if (requireRestore && (restored.isFailure || reply == false || (reply is JSONObject && reply.opt("ok") == false))) {
            return AuthActionResult(false)
        }
        val profile = fetchProfileSafe(host, sourceId, cred) ?: res?.optJSONObject("profile")
        val membership = fetchMembershipSafe(host, sourceId, cred) ?: res?.optJSONObject("membership")
        // 等待网络验证期间插件可能已被卸载、替换或停用，旧实例不能写回授权。
        hostMutex.withLock {
            currentCoroutineContext().ensureActive()
            if (hosts[host.plugin.id] !== host) return AuthActionResult(false)
            saveAuthSession(sourceId, cred, profile, membership)
        }
        val nick = profile?.optString("nickname")?.ifBlank { res?.optString("nickname").orEmpty() }
            .orEmpty().ifBlank { "已认证听友" }
        return AuthActionResult(true, nickname = nick, message = "登录成功")
    }

    private suspend fun fetchProfileSafe(host: QuickJsPluginHost, sourceId: String, cred: String = ""): JSONObject? {
        val args = if (cred.isNotBlank()) JSONArray().put(JSONObject().put("cookie", cred)) else JSONArray()
        return runCatching { host.invoke(sourceId, "auth@1", "getProfile", args) as? JSONObject }.getOrNull()
    }

    private suspend fun fetchMembershipSafe(host: QuickJsPluginHost, sourceId: String, cred: String = ""): JSONObject? {
        val args = if (cred.isNotBlank()) JSONArray().put(JSONObject().put("cookie", cred)) else JSONArray()
        return runCatching { host.invoke(sourceId, "auth@1", "getMembership", args) as? JSONObject }.getOrNull()
    }

    suspend fun logout(sourceId: String) {
        playbackCache.invalidate()
        val pair = findHostForSource(sourceId)
        if (pair != null) {
            val (rec, host) = pair
            runCatching { host.invoke(rec.sourceId, "auth@1", "logout", JSONArray()) }
            restoredSessions.removeIf { it.startsWith("${rec.id}:${rec.sourceId}:") }
        }
        storage.remove("coda_plugin_auth_$sourceId")
        playbackCache.invalidate()
    }
}
