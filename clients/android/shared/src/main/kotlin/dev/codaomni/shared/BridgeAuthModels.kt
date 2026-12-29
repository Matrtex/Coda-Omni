// Android 与 Wear OS 共享的平台账号登录、资料库同步与插件中心目录模型（远程 Bridge 或端上 QuickJS 沙盒无缝一致）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

data class QrChannelModel(
    val id: String,
    val label: String,
)

data class PlatformAccountModel(
    val sourceId: String,
    val pluginId: String = sourceId,
    val name: String,
    val shortName: String,
    val description: String = "",
    val brandColor: String = "#5E9EFF",
    val glyph: String = "♪",
    val iconUrl: String? = null,
    val order: Int = 100,
    val enabled: Boolean = true,
    val supported: Boolean,
    val loggedIn: Boolean,
    val supportsQr: Boolean,
    val supportsSms: Boolean,
    val supportsPassword: Boolean = false,
    val supportsCookie: Boolean,
    val supportsWebLogin: Boolean = false,
    val webLoginAuthorizeUrl: String? = null,
    val authorizationBridgeUrl: String? = null,
    val localPluginSha256: String? = null,
    val webLoginUrl: String? = null,
    val webLoginTitle: String? = null,
    val webLoginHint: String? = null,
    val webLoginExtractScript: String? = null,
    val webLoginTokenLabel: String? = null,
    val loginButtonLabel: String? = null,
    val hasLibrary: Boolean,
    val supportsSetLiked: Boolean = false,
    val accountId: String = "",
    val nickname: String = "",
    val avatarUrl: String? = null,
    val membershipLabel: String = "",
    val qrChannels: List<QrChannelModel> = emptyList(),
    val sessionError: String? = null,
    val installedVersion: String = "",
    val qualities: List<QualityTierOption> = emptyList(),
    val qualityCatalog: TrackQualitiesModel? = null,
    val hasRecommendations: Boolean = true,
)

data class AuthActionResult(
    val ok: Boolean,
    val nickname: String? = null,
    val message: String = "",
)

data class QrSessionModel(
    val key: String,
    val url: String? = null,
    val imageBase64: String? = null,
    val prompt: String? = null,
)

data class QrPollModel(
    val status: String,
    val nickname: String? = null,
    val message: String? = null,
)

data class PluginForceUpdateItemModel(
    val id: String,
    val name: String,
    val currentVersion: String = "",
    val targetVersion: String = "",
    val minVersion: String = "",
    val required: Boolean = false,
    val forceUpdate: Boolean = false,
    val status: String = "",
    val error: String? = null,
    val attempts: Int = 0,
)

data class PluginForceUpdateStatusModel(
    val state: String = "idle",
    val blocking: Boolean = false,
    val revision: Long = 0L,
    val message: String = "",
    val failedCount: Int = 0,
    val updatedIds: List<String> = emptyList(),
    val items: List<PluginForceUpdateItemModel> = emptyList(),
) {
    val failedItems: List<PluginForceUpdateItemModel> get() = items.filter { it.status == "failed" }
}

data class PluginRepoEntryModel(
    val id: String,
    val name: String,
    val shortName: String = name,
    val version: String,
    val installedVersion: String = "",
    val description: String,
    val brandColor: String = "#5E9EFF",
    val glyph: String = "♪",
    val iconUrl: String? = null,
    val authBadges: List<String> = emptyList(),
    val url: String,
    val sha256: String? = null,
    val order: Int = 100,
    val installed: Boolean = false,
    val updateAvailable: Boolean = false,
    val enabled: Boolean = false,
    val minVersion: String = "",
    val required: Boolean = false,
    val forceUpdate: Boolean = false,
    val belowMinVersion: Boolean = false,
)

data class BootstrapCatalogModel(
    val configured: Boolean,
    val repoUrl: String = "",
    val catalogName: String = "",
    val items: List<PluginRepoEntryModel> = emptyList(),
    val discoveryMode: String = "community",
    val disclaimerAccepted: Boolean = false,
    val fetchedAt: Long = 0,
    val error: String? = null,
    val stale: Boolean = false,
    val pluginUpdateStatus: PluginForceUpdateStatusModel? = null,
) {
    fun failed(reason: String) = copy(
        error = reason, stale = fetchedAt > 0 || items.isNotEmpty(),
        items = items.map { it.copy(updateAvailable = false, forceUpdate = false, belowMinVersion = false) },
    )

    val feedback: String get() = when {
        error != null -> error + if (stale) "，正在显示缓存，请重试" else "，请重试"
        items.isEmpty() -> "「$catalogName」暂无扩展"
        else -> "「$catalogName」共 ${items.size} 个扩展"
    }
}

