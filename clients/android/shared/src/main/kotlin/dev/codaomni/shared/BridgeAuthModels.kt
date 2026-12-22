// Android 与 Wear OS 共享的平台账号登录、资料库同步与插件中心目录模型（远程 Bridge 或端上 QuickJS 沙盒无缝一致）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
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
    val webLoginUrl: String? = null,
    val webLoginTitle: String? = null,
    val webLoginHint: String? = null,
    val webLoginExtractScript: String? = null,
    val webLoginTokenLabel: String? = null,
    val loginButtonLabel: String? = null,
    val hasLibrary: Boolean,
    val nickname: String = "",
    val avatarUrl: String? = null,
    val membershipLabel: String = "",
    val qrChannels: List<QrChannelModel> = emptyList(),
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
    val installed: Boolean = false,
    val updateAvailable: Boolean = false,
    val enabled: Boolean = false,
)

data class BootstrapCatalogModel(
    val configured: Boolean,
    val repoUrl: String = "",
    val catalogName: String = "",
    val items: List<PluginRepoEntryModel> = emptyList(),
    val discoveryMode: String = "community",
    val disclaimerAccepted: Boolean = false,
)

suspend fun BridgeApiClient.fetchAuthSummary(): List<PlatformAccountModel> = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        val remote = runCatching {
            val root = request("GET", "/api/auth/summary")
            val arr = root.optJSONArray("platforms") ?: return@runCatching emptyList()
            buildList {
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
                    val rawAvatar = prof?.optString("avatarUrl")?.ifBlank { prof.optString("avatar") }?.ifBlank { null }
                    val rawIcon = src.optString("iconUrl").ifBlank { auth.optString("iconUrl") }.ifBlank { null }
                    val fullIcon = rawIcon?.let { if (it.startsWith("/")) "$baseUrl$it" else it }
                    add(
                        PlatformAccountModel(
                            sourceId = srcId,
                            pluginId = src.optString("pluginId", srcId).ifBlank { srcId },
                            name = src.optString("name", srcId),
                            shortName = src.optString("shortName", src.optString("name", srcId)),
                            description = auth.optString("description", ""),
                            brandColor = auth.optString("brandColor", "#5E9EFF").ifBlank { "#5E9EFF" },
                            glyph = src.optString("glyph", "♪").ifBlank { "♪" },
                            iconUrl = fullIcon,
                            order = src.optInt("order", 100),
                            enabled = auth.optBoolean("enabled", true),
                            supported = auth.optBoolean("supported", false),
                            loggedIn = auth.optBoolean("loggedIn", false),
                            supportsQr = auth.optBoolean("qr", false),
                            supportsSms = auth.optBoolean("sms", false),
                            supportsPassword = auth.optBoolean("password", false),
                            supportsCookie = auth.optBoolean("cookie", false),
                            supportsWebLogin = auth.optBoolean("webLogin", false),
                            webLoginUrl = auth.optString("webLoginUrl").ifBlank { null },
                            webLoginTitle = auth.optString("webLoginTitle").ifBlank { null },
                            webLoginHint = auth.optString("webLoginHint").ifBlank { null },
                            webLoginExtractScript = auth.optString("webLoginExtractScript").ifBlank { null },
                            webLoginTokenLabel = auth.optString("webLoginTokenLabel").ifBlank { null },
                            loginButtonLabel = auth.optString("loginButtonLabel").ifBlank { null },
                            hasLibrary = auth.optBoolean("hasLibrary", false),
                            nickname = prof?.optString("nickname").orEmpty(),
                            avatarUrl = DirectHttp.normalizeHttpsUrl(rawAvatar),
                            membershipLabel = mem?.optString("label").orEmpty(),
                            qrChannels = channels,
                        ),
                    )
                }
            }
        }.getOrDefault(emptyList())
        return@withContext remote
    }
    pluginEngine.listPlatformAccounts()
}

suspend fun BridgeApiClient.createQrLogin(sourceId: String, channel: String? = null): QrSessionModel? =
    withContext(Dispatchers.IO) {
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
            if (remote != null && remote.key.isNotBlank()) return@withContext remote
        }
        pluginEngine.createQrLogin(sourceId, channel)
    }

suspend fun BridgeApiClient.pollQrLogin(sourceId: String, key: String): QrPollModel? = withContext(Dispatchers.IO) {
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
        if (remote != null) return@withContext remote
    }
    pluginEngine.pollQrLogin(sourceId, key)
}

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
}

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
}

suspend fun BridgeApiClient.cookieLogin(sourceId: String, cookie: String): String? = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val root = request("POST", "/api/sources/$enc/auth/cookie", JSONObject().put("cookie", cookie.trim()).toString())
            root.optJSONObject("profile")?.optString("nickname")?.ifBlank { null } ?: "已认证听友"
        }.getOrNull()
    }
    pluginEngine.cookieLogin(sourceId, cookie)
}

suspend fun BridgeApiClient.logoutAuth(sourceId: String) = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            request("POST", "/api/sources/$enc/auth/logout", "{}")
        }
    } else {
        pluginEngine.logout(sourceId)
    }
}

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
    withContext(Dispatchers.IO) {
        if (remoteBridgeOnline) {
            return@withContext runCatching {
                val enc = URLEncoder.encode(sourceId, "UTF-8")
                val root = request("GET", "/api/sources/$enc/library")
                val arr = root.optJSONArray("likedSongs") ?: return@runCatching emptyList()
                buildList {
                    for (i in 0 until arr.length()) add(parseSongObject(arr.getJSONObject(i), sourceId))
                }
            }.getOrDefault(emptyList())
        }
        pluginEngine.fetchSourceLibrary(sourceId).second
    }

suspend fun BridgeApiClient.fetchBootstrap(refresh: Boolean = false): BootstrapCatalogModel = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        val path = if (refresh) "/api/bootstrap?refresh=1" else "/api/bootstrap"
        return@withContext runCatching { parseBootstrapObject(request("GET", path), baseUrl) }
            .getOrDefault(BootstrapCatalogModel(false))
    }
    pluginEngine.fetchBootstrap(refresh)
}

suspend fun BridgeApiClient.setBootstrapConfig(repoUrl: String, reset: Boolean = false): BootstrapCatalogModel = withContext(Dispatchers.IO) {
    if (remoteBridgeOnline) {
        return@withContext parseBootstrapObject(
            request("POST", "/api/bootstrap/config", JSONObject().put("repoUrl", repoUrl).put("reset", reset).toString()),
            baseUrl,
        )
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

private fun parseBootstrapObject(root: JSONObject, baseUrl: String): BootstrapCatalogModel {
    val configured = root.optBoolean("configured", false)
    val repoUrl = root.optString("repoUrl", "")
    val name = root.optString("catalogName", "社区扩展目录")
    val discoveryMode = root.optString("discoveryMode", if (repoUrl.isBlank()) "community" else "custom")
    val disclaimerAccepted = root.optBoolean("disclaimerAccepted", false)
    val arr = root.optJSONArray("availablePlatforms")
    val list = buildList {
        if (arr != null) {
            for (i in 0 until arr.length()) {
                val row = arr.optJSONObject(i) ?: continue
                val dl = row.optString("url")
                if (dl.isBlank()) continue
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
                    ),
                )
            }
        }
    }
    return BootstrapCatalogModel(configured, repoUrl, name, list, discoveryMode, disclaimerAccepted)
}
