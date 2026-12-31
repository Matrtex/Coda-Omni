// Android 端本地纯插件引擎核心：统筹 QuickJS 插件生命周期、插件中心按需下载/卸载与全平台原生登录态。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.isActive
import kotlinx.coroutines.sync.withLock
import org.json.JSONArray
import org.json.JSONObject

class LocalPluginEngine(
    internal val storage: DirectStorage = MemoryDirectStorage(),
) {
    @Volatile private var gate = PluginStorageGate.forStorage(storage)
    init { gate.startup(storage) }

    val recoveryRequired: Boolean get() = gate.blocked(storage)

    suspend fun retryPluginRecovery(): Boolean = withContext(Dispatchers.IO) {
        if (gate.unavailable) gate = PluginStorageGate.forStorage(storage)
        val current = gate
        current.mutex.withLock {
            if (current.blocked(storage)) {
                retire((current.hosts.keys + current.pendingQr.keys).toSet())
            }
            current.recoverLocked(storage)
        }
    }

    val preferences = PlatformPreferences(storage)
    internal val lxSources = LxRegistry(storage)
    internal val playbackCache get() = gate.playbackCache
    private val hostMutex get() = gate.mutex
    private val hosts get() = gate.hosts
    private val pendingQr get() = gate.pendingQr
    private val authInspectCache get() = gate.authInspectCache

    internal fun listInstalledSources(): List<InstalledLocalPlugin> =
        if (recoveryRequired) emptyList() else preferences.sorted(PluginZipInstaller.loadInstalledPlugins(storage)) { it.sourceId }

    fun listInstalledPlugins(): List<InstalledLocalPlugin> = listInstalledSources().distinctBy { it.id }

    fun listPluginSummaries(): List<PluginSummaryModel> = listInstalledPlugins().map { p ->
        PluginSummaryModel(
            id = p.id,
            name = p.packageName,
            version = p.version,
            mode = p.mode,
            active = p.enabled,
        )
    }

    fun getHubUrl(): String = PluginZipInstaller.loadHubUrl(storage)

    fun fetchBootstrap(refresh: Boolean = false, job: kotlinx.coroutines.Job? = null): BootstrapCatalogModel =
        CommunityPluginDiscovery.discover(storage, refresh, getHubUrl(), job)

    fun setBootstrapConfig(repoUrl: String, reset: Boolean = false): BootstrapCatalogModel {
        if (reset || repoUrl.isBlank()) {
            PluginZipInstaller.saveHubUrl(storage, "")
            return CommunityPluginDiscovery.discover(storage, forceRefresh = true)
        }
        val normalized = PluginZipInstaller.normalizeCatalogUrl(repoUrl)
        val catalog = CommunityPluginDiscovery.discover(storage, true, normalized)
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
        for (id in ids.distinct()) {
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
                check(!item.installed || !catalog.stale) { "目录已过期，请刷新后再更新" }
                val rec = installPluginFromUrl(
                    url = item.url,
                    sha256 = item.sha256,
                    expectedId = item.id,
                    expectedVersion = item.version,
                    requireUpgrade = item.installed && (!force || item.nativeVariant),
                    nativeVariant = item.nativeVariant,
                )
                installed.add(rec.id)
            }.onFailure { err ->
                errors.add("${item.name}: ${err.message ?: "下载失败"}")
            }
        }
        return installed to errors
    }

    suspend fun installPluginFromUrl(
        url: String,
        sha256: String? = null,
        expectedId: String? = null,
        expectedVersion: String? = null,
        requireUpgrade: Boolean = false,
        nativeVariant: Boolean = false,
        progress: ((Long, Long) -> Unit)? = null,
    ): InstalledLocalPlugin {
        gate.requireReady(storage)
        return PluginZipInstaller.installFromUrl(
            storage = storage,
            url = url,
            expectedSha256 = sha256,
            progress = progress,
            expectedId = expectedId,
            expectedVersion = expectedVersion,
            requireUpgrade = requireUpgrade,
            nativeVariant = nativeVariant,
            hooks = installHooks,
        )
    }

    suspend fun installPluginZipBytes(zipBytes: ByteArray, sha256: String? = null): InstalledLocalPlugin {
        gate.requireReady(storage)
        return PluginZipInstaller.installFromZipBytes(storage, zipBytes, sha256, hooks = installHooks)
    }

    private suspend fun retire(ids: Set<String>) {
        playbackCache.invalidate()
        val obsolete = ids.flatMap { id ->
            authInspectCache.remove(id)
            listOfNotNull(hosts.remove(id), pendingQr.remove(id))
        }
        obsolete.forEach { it.invalidate() }
        withContext(NonCancellable) { obsolete.forEach { it.close() } }
    }

    suspend fun uninstallPlugin(pluginId: String): Boolean = hostMutex.withLock {
        gate.requireReady(storage)
        val installed = listInstalledSources()
        val pkg = installed.find { it.id == pluginId } ?: installed.find { it.sourceId == pluginId } ?: return false
        retire(installed.filter { it.id == pkg.id }.map { it.sourceId }.toSet())
        PluginZipInstaller.uninstall(storage, pkg.id)
    }

    private suspend fun changeMode(mode: String, matches: (InstalledLocalPlugin) -> Boolean): Boolean = hostMutex.withLock {
        gate.requireReady(storage)
        val list = listInstalledSources()
        val selected = list.filter(matches)
        if (selected.isEmpty()) return false
        retire(selected.map { it.sourceId }.toSet())
        PluginZipInstaller.saveInstalledPlugins(storage, list.map { if (matches(it)) it.copy(mode = mode) else it })
        true
    }

    suspend fun setPluginMode(pluginId: String, mode: String) = changeMode(mode) { it.id == pluginId }

    suspend fun togglePlatform(sourceId: String, enabled: Boolean) =
        changeMode(if (enabled) "enabled" else "disabled") { it.sourceId == sourceId }

    // 安装全程持有 hostMutex，激活及回滚直接使用已锁定的宿主表。
    private val installHooks = PluginInstallHooks(
        stop = { id ->
            retire((hosts.values + pendingQr.values).filter { it.plugin.id == id }.map { it.plugin.sourceId }.toSet())
        },
        boot = { records ->
            for (source in records.filter { it.enabled }) {
                val host = QuickJsPluginHost(source, storage)
                hosts[source.sourceId] = host
                host.ensureBooted()
                restoreSavedSession(host, source.sourceId)
            }
        },
    )

    private suspend fun getOrBootHost(rec: InstalledLocalPlugin): QuickJsPluginHost {
        val host = hostMutex.withLock {
            gate.requireReady(storage)
            check(rec in listInstalledSources()) { "插件状态已变更" }
            hosts.getOrPut(rec.sourceId) { QuickJsPluginHost(rec, storage) }.also { it.ensureBooted() }
        }
        return host
    }

    internal suspend fun findHostForSource(sourceId: String, signingIn: Boolean = false): Pair<InstalledLocalPlugin, QuickJsPluginHost>? {
        val rec = listInstalledSources().firstOrNull {
            it.sourceId.equals(sourceId, true) && it.enabled
        } ?: return null
        return runCatching {
            val host = getOrBootHost(rec)
            if (!restoreSavedSession(host, rec.sourceId) && !signingIn && loadAuthSession(rec.sourceId) != null) return null
            rec to host
        }.getOrNull()
    }

    internal suspend fun enabledHosts(): List<Pair<InstalledLocalPlugin, QuickJsPluginHost>> = coroutineScope {
        listInstalledSources()
            .filter { it.enabled }
            .map { rec ->
                async(Dispatchers.IO) {
                    runCatching {
                        val host = getOrBootHost(rec)
                        if (!restoreSavedSession(host, rec.sourceId) && loadAuthSession(rec.sourceId) != null) return@async null
                        rec to host
                    }.getOrNull()
                }
            }
            .awaitAll()
            .filterNotNull()
    }

    private suspend fun restoreSavedSession(host: QuickJsPluginHost, sourceId: String): Boolean =
        host.sessionMutex.withLock {
            if (host.sessionRestored) return@withLock true
            val cred = loadAuthSession(sourceId)?.optCleanStringOrNull("credential") ?: return@withLock false
            val restored = runCatching {
                host.invoke(sourceId, "auth@1", "restoreSession", JSONArray().put(JSONObject().put("cookie", cred)))
            }
            currentCoroutineContext().ensureActive()
            host.sessionRestored = restored.isSuccess && acceptedRestore(restored.getOrNull())
            host.sessionRestored
        }

    private fun acceptedRestore(reply: Any?): Boolean {
        // 契约允许无返回值。显式拒绝、异常与无返回值的成功恢复需分开处理。
        if (reply == false) return false
        if (reply !is JSONObject) return true
        return listOf("ok", "success", "loggedIn", "valid").none { reply.opt(it) == false } &&
            reply.optCleanString("status") !in setOf("error", "failed", "expired", "denied")
    }

    internal fun loadAuthSession(sourceId: String): JSONObject? {
        val raw = storage.getString("coda_plugin_auth_$sourceId")?.trim().orEmpty()
        if (raw.isEmpty()) return null
        return runCatching { JSONObject(raw) }.getOrNull()
    }

    internal fun audioScope(sourceId: String): String {
        val session = loadAuthSession(sourceId) ?: return "guest"
        return session.optCleanString("cacheScope").ifBlank { session.optCleanString("updatedAt") }
    }

    private fun saveAuthSession(sourceId: String, credential: String, profile: JSONObject?, membership: JSONObject?) {
        val obj = JSONObject()
            .put("credential", credential)
            .put("cacheScope", java.util.UUID.randomUUID().toString())
            .put("updatedAt", System.currentTimeMillis())
        if (profile != null) obj.put("profile", profile)
        if (membership != null) obj.put("membership", membership)
        storage.putString("coda_plugin_auth_$sourceId", obj.toString())
        playbackCache.invalidate()
    }

    suspend fun listPlatformAccounts(): List<PlatformAccountModel> = coroutineScope {
        val installed = listInstalledSources()
        installed.map { rec ->
            async(Dispatchers.IO) {
                var restored = false
                val inspect = if (rec.enabled) runCatching {
                    val host = getOrBootHost(rec)
                    restored = restoreSavedSession(host, rec.sourceId)
                    authInspectCache[rec.sourceId] ?: host.inspectAuth(rec.sourceId).also { authInspectCache[rec.sourceId] = it }
                }.getOrDefault(JSONObject()) else JSONObject()
                val saved = loadAuthSession(rec.sourceId)
                val session = saved.takeIf { restored }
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
                    sessionError = if (rec.enabled && saved != null && !restored) "会话恢复失败，请重新登录" else null,
                    installedVersion = rec.version,
                    qualities = readSourceQualities(rec),
                    loggedIn = session != null && session.optCleanString("credential").isNotBlank(),
                    supportsQr = inspect.optBoolean("qr", false),
                    supportsSms = inspect.optBoolean("sms", false),
                    supportsPassword = inspect.optBoolean("password", false),
                    supportsTwoStep = inspect.optBoolean("twoStep", false),
                    passwordAccountKind = inspect.optCleanStringOrNull("passwordAccountKind"),
                    requiresCountryCode = if (inspect.has("requiresCountryCode") && !inspect.isNull("requiresCountryCode")) {
                        inspect.optBoolean("requiresCountryCode")
                    } else null,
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
                    supportsSetLiked = inspect.optBoolean("supportsSetLiked"),
                    nickname = prof?.optCleanString("nickname").orEmpty(),
                    accountId = prof?.optCleanString("id", prof.optCleanString("userId")).orEmpty()
                        .ifEmpty { session?.optCleanString("updatedAt").orEmpty().let { if (it.isEmpty()) "" else "session-$it" } },
                    avatarUrl = DirectHttp.normalizeHttpsUrl(rawAvatar),
                    membershipLabel = mem?.optCleanString("label").orEmpty(),
                    qrChannels = channels,
                    qualityCatalog = parseTrackQualitiesJson(null, rec.sourceId, rec.name, readPluginProfileJson(rec)),
                )
            }
        }.awaitAll()
    }

    suspend fun createQrLogin(sourceId: String, channel: String? = null): QrSessionModel? {
        // 换码使用独立临时实例，避免插件在 checkLogin 中提前修改当前账号或 Cookie。
        val host = hostMutex.withLock {
            if (recoveryRequired) return null
            val rec = listInstalledSources().find { it.sourceId == sourceId && it.enabled } ?: return null
            pendingQr.remove(sourceId)?.let { it.invalidate(); it.close() }
            val temporary = MemoryDirectStorage()
            storage.getString("coda_device_id_v1")?.let { temporary.putString("coda_device_id_v1", it) }
            QuickJsPluginHost(rec, temporary).also {
                try {
                    it.ensureBooted()
                    pendingQr[sourceId] = it
                } catch (e: Throwable) {
                    withContext(NonCancellable) { it.close() }
                    currentCoroutineContext().ensureActive()
                    return null
                }
            }
        }
        val args = JSONArray().apply { if (!channel.isNullOrBlank()) put(channel) }
        val res = runCatching { host.invoke(sourceId, "auth@1", "createQr", args) as? JSONObject }.getOrNull()
        if (!currentCoroutineContext().isActive) {
            discardQr(host)
            currentCoroutineContext().ensureActive()
        }
        val key = res?.optCleanString("key")?.ifBlank { res.optCleanString("token") }.orEmpty()
        if (res == null || key.isBlank() || host.invalidated) {
            discardQr(host)
            return null
        }
        host.qrKey = key
        return QrSessionModel(
            key, res.optCleanStringOrNull("url"),
            res.optCleanStringOrNull("imageBase64") ?: res.optCleanStringOrNull("qrImageBase64"),
            res.optCleanStringOrNull("prompt"),
        )
    }

    private suspend fun discardQr(host: QuickJsPluginHost) = withContext(NonCancellable) {
        hostMutex.withLock {
            if (pendingQr.remove(host.plugin.sourceId, host)) host.close()
        }
    }

    suspend fun pollQrLogin(sourceId: String, key: String): QrPollModel? {
        val host = hostMutex.withLock {
            if (recoveryRequired) return null
            pendingQr[sourceId]?.takeIf { it.qrKey == key && key.isNotBlank() }
        }
            ?: return QrPollModel("expired", message = "二维码已失效，请刷新")
        val res = runCatching {
            host.invoke(sourceId, "auth@1", "checkLogin", JSONArray().put(key)) as? JSONObject
        }.getOrNull() ?: return QrPollModel("error", message = "扫码确认失败，请刷新重试")
        val status = res.optCleanString("status", "waiting")
        if (status != "confirmed" && status != "success") {
            if (status in listOf("expired", "cancelled", "error")) discardQr(host)
            return QrPollModel(status, message = res.optCleanStringOrNull("message"))
        }
        return try {
            val result = finalizeCredentialLogin(host, sourceId, res, requireRestore = true, qr = true)
            if (result.ok) QrPollModel("confirmed", result.nickname, "会话已恢复，正在同步资料库")
            else QrPollModel("error", message = result.message.ifBlank { "会话恢复失败，请刷新重试" })
        } finally {
            discardQr(host)
        }
    }

    suspend fun cancelQrLogin(sourceId: String, key: String) {
        val host = hostMutex.withLock {
            if (recoveryRequired) return
            pendingQr[sourceId]?.takeIf { it.qrKey == key }?.also { pendingQr.remove(sourceId) }
        } ?: return
        try {
            runCatching { host.invoke(sourceId, "auth@1", "cancelQr", JSONArray().put(key)) }
        } finally {
            withContext(NonCancellable) { host.close() }
        }
    }

    suspend fun sendSmsCode(sourceId: String, phone: String, countryCode: String): AuthActionResult {
        val (rec, host) = findHostForSource(sourceId, signingIn = true) ?: return AuthActionResult(false, message = "未安装该平台插件")
        return runCatching {
            val payload = JSONObject().put("phone", phone.trim()).put("countryCode", countryCode.trim().ifEmpty { "86" })
            host.invoke(rec.sourceId, "auth@1", "sendSmsCode", JSONArray().put(payload))
            AuthActionResult(true, message = "验证码已发送，请注意查收")
        }.getOrElse { AuthActionResult(false, message = it.message ?: "发送验证码失败") }
    }

    suspend fun smsLogin(sourceId: String, phone: String, code: String, countryCode: String): AuthActionResult {
        val (rec, host) = findHostForSource(sourceId, signingIn = true) ?: return AuthActionResult(false, message = "未安装该平台插件")
        return runCatching {
            val payload = JSONObject()
                .put("phone", phone.trim())
                .put("code", code.trim())
                .put("countryCode", countryCode.trim().ifEmpty { "86" })
            val res = host.invoke(rec.sourceId, "auth@1", "smsLogin", JSONArray().put(payload)) as? JSONObject
            finalizeCredentialLogin(host, rec.sourceId, res)
        }.getOrElse { AuthActionResult(false, message = it.message ?: "短信登录失败") }
    }

    suspend fun passwordLogin(
        sourceId: String,
        account: String,
        password: String,
        countryCode: String = "86",
        pendingToken: String? = null,
        twoFactorCode: String? = null,
        preferTwoStep: Boolean = true,
    ): AuthActionResult = passwordLoginDirect(
        sourceId, account, password, countryCode, pendingToken, twoFactorCode, preferTwoStep,
    )

    suspend fun sendTwoFactorCode(
        sourceId: String,
        pendingToken: String,
        channel: String? = null,
        targetId: String? = null,
        challengeAction: String? = null,
    ): AuthActionResult = sendTwoFactorCodeDirect(
        sourceId, pendingToken, channel, targetId, challengeAction,
    )

    suspend fun cookieLogin(sourceId: String, cookie: String, expected: PlatformAccountModel? = null): String? {
        val (rec, host) = findHostForSource(sourceId, signingIn = true) ?: return null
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
        fun JSONObject.value(key: String) = (opt(key) as? String)?.trim()?.takeUnless { it.equals("null", true) }.orEmpty()
        val nested = res.optJSONObject("credentials") ?: res.optJSONObject("credential")
        return nested?.value("cookie").orEmpty().ifBlank { nested?.value("token").orEmpty() }
            .ifBlank { res.value("credential") }.ifBlank { res.value("cookie") }.ifBlank { res.value("token") }
    }

    internal suspend fun finalizeCredentialLogin(
        host: QuickJsPluginHost,
        sourceId: String,
        res: JSONObject?,
        fallbackCredential: String = "",
        requireRestore: Boolean = false,
        qr: Boolean = false,
    ): AuthActionResult {
        val cred = extractCookieCredential(res).ifBlank { fallbackCredential }
        if (cred.isBlank()) return AuthActionResult(false, message = "未返回有效登录凭据，请重新授权")
        currentCoroutineContext().ensureActive()
        playbackCache.invalidate()
        val restored = runCatching {
            host.invoke(sourceId, "auth@1", "restoreSession", JSONArray().put(JSONObject().put("cookie", cred)))
        }
        val reply = restored.getOrNull()
        if ((requireRestore && restored.isFailure) || !acceptedRestore(reply)) {
            return AuthActionResult(false, message = "会话恢复失败，请重新授权")
        }
        val profile = fetchProfileSafe(host, sourceId, cred) ?: res?.optJSONObject("profile")
            ?: res?.optCleanStringOrNull("nickname")?.let { JSONObject().put("nickname", it).put("avatarUrl", res.optCleanString("avatarUrl")) }
        val membership = fetchMembershipSafe(host, sourceId, cred) ?: res?.optJSONObject("membership")
        // 等待网络验证期间插件可能已被卸载、替换或停用，旧实例不能写回授权。
        hostMutex.withLock {
            currentCoroutineContext().ensureActive()
            if (recoveryRequired || listInstalledSources().none {
                    it.enabled && it.id == host.plugin.id && it.sourceId == sourceId && it.sha256 == host.plugin.sha256
                }) return AuthActionResult(false)
            if (qr) {
                if (!pendingQr.remove(sourceId, host)) return AuthActionResult(false)
                retire(setOf(sourceId))
                host.attachStorage(storage)
                hosts[sourceId] = host
            } else if (hosts[sourceId] !== host) return AuthActionResult(false)
            host.sessionRestored = true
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

    suspend fun logout(sourceId: String) = hostMutex.withLock {
        val rec = listInstalledSources().find { it.sourceId == sourceId } ?: return@withLock
        val host = hosts[sourceId]
        pendingQr.remove(sourceId)?.let { it.invalidate(); it.close() }
        // 注销回调也要进入脚本队列，先撤销拉片和未完成的媒体请求。
        host?.cancelPlayback()
        if (host != null) runCatching { host.invoke(sourceId, "auth@1", "logout") }
        retire(setOf(sourceId))
        PluginZipInstaller.clearSourceState(storage, rec)
    }
}