suspend fun BridgeApiClient.fetchAuthSummary(): List<PlatformAccountModel> = fetchAuthSummaryOrNull().orEmpty()

suspend fun BridgeApiClient.fetchAuthSummaryOrNull(): List<PlatformAccountModel>? = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        val remote = runCatching {
            val endpoint = baseUrl
            val root = request("GET", "/api/auth/summary", expectedBaseUrl = endpoint)
            val arr = root.getJSONArray("platforms")
            buildList<PlatformAccountModel> {
                for (i in 0 until arr.length()) {
                    val row = arr.getJSONObject(i)
                    val src = row.optJSONObject("source") ?: continue
                    val auth = row.optJSONObject("auth") ?: continue
                    val srcId = src.optString("id")
                    if (srcId.isBlank()) continue
                    val channelsArr = auth.optJSONArray("qrChannels")
                    val channels = buildList {
                        if (channelsArr != null) {
                            for (j in 0 until channelsArr.length()) {
                                val ch = channelsArr.optJSONObject(j) ?: continue
                                val cid = ch.optString("id")
                                if (cid.isNotBlank()) add(QrChannelModel(cid, ch.optString("label").ifBlank { ch.optString("name", cid) }))
                            }
                        }
                    }
                    val prof = auth.optJSONObject("profile")
                    val mem = auth.optJSONObject("membership")
                    val rawAvatar = prof?.optCleanStringOrNull("avatarUrl") ?: prof?.optCleanStringOrNull("avatar")
                    val rawIcon = src.optCleanStringOrNull("iconUrl") ?: auth.optCleanStringOrNull("iconUrl")
                    val fullIcon = rawIcon?.let { if (it.startsWith("/")) "$baseUrl$it" else it }
                    val authorizeUrl = (auth.opt("webLoginAuthorizeUrl") as? String)?.trim()?.takeIf { it.isNotEmpty() }
                    add(
                        PlatformAccountModel(
                            sourceId = srcId,
                            qualities = parseTrackQualitiesJson(src, srcId).qualities,
                            installedVersion = src.optCleanString("version"),
                            pluginId = src.optCleanString("pluginId", srcId),
                            name = src.optCleanString("name", srcId),
                            shortName = src.optCleanString("shortName", src.optCleanString("name", srcId)),
                            description = auth.optCleanString("description"),
                            brandColor = auth.optCleanString("brandColor", "#5E9EFF"),
                            glyph = src.optCleanString("glyph", "♪"),
                            iconUrl = fullIcon,
                            order = src.optInt("order", 100),
                            enabled = auth.optBoolean("enabled", true),
                            hasRecommendations = src.optString("mode", "enabled").equals("enabled", true) &&
                                (src.optJSONArray("capabilities")?.let { caps ->
                                    (0 until caps.length()).any { caps.optString(it) in setOf("recommendations@1", "recommend@1") }
                                } ?: true),
                            supported = auth.optBoolean("supported", false),
                            loggedIn = auth.optBoolean("loggedIn", false),
                            supportsQr = auth.optBoolean("qr", false),
                            supportsSms = auth.optBoolean("sms", false),
                            supportsPassword = auth.optBoolean("password", false),
                            supportsCookie = auth.optBoolean("cookie", false),
                            supportsWebLogin = auth.optBoolean("webLogin", false) || authorizeUrl != null,
                            webLoginAuthorizeUrl = authorizeUrl,
                            authorizationBridgeUrl = endpoint,
                            webLoginUrl = auth.optCleanStringOrNull("webLoginUrl"),
                            webLoginTitle = auth.optCleanStringOrNull("webLoginTitle"),
                            webLoginHint = auth.optCleanStringOrNull("webLoginHint"),
                            webLoginExtractScript = auth.optCleanStringOrNull("webLoginExtractScript"),
                            webLoginTokenLabel = auth.optCleanStringOrNull("webLoginTokenLabel"),
                            loginButtonLabel = auth.optCleanStringOrNull("loginButtonLabel"),
                            hasLibrary = auth.optBoolean("hasLibrary", false),
                            supportsSetLiked = auth.optBoolean("supportsSetLiked", auth.optBoolean("hasSetLiked")) ||
                                src.optJSONArray("capabilities")?.let { caps ->
                                    (0 until caps.length()).any { i -> caps.optString(i) == "library@1.setLiked" }
                                } == true,
                            nickname = prof?.optCleanString("nickname").orEmpty(),
                            accountId = prof?.optCleanString("id", prof.optCleanString("userId")).orEmpty()
                                .ifEmpty { auth.optCleanString("updatedAt").let { if (it.isEmpty()) "" else "session-$it" } },
                            avatarUrl = DirectHttp.normalizeHttpsUrl(rawAvatar),
                            membershipLabel = mem?.optCleanString("label").orEmpty(),
                            qrChannels = channels,
                            qualityCatalog = parseTrackQualitiesJson(src, srcId),
                        ),
                    )
                }
            }
        }.getOrNull() ?: return@withContext null
        updateRemoteAccounts(remote)
        return@withContext pluginEngine.preferences.sorted(remote) { it.sourceId }
    }
    pluginEngine.listPlatformAccounts()
}

