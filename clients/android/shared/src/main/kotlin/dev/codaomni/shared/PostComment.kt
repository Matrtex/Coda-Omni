// 本机插件和远程桥接共用发评参数及回执校验，提交后不跨源重试。
package dev.codaomni.shared

import java.net.URLEncoder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

private const val LOGIN = "请先登录该平台账号后再发表评论"
private const val UNSUPPORTED = "当前来源暂不支持发表评论"
private const val UNKNOWN = "未确认发表结果，请刷新评论"
private const val CHANGED = "账号或服务已变化，请重新打开评论"

internal suspend fun QuickJsPluginHost.commentWriter(source: String): String? =
    listOf("coda.comments@1", "comments@1").firstOrNull { supports(source, it, "postComment") }

class CommentPostException(message: String) : Exception(message)

internal fun postedComment(code: Int, result: JSONObject, endpoint: String): CommentItemModel {
    val item = if (endpoint.isEmpty()) result else result.optJSONObject("comment")
    val error = when {
        code == 401 || result.optString("code") == "login_required" ||
            result.optString("reason") == "login_required" -> LOGIN
        code == 501 || result.opt("supported") == false || result.optString("code") == "comment_unsupported" -> UNSUPPORTED
        code == 409 -> CHANGED
        code == 400 -> "请检查评论内容"
        code !in 200..299 || (endpoint.isNotEmpty() && result.opt("ok") != true) ||
            item == null || item.opt("ok") == false || !item.isNull("error") ||
            (item.opt("id") as? String).isNullOrBlank() || (item.opt("content") as? String).isNullOrBlank() -> UNKNOWN
        else -> null
    }
    if (error != null) throw CommentPostException(error)
    val page = JSONObject().put("items", JSONArray().put(item))
    return parseCommentPage(page, CommentQuery("latest", 0, false), "", endpoint).items.single()
}

suspend fun BridgeApiClient.postComment(
    song: SongModel,
    content: String,
    replyToCommentId: String? = null,
    expectedSession: String = commentSession,
): CommentItemModel = withContext(Dispatchers.IO) {
    val source = song.sourceId
    val text = content.trim()
    val reply = replyToCommentId?.trim()
    if (source.isBlank() || song.id.isBlank() || text.isBlank() || text.codePointCount(0, text.length) > 2000 ||
        (reply != null && (reply.isEmpty() || reply.codePointCount(0, reply.length) > 256))
    ) throw CommentPostException("评论内容须为 1 至 2000 个字符")
    val body = JSONObject().put("content", text).put("replyToCommentId", reply)
    val endpoint = baseUrl
    val remote = remoteBridgeOnline
    if (expectedSession != commentSession) throw CommentPostException(CHANGED)
    if (remote) {
        fun segment(raw: String) = URLEncoder.encode(raw, "UTF-8").replace("+", "%20")
        val path = "/api/tracks/${segment(source)}/${segment(song.id)}/comments"
        val (code, data) = requestRaw("POST", path, body.toString(), expectedBaseUrl = endpoint)
        postedComment(code, data, endpoint)
    } else {
        val (record, host) = pluginEngine.findHostForSource(source, signingIn = true)
            ?: throw CommentPostException(UNSUPPORTED)
        if (record.mode != "enabled") throw CommentPostException(UNSUPPORTED)
        val capability = host.commentWriter(source) ?: throw CommentPostException(UNSUPPORTED)
        if (!host.sessionRestored || pluginEngine.loadAuthSession(source)?.optCleanString("credential").isNullOrBlank()) {
            throw CommentPostException(LOGIN)
        }
        if (expectedSession != commentSession) throw CommentPostException(CHANGED)
        val args = JSONArray().put(body.put("trackId", song.id))
        val result = host.invoke(source, capability, "postComment", args) as? JSONObject ?: throw CommentPostException(UNKNOWN)
        postedComment(200, result, "")
    }
}
