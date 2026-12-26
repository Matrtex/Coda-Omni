// 校验云端红心写入权限和回执，拒绝、切号和网络异常均不更改本机收藏。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

enum class CloudWrite(val message: String) {
    SAVED("云端红心已更新"), UNSUPPORTED("该平台不支持云端红心"), LOGIN("请先登录该平台"),
    CHANGED("账号已切换，请重新操作"), REJECTED("平台拒绝了云端红心操作"), OFFLINE("云端操作未确认，请检查网络后刷新")
}

internal fun cloudReceipt(code: Int, data: JSONObject, liked: Boolean): CloudWrite = when {
    code == 409 -> CloudWrite.CHANGED
    code == 401 || data.optString("reason") == "login_required" -> CloudWrite.LOGIN
    code == 404 || data.opt("supported") == false -> CloudWrite.UNSUPPORTED
    code >= 500 -> CloudWrite.OFFLINE
    code !in 200..299 || data.opt("ok") != true || data.opt("liked") != liked -> CloudWrite.REJECTED
    else -> CloudWrite.SAVED
}

suspend fun BridgeApiClient.setCloudLiked(
    account: PlatformAccountModel,
    song: SongModel,
    liked: Boolean,
): CloudWrite = withContext(Dispatchers.IO) {
    if (account.sourceId != song.sourceId || !account.loggedIn || !account.enabled) return@withContext CloudWrite.LOGIN
    if (!account.hasLibrary || !account.supportsSetLiked) return@withContext CloudWrite.UNSUPPORTED
    val entity = songToPluginJson(song)
    try {
        if (account.authorizationBridgeUrl != null) {
            if (!remoteBridgeOnline || account.authorizationBridgeUrl != baseUrl) return@withContext CloudWrite.CHANGED
            val body = JSONObject().put("sourceId", song.sourceId).put("song", entity).put("liked", liked)
            val (code, data) = requestRaw("POST", "/api/library/like", body.toString(), expectedBaseUrl = account.authorizationBridgeUrl)
            cloudReceipt(code, data, liked)
        } else {
            val (record, host) = pluginEngine.findHostForSource(song.sourceId) ?: return@withContext CloudWrite.UNSUPPORTED
            if (remoteBridgeOnline || record.id != account.pluginId || record.sha256 != account.localPluginSha256 ||
                !host.supports(song.sourceId, "library@1", "setLiked")
            ) {
                return@withContext CloudWrite.CHANGED
            }
            when (val result = host.invoke(song.sourceId, "library@1", "setLiked", JSONArray().put(entity).put(liked))) {
                true -> CloudWrite.SAVED
                is JSONObject -> cloudReceipt(200, result.apply { if (!has("liked")) put("liked", liked) }, liked)
                else -> CloudWrite.REJECTED
            }
        }
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        CloudWrite.OFFLINE
    }
}