suspend fun BridgeApiClient.createQrLogin(sourceId: String, channel: String? = null): QrSessionModel? =
    withContext(Dispatchers.IO) {
        LocalDiagnostics.record(DiagnosticEvent.QR_CREATE, remoteBridgeOnline)
        if (remoteBridgeOnline) {
            val remote = runCatching {
                val enc = URLEncoder.encode(sourceId, "UTF-8")
                val body = JSONObject().apply { if (!channel.isNullOrBlank()) put("channel", channel) }
                val root = request("POST", "/api/sources/$enc/auth/qr/create", body.toString())
                QrSessionModel(
                    key = root.optString("key"),
                    url = root.optString("url").ifBlank { null },
                    imageBase64 = root.optString("imageBase64").ifBlank { null },
                    prompt = root.optString("prompt").ifBlank { null },
                )
            }.getOrNull()
            return@withContext remote?.takeIf { it.key.isNotBlank() }
        }
        pluginEngine.createQrLogin(sourceId, channel)
    }

suspend fun BridgeApiClient.pollQrLogin(sourceId: String, key: String): QrPollModel? = withContext(Dispatchers.IO) {
    LocalDiagnostics.record(DiagnosticEvent.QR_POLL, remoteBridgeOnline)
    if (remoteBridgeOnline) {
        val remote = runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val root = request("POST", "/api/sources/$enc/auth/qr/poll", JSONObject().put("key", key).toString())
            val prof = root.optJSONObject("profile")
            QrPollModel(
                status = root.optString("status", "waiting"),
                nickname = prof?.optString("nickname")?.ifBlank { null } ?: root.optString("nickname").ifBlank { null },
                message = root.optString("message").ifBlank { null },
            )
        }.getOrNull()
        if (remote?.status in listOf("confirmed", "success")) {
            if (fetchAuthSummary().none { it.sourceId == sourceId && it.loggedIn && it.enabled }) {
                return@withContext QrPollModel("error", message = "Bridge 未恢复登录会话，请重试")
            }
            return@withContext remote?.copy(status = "confirmed")
        }
        return@withContext remote
    }
    pluginEngine.pollQrLogin(sourceId, key)
}.also { if (it?.status in listOf("success", "confirmed", "authorized")) accountVersion.incrementAndGet() }

suspend fun BridgeApiClient.cancelQrLogin(sourceId: String, key: String) = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            request("POST", "/api/sources/$enc/auth/qr/cancel", JSONObject().put("key", key).toString())
        }
    } else {
        pluginEngine.cancelQrLogin(sourceId, key)
    }
}

suspend fun BridgeApiClient.sendSmsCodeDetailed(
    sourceId: String,
    phone: String,
    countryCode: String = "86",
): AuthActionResult = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject().put("phone", phone.trim()).put("countryCode", countryCode.trim().ifEmpty { "86" })
            request("POST", "/api/sources/$enc/auth/sms/send", body.toString())
            AuthActionResult(true, message = "验证码已发送，请注意查收")
        }.getOrElse { AuthActionResult(false, message = it.message ?: "发送验证码失败") }
    }
    pluginEngine.sendSmsCode(sourceId, phone, countryCode)
}

