// Android 与 Wear OS 共享的平台账号登录、资料库同步与插件源批量接入模型及 BridgeApiClient 扩展。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.URLEncoder

data class QrChannelModel(
    val id: String,
    val label: String,
)

data class PlatformAccountModel(
    val sourceId: String,
    val name: String,
    val shortName: String,
    val supported: Boolean,
    val loggedIn: Boolean,
    val supportsQr: Boolean,
    val supportsSms: Boolean,
    val supportsCookie: Boolean,
    val supportsWebLogin: Boolean = false,
    val webLoginUrl: String? = null,
    val hasLibrary: Boolean,
    val nickname: String = "",
    val avatarUrl: String? = null,
    val membershipLabel: String = "",
    val qrChannels: List<QrChannelModel> = emptyList(),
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
    val version: String,
    val description: String,
    val url: String,
    val sha256: String? = null,
    val installed: Boolean = false,
)

data class BootstrapCatalogModel(
    val configured: Boolean,
    val catalogName: String,
    val items: List<PluginRepoEntryModel>,
)

suspend fun BridgeApiClient.fetchAuthSummary(): List<PlatformAccountModel> = withContext(Dispatchers.IO) {
    runCatching {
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
                            if (cid.isNotBlank()) {
                                val lbl = ch.optString("label").ifBlank { ch.optString("name", cid) }
                                add(QrChannelModel(cid, lbl))
                            }
                        }
                    }
                }
                val prof = auth.optJSONObject("profile")
                val mem = auth.optJSONObject("membership")
                val rawAvatar = prof?.optString("avatarUrl")?.ifBlank { prof.optString("avatar") }?.ifBlank { null }
                val avatarUrl = rawAvatar?.let {
                    if (it.startsWith("http://", ignoreCase = true)) "https://${it.substring(7)}" else it
                }
                add(
                    PlatformAccountModel(
                        sourceId = srcId,
                        name = src.optString("name", srcId),
                        shortName = src.optString("shortName", src.optString("name", srcId)),
                        supported = auth.optBoolean("supported", false),
                        loggedIn = auth.optBoolean("loggedIn", false),
                        supportsQr = auth.optBoolean("qr", false),
                        supportsSms = auth.optBoolean("sms", false),
                        supportsCookie = auth.optBoolean("cookie", false),
                        supportsWebLogin = auth.optBoolean("webLogin", false),
                        webLoginUrl = auth.optString("webLoginUrl").ifBlank { null },
                        hasLibrary = auth.optBoolean("hasLibrary", false),
                        nickname = prof?.optString("nickname").orEmpty(),
                        avatarUrl = avatarUrl,
                        membershipLabel = mem?.optString("label").orEmpty(),
                        qrChannels = channels,
                    ),
                )
            }
        }
    }.getOrDefault(emptyList())
}

suspend fun BridgeApiClient.createQrLogin(sourceId: String, channel: String? = null): QrSessionModel? =
    withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject().apply {
                if (!channel.isNullOrBlank()) put("channel", channel)
            }
            val root = request("POST", "/api/sources/$enc/auth/qr/create", body.toString())
            QrSessionModel(
                key = root.optString("key"),
                url = root.optString("url").ifBlank { null },
                imageBase64 = root.optString("imageBase64").ifBlank { null },
                prompt = root.optString("prompt").ifBlank { null },
            )
        }.getOrNull()
    }

suspend fun BridgeApiClient.pollQrLogin(sourceId: String, key: String): QrPollModel? = withContext(Dispatchers.IO) {
    runCatching {
        val enc = URLEncoder.encode(sourceId, "UTF-8")
        val root = request("POST", "/api/sources/$enc/auth/qr/poll", JSONObject().put("key", key).toString())
        val prof = root.optJSONObject("profile")
        QrPollModel(
            status = root.optString("status", "waiting"),
            nickname = prof?.optString("nickname")?.ifBlank { null } ?: root.optString("nickname").ifBlank { null },
            message = root.optString("message").ifBlank { null },
        )
    }.getOrNull()
}

suspend fun BridgeApiClient.cancelQrLogin(sourceId: String, key: String) = withContext(Dispatchers.IO) {
    runCatching {
        val enc = URLEncoder.encode(sourceId, "UTF-8")
        request("POST", "/api/sources/$enc/auth/qr/cancel", JSONObject().put("key", key).toString())
    }
}

suspend fun BridgeApiClient.sendSmsCode(sourceId: String, phone: String, countryCode: String = "86"): Boolean =
    withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject().put("phone", phone.trim()).put("countryCode", countryCode.trim().ifEmpty { "86" })
            request("POST", "/api/sources/$enc/auth/sms/send", body.toString())
            true
        }.getOrDefault(false)
    }

