// 管理单曲评论的计数缓存、来源和分页状态，正文仅在打开面板后请求。
package dev.codaomni.android.playback

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.shared.CommentItemModel
import dev.codaomni.shared.CommentPage
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

data class CommentState(
    val sort: String = "hot",
    val items: List<CommentItemModel> = emptyList(),
    val notes: List<CommentItemModel> = emptyList(),
    val total: Long? = null,
    val source: String? = null,
    val offset: Int = 0,
    val more: Boolean = false,
    val supported: Boolean = true,
    val loading: Boolean = false,
    val failed: Boolean = false,
) {
    fun append(page: CommentPage): CommentState {
        check(offset == 0 || source == page.matchedSourceId) { "分页来源变化" }
        val merged = (items + page.items).distinctBy {
            it.id.ifBlank { "${it.nickname}\u0000${it.timeLabel}\u0000${it.content}" }
        }
        return copy(
            items = merged,
            total = if (page.supported) page.total ?: total.takeIf { source == page.matchedSourceId } else null,
            source = page.matchedSourceId,
            offset = page.next ?: (offset + page.rawCount),
            more = page.hasMore && page.rawCount > 0,
            supported = page.supported,
            loading = false,
            failed = false,
        )
    }
}

internal class TrackComments(
    private val scope: CoroutineScope,
    private val requests: TrackRequests,
    private val session: () -> String,
    private val fetch: suspend (SongModel, String, Int, Boolean, Boolean, String?) -> CommentPage,
    private val allowFallback: Boolean = true,
    private val now: () -> Long = { System.nanoTime() / 1_000_000 },
) {
    private data class Key(val song: String, val session: String, val fallback: Boolean)
    private data class Count(val total: Long, val source: String, val time: Long)
    private val cache = linkedMapOf<Key, Count>()
    private var countJob: Job? = null
    private var stage = false
    var opened by mutableStateOf(false)
        private set
    private var ready = false
    private var song: SongModel? = null
    private var key: Key? = null
    var state by mutableStateOf(CommentState())
        private set

    fun reset(track: SongModel?) {
        countJob?.cancel()
        ready = false
        song = track
        key = null
        state = CommentState(loading = opened)
    }

    fun submitted() {
        ready = true
        refresh()
    }

    fun unavailable() {
        state = state.copy(loading = false, failed = true)
    }

    fun showStage(visible: Boolean) {
        stage = visible
        if (visible) refresh() else {
            countJob?.cancel()
            showPanel(false)
        }
    }

    private fun refresh() {
        val track = song ?: return
        if (!stage || !ready) return
        if (!track.localUri.isNullOrBlank()) {
            state = state.copy(supported = false, loading = false)
            return
        }
        val current = Key(track.songKey, session(), allowFallback)
        if (current != key) {
            countJob?.cancel()
            state = CommentState(notes = state.notes, loading = opened)
            key = current
            requests.changeCommentSort()
        }
        if (opened || state.items.isNotEmpty() || countJob?.isActive == true) return
        cache[current]?.takeIf { now() - it.time < 60_000 }?.let {
            state = state.copy(total = it.total, source = it.source)
            return
        }
        state = state.copy(total = null, source = null)
        countJob = scope.launch {
            val result = runCatching { fetch(track, "hot", 0, true, allowFallback, null) }.getOrNull() ?: return@launch
            currentCoroutineContext().ensureActive()
            if (current.session != session() || !result.supported || result.total == null) return@launch
            state = state.copy(total = result.total, source = result.matchedSourceId)
            saveCount(current)
        }
    }

    private fun saveCount(current: Key) {
        val count = state.total?.takeIf { it > 0L } ?: return
        val source = state.source ?: return
        cache[current] = Count(count, source, now())
        if (cache.size > 64) cache.remove(cache.keys.first())
    }

    fun showPanel(visible: Boolean) {
        opened = visible
        if (visible) {
            countJob?.cancel()
            refresh()
            if (!ready && !state.failed) state = state.copy(loading = true)
        } else {
            state = state.copy(loading = false)
        }
        requests.showComments(visible)
    }

    fun sort(value: String) {
        if (!state.supported || state.sort == value || !ready) return
        state = CommentState(sort = value, notes = state.notes, total = state.total, source = state.source, loading = true)
        requests.changeCommentSort()
    }

    fun next() {
        if (!state.loading && (state.failed || state.more)) requests.changeCommentSort()
    }

    suspend fun load(): Boolean {
        val track = song ?: return false
        val current = key ?: return false
        state = state.copy(loading = true, failed = false)
        return try {
            val page = fetch(track, state.sort, state.offset, false, allowFallback, state.source)
            currentCoroutineContext().ensureActive()
            check(session() == current.session)
            state = state.append(page)
            cache.remove(current)
            saveCount(current)
            true
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            currentCoroutineContext().ensureActive()
            state = state.copy(loading = false, failed = true)
            false
        }
    }

    fun addNote(content: String) {
        val clean = content.trim().ifEmpty { return }
        val note = CommentItemModel("local-${System.nanoTime()}", "我的听歌随笔", clean, timeLabel = "刚刚")
        state = state.copy(notes = listOf(note) + state.notes)
    }
}