suspend fun BridgeApiClient.sendSmsCode(sourceId: String, phone: String, countryCode: String = "86"): Boolean =
    sendSmsCodeDetailed(sourceId, phone, countryCode).ok

suspend fun BridgeApiClient.smsLoginDetailed(
    sourceId: String,
    phone: String,
    code: String,
    countryCode: String = "86",
): AuthActionResult = withContext(Dispatchers.IO) {
    LocalDiagnostics.record(DiagnosticEvent.SMS, remoteBridgeOnline)
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject()
                .put("phone", phone.trim())
                .put("code", code.trim())
                .put("countryCode", countryCode.trim().ifEmpty { "86" })
            val root = request("POST", "/api/sources/$enc/auth/sms/login", body.toString())
            val nick = root.optJSONObject("profile")?.optString("nickname")?.ifBlank { null } ?: "已认证听友"
            AuthActionResult(true, nickname = nick, message = "登录成功")
        }.getOrElse { AuthActionResult(false, message = it.message ?: "短信登录失败") }
    }
    pluginEngine.smsLogin(sourceId, phone, code, countryCode)
}.also { if (it.ok) accountVersion.incrementAndGet() }

suspend fun BridgeApiClient.smsLogin(
    sourceId: String,
    phone: String,
    code: String,
    countryCode: String = "86",
): String? = smsLoginDetailed(sourceId, phone, code, countryCode).takeIf { it.ok }?.nickname

suspend fun BridgeApiClient.passwordLogin(
    sourceId: String,
    account: String,
    password: String,
    countryCode: String = "86",
): AuthActionResult = withContext(Dispatchers.IO) {
    LocalDiagnostics.record(DiagnosticEvent.PASSWORD, remoteBridgeOnline)
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject()
                .put("phone", account.trim())
                .put("password", password)
                .put("countryCode", countryCode.trim().ifEmpty { "86" })
            val root = request("POST", "/api/sources/$enc/auth/password", body.toString())
            val nick = root.optJSONObject("profile")?.optString("nickname")?.ifBlank { null } ?: "已认证听友"
            AuthActionResult(true, nickname = nick, message = "登录成功")
        }.getOrElse { AuthActionResult(false, message = it.message ?: "密码登录失败") }
    }
    pluginEngine.passwordLogin(sourceId, account, password, countryCode)
}.also { if (it.ok) accountVersion.incrementAndGet() }

suspend fun BridgeApiClient.cookieLogin(
    sourceId: String,
    cookie: String,
    authorization: PluginWebAuthorization? = null,
): String? = withContext(Dispatchers.IO) {
    LocalDiagnostics.record(DiagnosticEvent.COOKIE, remoteBridgeOnline)
    if (cookie.isBlank()) return@withContext null
    if (authorization != null && !authorization.matches(this@cookieLogin, sourceId)) return@withContext null
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            if (authorization != null) {
                val current = fetchAuthSummary().firstOrNull { it.sourceId == sourceId }
                if (current == null || !current.enabled || !current.supported || current.pluginId != authorization.platform.pluginId ||
                    current.authorizationBridgeUrl != authorization.platform.authorizationBridgeUrl ||
                    current.webLoginAuthorizeUrl != authorization.platform.webLoginAuthorizeUrl ||
                    !authorization.matches(this@cookieLogin, sourceId)
                ) return@runCatching null
            }
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            ensureActive()
            val root = request(
                "POST", "/api/sources/$enc/auth/cookie", JSONObject().put("cookie", cookie.trim()).toString(),
                expectedBaseUrl = authorization?.platform?.authorizationBridgeUrl ?: baseUrl,
            )
            if (root.opt("ok") != true || root.opt("loggedIn") != true) return@runCatching null
            root.optJSONObject("profile")?.optCleanStringOrNull("nickname") ?: "已认证听友"
        }.getOrNull()
    }
    pluginEngine.cookieLogin(sourceId, cookie, authorization?.platform)
}.also { if (it != null) accountVersion.incrementAndGet() }

suspend fun BridgeApiClient.logoutAuth(sourceId: String): Boolean = withContext(Dispatchers.IO) {
    LocalDiagnostics.record(DiagnosticEvent.LOGOUT, remoteBridgeOnline)
    runCatching {
        if (remoteBridgeOnline) {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val reply = request("POST", "/api/sources/$enc/auth/logout", "{}", expectedBaseUrl = baseUrl)
            reply.optBoolean("ok", true) && !reply.optBoolean("loggedIn", false)
        } else {
            pluginEngine.logout(sourceId)
            true
        }
    }.getOrDefault(false)
}.also { if (it) accountVersion.incrementAndGet() }

