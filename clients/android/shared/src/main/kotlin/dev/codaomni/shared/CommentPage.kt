// 统一 Bridge 与本机插件的评论计数、原始分页游标和跨源校验。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject

data class CommentPage(
    val items: List<CommentItemModel>,
    val total: Long?,
    val rawCount: Int,
    val hasMore: Boolean,
    val supported: Boolean,
    val matchedSourceId: String,
    val next: Int? = null,
    val canPostComment: Boolean = false,
)

internal data class CommentQuery(val sort: String, val offset: Int, val countOnly: Boolean) {
    val limit = if (countOnly) 1 else 25
}

internal fun parseCommentPage(
    root: JSONObject,
    query: CommentQuery,
    source: String,
    endpoint: String = "",
): CommentPage {
    check(!root.optBoolean("failed") && root.optBoolean("ok", true) && root.isNull("error")) { "评论请求失败" }
    if (!root.optBoolean("supported", true)) return CommentPage(emptyList(), null, 0, false, false, source)
    val rows = root.optJSONArray("items") ?: root.optJSONArray("comments") ?: root.optJSONArray("hotComments")
    val total = listOf("total", "totalCount", "commentCount", "count").firstNotNullOfOrNull { key ->
        root.optLong(key, -1).takeIf { it >= 0 }
    }
    check(rows != null || (query.countOnly && total != null)) { "评论响应不完整" }
    val raw = rows?.length() ?: 0
    val items = if (query.countOnly) emptyList() else buildList {
        for (index in 0 until raw) {
            val row = rows?.optJSONObject(index) ?: continue
            val content = row.optCleanString("content")
            if (content.isBlank()) continue
            val user = row.optJSONObject("user")
            val avatar = user?.optCleanStringOrNull("avatarUrl") ?: row.optCleanStringOrNull("avatarUrl")
            val time = row.optCleanString("timeStr").ifBlank {
                row.optLong("time").takeIf { it > 0 }?.let(DirectHttp::formatCnDateFromMs).orEmpty()
            }
            add(
                CommentItemModel(
                    id = row.optCleanString("id").ifBlank { row.optCleanString("commentId") },
                    nickname = user?.optCleanStringOrNull("nickname") ?: row.optCleanString("nickname", "听友"),
                    content = content,
                    likedCount = row.optInt("likedCount"),
                    avatarUrl = if (avatar?.startsWith("/api/") == true && endpoint.isNotBlank()) endpoint + avatar
                        else DirectHttp.normalizeHttpsUrl(avatar),
                    timeLabel = time,
                ),
            )
        }
    }
    val more = !query.countOnly && raw > 0 && root.optBoolean("hasMore",
        total?.let { query.offset + raw < it } ?: (!root.isNull("nextOffset") || raw >= query.limit))
    val next = if (more) root.optInt("nextOffset", query.offset + raw) else null
    require(next == null || next > query.offset) { "评论游标没有前进" }
    val unique = items.distinctBy { it.id.ifBlank { "${it.nickname}\u0000${it.timeLabel}\u0000${it.content}" } }
    return CommentPage(unique, total, raw, more, true, source, next, root.opt("canPostComment") == true)
}

internal fun matchCommentSong(song: SongModel, source: String, hits: List<SongModel>): SongModel? {
    fun normalized(text: String) = text.lowercase().filter { it.isLetterOrDigit() }
    val artist = normalized(song.artistText.substringBefore('/'))
    if (artist.isBlank() || artist == "未知歌手") return null
    return hits.mapNotNull { candidate ->
        if (normalized(candidate.title) != normalized(song.title) ||
            normalized(candidate.artistText.substringBefore('/')) != artist
        ) return@mapNotNull null
        scoreCrossMatchCandidate(song, source, candidate)?.let { it to candidate }
    }.maxByOrNull { it.first }?.second
}

private suspend fun QuickJsPluginHost.supportsComments(source: String) =
    supports(source, "coda.comments@1", "getComments") || supports(source, "comments@1", "getComments") ||
        supports(source, "comments@1", "getSongComments")

private suspend fun QuickJsPluginHost.readComments(source: String, song: SongModel, query: CommentQuery): CommentPage {
    val args = JSONArray().put(songToPluginJson(song))
    val raw = if (supports(source, "coda.comments@1", "getComments")) {
        invoke(source, "coda.comments@1", "getComments", args.put(query.sort).put(query.offset).put(query.limit))
    } else {
        val options = JSONObject().put("sort", query.sort).put("limit", query.limit)
            .put("offset", query.offset).put("countOnly", query.countOnly)
        val modern = runCatching {
            invoke(source, "comments@1", "getComments", JSONArray().put(songToPluginJson(song)).put(options))
        }.getOrNull()
        currentCoroutineContext().ensureActive()
        modern ?: invoke(source, "comments@1", "getSongComments", args.put(query.limit).put(query.offset).put(query.sort))
    }
    return parseCommentPage(raw as? JSONObject ?: error("未返回评论"), query, source)
}

internal suspend fun LocalPluginEngine.commentPage(
    song: SongModel,
    query: CommentQuery,
    allowFallback: Boolean,
    pinnedSource: String?,
): CommentPage {
    val original = song.sourceId
    val primary = if (pinnedSource == null || pinnedSource == original) findHostForSource(original) else null
    val first = if (primary != null && primary.second.supportsComments(original)) {
        withTimeoutOrNull(5000L) { primary.second.readComments(original, song, query) } ?: error("评论请求超时")
    } else {
        CommentPage(emptyList(), null, 0, false, false, original)
    }
    val writable = primary != null && primary.first.mode == "enabled" && first.supported &&
        primary.second.commentWriter(original) != null
    val page = first.copy(canPostComment = writable)
    if (!allowFallback || pinnedSource == original || first.rawCount > 0 || (first.total ?: 0) > 0) return page
    currentCoroutineContext().ensureActive()
    val keyword = "${song.title} ${song.artistText.substringBefore('/').trim()}".trim()
    val results = coroutineScope {
        enabledHosts().filter { (rec, host) ->
            rec.sourceId != original && (pinnedSource == null || rec.sourceId == pinnedSource) &&
                host.supportsComments(rec.sourceId) && host.hasCapability(rec.sourceId, "search@1")
        }.map { (rec, host) ->
            async {
                try {
                    withTimeoutOrNull(5000L) {
                        val source = rec.sourceId
                        val target = matchCommentSong(song, source, searchSongs(keyword, source))
                            ?: return@withTimeoutOrNull first
                        host.readComments(source, target, query).copy(canPostComment = false)
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    null
                }
            }
        }.awaitAll()
    }
    results.filterNotNull().firstOrNull {
        it.matchedSourceId == pinnedSource || it.rawCount > 0 || (it.total ?: 0) > 0
    }?.let { return it }
    check(pinnedSource == null && null !in results) { "未能读取匹配来源的评论" }
    return page
}
