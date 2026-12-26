// 按原始评论行推进游标，平台声明的下一位置优先于请求页长。
package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject

data class CommentPage(val items: List<CommentItemModel>, val total: Long, val next: Int?)

internal fun parseCommentPage(data: JSONObject, offset: Int): CommentPage {
    if (!data.optBoolean("supported", true)) throw UnsupportedOperationException()
    val rows = data.getJSONArray("items")
    val items = (0 until rows.length()).mapNotNull { i ->
        val row = rows.optJSONObject(i) ?: return@mapNotNull null
        val user = row.optJSONObject("user")
        val nickname = user?.optCleanStringOrNull("nickname") ?: row.optCleanString("nickname", "听友")
        val content = row.optCleanStringOrNull("content") ?: return@mapNotNull null
        val time = row.optLong("time")
        CommentItemModel(
            id = row.optCleanString("id").ifBlank { "$nickname:$time:$content" },
            nickname = nickname, content = content, likedCount = row.optInt("likedCount"),
            avatarUrl = DirectHttp.normalizeHttpsUrl(user?.optCleanStringOrNull("avatarUrl") ?: row.optCleanStringOrNull("avatarUrl")),
            timeLabel = row.optCleanString("timeStr").ifBlank { if (time > 0) DirectHttp.formatCnDateFromMs(time) else "" },
        )
    }.distinctBy { it.id }
    return CommentPage(items, data.optLong("total", -1), data.nextCursor(offset, rows.length(), 25))
}

internal suspend fun LocalPluginEngine.commentPage(song: SongModel, sort: String, offset: Int): CommentPage {
    val (rec, host) = findHostForSource(song.sourceId) ?: throw UnsupportedOperationException()
    val id = rec.sourceId
    val args = JSONArray().put(songToPluginJson(song))
    val data = when {
        host.supports(id, "coda.comments@1", "getComments") ->
            host.invoke(id, "coda.comments@1", "getComments", args.put(sort).put(offset).put(25))
        host.supports(id, "comments@1", "getComments") -> {
            val opts = JSONObject().put("sort", sort).put("limit", 25).put("offset", offset)
            host.invoke(id, "comments@1", "getComments", args.put(opts))
        }
        host.supports(id, "comments@1", "getSongComments") ->
            host.invoke(id, "comments@1", "getSongComments", args.put(25).put(offset))
        else -> throw UnsupportedOperationException()
    }
    return parseCommentPage(data as JSONObject, offset)
}

suspend fun LocalPluginEngine.fetchCommentsWithTotal(song: SongModel, sort: String = "hot"): Pair<List<CommentItemModel>, Long> =
    commentPage(song, sort, 0).let { it.items to it.total }