suspend fun BridgeApiClient.togglePlatform(sourceId: String, enabled: Boolean): Boolean = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            request("PATCH", "/api/platforms/$enc/toggle", JSONObject().put("enabled", enabled).toString())
            true
        }.getOrDefault(false)
    } else {
        pluginEngine.togglePlatform(sourceId, enabled)
    }
}

suspend fun BridgeApiClient.uninstallPlugin(pluginId: String): Boolean = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        runCatching {
            val enc = URLEncoder.encode(pluginId, "UTF-8")
            request("DELETE", "/api/plugins/$enc")
            true
        }.getOrDefault(false)
    } else {
        pluginEngine.uninstallPlugin(pluginId)
    }
}

suspend fun BridgeApiClient.fetchSourceLibraryLikedSongs(sourceId: String): List<SongModel> =
    fetchAccountLibrary(sourceId)?.likedSongs.orEmpty()

suspend fun BridgeApiClient.fetchBootstrap(refresh: Boolean = false): BootstrapCatalogModel = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        val path = if (refresh) "/api/bootstrap?refresh=1" else "/api/bootstrap"
        val endpoint = baseUrl
        val result = runCatching { parseBootstrapObject(request("GET", path, expectedBaseUrl = endpoint), endpoint) }
            .getOrElse { BootstrapCatalogModel(false).failed("Bridge 目录不可达或响应无效") }
        coroutineContext.ensureActive()
        if (endpoint != baseUrl) return@withContext BootstrapCatalogModel(false).failed("Bridge 已切换")
        if (result.stale) return@withContext result.copy(fetchedAt = remoteCatalog?.fetchedAt ?: 0)
        if (result.error == null) remoteCatalog = result
        return@withContext if (result.error != null) remoteCatalog?.failed(result.error) ?: result else result
    }
    pluginEngine.fetchBootstrap(refresh, coroutineContext[kotlinx.coroutines.Job])
}

suspend fun BridgeApiClient.setBootstrapConfig(repoUrl: String, reset: Boolean = false): BootstrapCatalogModel = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        return@withContext parseBootstrapObject(
            request("POST", "/api/bootstrap/config", JSONObject().put("repoUrl", repoUrl).put("reset", reset).toString()),
            baseUrl,
        ).also { remoteCatalog = it }
    }
    pluginEngine.setBootstrapConfig(repoUrl, reset)
}

suspend fun BridgeApiClient.connectBootstrapPlatforms(
    ids: List<String>,
    force: Boolean = false,
    acceptDisclaimer: Boolean = false,
): Int = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        val arr = JSONArray()
        ids.forEach { arr.put(it) }
        val root = request(
            "POST",
            "/api/bootstrap/connect",
            JSONObject().put("ids", arr).put("force", force).put("acceptDisclaimer", acceptDisclaimer).toString(),
        )
        return@withContext root.optJSONArray("installed")?.length() ?: 0
    }
    val (installed, errors) = pluginEngine.downloadBootstrapPlatforms(ids, force, acceptDisclaimer)
    if (installed.isEmpty() && errors.isNotEmpty()) {
        throw IllegalStateException(errors.first())
    }
    installed.size
}

suspend fun BridgeApiClient.fetchPluginUpdateStatus(): PluginForceUpdateStatusModel? = withContext(Dispatchers.IO) {
    if (!remoteBridgeOnline) return@withContext null
    runCatching { parseForceUpdateStatus(request("GET", "/api/plugins/update-status", expectedBaseUrl = baseUrl)) }.getOrNull()
}

suspend fun BridgeApiClient.triggerForcePluginUpdate(ids: List<String> = emptyList()): PluginForceUpdateStatusModel? =
    withContext(Dispatchers.IO) {
        if (!remoteBridgeOnline) return@withContext null
        val body = JSONObject().put("refresh", true).apply {
            if (ids.isNotEmpty()) put("ids", JSONArray(ids))
        }
        runCatching {
            parseForceUpdateStatus(request("POST", "/api/plugins/force-update", body.toString(), expectedBaseUrl = baseUrl))
        }.getOrNull()
    }