suspend fun BridgeApiClient.smsLogin(
    sourceId: String,
    phone: String,
    code: String,
    countryCode: String = "86",
): String? = withContext(Dispatchers.IO) {
    runCatching {
        val enc = URLEncoder.encode(sourceId, "UTF-8")
        val body = JSONObject()
            .put("phone", phone.trim())
            .put("code", code.trim())
            .put("countryCode", countryCode.trim().ifEmpty { "86" })
        val root = request("POST", "/api/sources/$enc/auth/sms/login", body.toString())
        root.optJSONObject("profile")?.optString("nickname")?.ifBlank { null } ?: "已认证听友"
    }.getOrNull()
}

suspend fun BridgeApiClient.cookieLogin(sourceId: String, cookie: String): String? = withContext(Dispatchers.IO) {
    runCatching {
        val enc = URLEncoder.encode(sourceId, "UTF-8")
        val root = request("POST", "/api/sources/$enc/auth/cookie", JSONObject().put("cookie", cookie.trim()).toString())
        root.optJSONObject("profile")?.optString("nickname")?.ifBlank { null } ?: "已认证听友"
    }.getOrNull()
}

suspend fun BridgeApiClient.logoutAuth(sourceId: String) = withContext(Dispatchers.IO) {
    runCatching {
        val enc = URLEncoder.encode(sourceId, "UTF-8")
        request("POST", "/api/sources/$enc/auth/logout", "{}")
    }
}

suspend fun BridgeApiClient.fetchSourceLibraryLikedSongs(sourceId: String): List<SongModel> =
    withContext(Dispatchers.IO) {
        runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val root = request("GET", "/api/sources/$enc/library")
            val arr = root.optJSONArray("likedSongs") ?: return@runCatching emptyList()
            buildList {
                for (i in 0 until arr.length()) {
                    add(parseSongObject(arr.getJSONObject(i), sourceId))
                }
            }
        }.getOrDefault(emptyList())
    }

suspend fun BridgeApiClient.fetchBootstrap(): BootstrapCatalogModel = withContext(Dispatchers.IO) {
    runCatching { parseBootstrapObject(request("GET", "/api/bootstrap")) }
        .getOrDefault(BootstrapCatalogModel(false, "", emptyList()))
}

suspend fun BridgeApiClient.setBootstrapConfig(repoUrl: String): BootstrapCatalogModel? = withContext(Dispatchers.IO) {
    runCatching {
        parseBootstrapObject(request("POST", "/api/bootstrap/config", JSONObject().put("repoUrl", repoUrl).toString()))
    }.getOrNull()
}

suspend fun BridgeApiClient.connectBootstrapPlatforms(ids: List<String>): Int = withContext(Dispatchers.IO) {
    runCatching {
        val arr = org.json.JSONArray()
        ids.forEach { arr.put(it) }
        val root = request("POST", "/api/bootstrap/connect", JSONObject().put("ids", arr).toString())
        root.optJSONArray("installed")?.length() ?: 0
    }.getOrDefault(0)
}

private fun parseBootstrapObject(root: JSONObject): BootstrapCatalogModel {
    val configured = root.optBoolean("configured", false)
    val name = root.optString("catalogName", "云端音乐平台")
    val arr = root.optJSONArray("availablePlatforms")
    val list = buildList {
        if (arr != null) {
            for (i in 0 until arr.length()) {
                val row = arr.optJSONObject(i) ?: continue
                val dl = row.optString("url")
                if (dl.isBlank()) continue
                add(
                    PluginRepoEntryModel(
                        id = row.optString("id", dl),
                        name = row.optString("name", "未命名平台"),
                        version = row.optString("version", "1.0.0"),
                        description = row.optString("description", "免登录即听访客音源"),
                        url = dl,
                        sha256 = row.optString("sha256").ifBlank { null },
                        installed = row.optBoolean("installed", false),
                    ),
                )
            }
        }
    }
    return BootstrapCatalogModel(configured, name, list)
}

suspend fun BridgeApiClient.fetchPluginRepo(repoUrl: String): Pair<String, List<PluginRepoEntryModel>>? =
    withContext(Dispatchers.IO) {
        runCatching {
            request("POST", "/api/plugin-repos", JSONObject().put("url", repoUrl).toString())
            val enc = URLEncoder.encode(repoUrl, "UTF-8")
            val root = request("GET", "/api/plugin-repos/fetch?url=$enc")
            val feed = root.optJSONObject("feed") ?: return@runCatching null
            val name = feed.optString("name", "插件源")
            val arr = feed.optJSONArray("plugins") ?: return@runCatching name to emptyList()
            val list = buildList {
                for (i in 0 until arr.length()) {
                    val row = arr.optJSONObject(i) ?: continue
                    val dl = row.optString("url")
                    if (dl.isBlank()) continue
                    add(
                        PluginRepoEntryModel(
                            id = row.optString("id", dl),
                            name = row.optString("name", "未命名平台"),
                            version = row.optString("version", "1.0.0"),
                            description = row.optString("description"),
                            url = dl,
                            sha256 = row.optString("sha256").ifBlank { null },
                        ),
                    )
                }
            }
            name to list
        }.getOrNull()
    }