private fun parseForceUpdateStatus(obj: JSONObject?): PluginForceUpdateStatusModel? {
    if (obj == null) return null
    val updatedArr = obj.optJSONArray("updatedIds")
    val updatedIds = buildList {
        if (updatedArr != null) {
            for (i in 0 until updatedArr.length()) {
                val id = updatedArr.optString(i).trim()
                if (id.isNotEmpty()) add(id)
            }
        }
    }
    val itemsArr = obj.optJSONArray("items")
    val items = buildList {
        if (itemsArr != null) {
            for (i in 0 until itemsArr.length()) {
                val it = itemsArr.optJSONObject(i) ?: continue
                val id = it.optString("id").trim()
                if (id.isEmpty()) continue
                add(
                    PluginForceUpdateItemModel(
                        id = id,
                        name = it.optString("name", id).ifBlank { id },
                        currentVersion = it.optString("currentVersion", ""),
                        targetVersion = it.optString("targetVersion", ""),
                        minVersion = it.optString("minVersion", ""),
                        required = it.optBoolean("required", false),
                        forceUpdate = it.optBoolean("forceUpdate", false),
                        status = it.optString("status", ""),
                        error = it.optCleanStringOrNull("error"),
                        attempts = it.optInt("attempts", 0),
                    ),
                )
            }
        }
    }
    return PluginForceUpdateStatusModel(
        state = obj.optString("state", "idle"),
        blocking = obj.optBoolean("blocking", false),
        revision = obj.optLong("revision", 0L),
        message = obj.optString("message", ""),
        failedCount = obj.optInt("failedCount", items.count { it.status == "failed" }),
        updatedIds = updatedIds,
        items = items,
    )
}

private fun parseBootstrapObject(root: JSONObject, baseUrl: String): BootstrapCatalogModel {
    val configured = root.optBoolean("configured", false)
    val repoUrl = root.optCleanString("repoUrl")
    val name = root.optString("catalogName", "社区扩展目录")
    val discoveryMode = root.optString("discoveryMode", if (repoUrl.isBlank()) "community" else "custom")
    val disclaimerAccepted = root.optBoolean("disclaimerAccepted", false)
    val arr = root.getJSONArray("availablePlatforms")
    val list = buildList {
        for (i in 0 until arr.length()) {
            val row = arr.getJSONObject(i)
            val dl = row.optCleanString("url")
            check(dl.isNotBlank())
            val rawIcon = row.optString("iconUrl").ifBlank { null }
            val fullIcon = rawIcon?.let { if (it.startsWith("/")) "$baseUrl$it" else it }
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
                    id = row.optString("id", dl),
                    name = row.optString("name", "未命名平台"),
                    shortName = row.optString("shortName", row.optString("name", "未命名平台")),
                    version = row.optString("version", "1.0.0"),
                    installedVersion = row.optString("installedVersion", ""),
                    description = row.optString("description", "按需下载至本地沙盒运行"),
                    brandColor = row.optString("brandColor", "#5E9EFF").ifBlank { "#5E9EFF" },
                    glyph = row.optString("glyph", "♪").ifBlank { "♪" },
                    iconUrl = fullIcon,
                    authBadges = badges,
                    url = dl,
                    sha256 = row.optString("sha256").ifBlank { null },
                    installed = row.optBoolean("installed", false),
                    updateAvailable = row.optBoolean("updateAvailable", false),
                    enabled = row.optBoolean("enabled", false),
                    minVersion = row.optString("minVersion", "").trim(),
                    required = row.optBoolean("required", false),
                    forceUpdate = row.optBoolean("forceUpdate", false),
                    belowMinVersion = row.optBoolean("belowMinVersion", false),
                ),
            )
        }
    }
    val updateStatus = parseForceUpdateStatus(root.optJSONObject("pluginUpdateStatus"))
    val model = BootstrapCatalogModel(
        configured, repoUrl, name, list.distinctBy { it.id }, discoveryMode, disclaimerAccepted,
        pluginUpdateStatus = updateStatus,
    )
    return when {
        root.optBoolean("stale") -> model.failed("Bridge 目录已过期").copy(stale = true)
        root.optCleanString("error").isNotEmpty() -> model.failed("Bridge 获取目录失败")
        else -> model.copy(fetchedAt = System.currentTimeMillis())
    }
}
