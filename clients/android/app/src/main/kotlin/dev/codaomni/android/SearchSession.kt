// 搜索按查询代次提交快照，取消和过期回调不能覆盖新查询的加载状态。
package dev.codaomni.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.LocalDiagnostics
import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.ranked
import dev.codaomni.shared.aggregateSearchBundleStreaming
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal val SearchBundleResult.hasContent
    get() = songs.isNotEmpty() || artists.isNotEmpty() || albums.isNotEmpty()

internal class SearchSession(private val main: CoroutineDispatcher = Dispatchers.Main) {
    var generation by mutableStateOf(0L)
        private set
    var result by mutableStateOf(SearchBundleResult())
        private set
    var playlists by mutableStateOf(emptyList<PlaylistItemModel>())
        private set
    var streaming by mutableStateOf(false)
        private set
    var submitted by mutableStateOf(false)
        private set
    private var job: Job? = null
    private var lastQuery: Pair<String, String>? = null
    var failed by mutableStateOf(false)
        private set
    val searching get() = streaming && result == SearchBundleResult()

    fun cancel() {
        generation++
        job?.cancel()
        job = null
        streaming = false
        failed = false
    }

    fun reset() {
        cancel()
        lastQuery = null
        submitted = false
        result = SearchBundleResult()
        playlists = emptyList()
    }

    fun begin(query: String, source: String, library: List<PlaylistItemModel>): Long {
        if (lastQuery == (query to source)) cancel() else reset()
        lastQuery = query to source
        submitted = query.isNotBlank()
        streaming = submitted && source != "library"
        if (submitted && source == "library") {
            playlists = library.filter { it.name.contains(query, true) }.distinctBy { it.playlistKey }
                .sortedByDescending { it.name.equals(query, true) }
        }
        return generation
    }

    fun publish(ticket: Long, snapshot: SearchBundleResult) {
        if (generation == ticket) result = snapshot
    }

    fun finish(ticket: Long) {
        if (generation == ticket) streaming = false
    }

    fun search(
        keyword: String, source: String, local: List<SongModel>, scope: CoroutineScope,
        bridge: BridgeApiClient, feed: AppFeedState, accounts: List<PlatformAccountModel>, lists: List<LocalPlaylist>,
    ) {
        val text = keyword.trim()
        if (text.isNotEmpty()) feed.recordSearch(text)
        val enabled = accounts.filter { it.enabled }
        val order = enabled.mapIndexed { i, pf -> pf.sourceId.lowercase() to i }.toMap()
        val primary = feed.primarySearchSource.ifBlank { enabled.firstOrNull()?.sourceId.orEmpty() }
        val tracks = if (source == "library") local + feed.library.likes + lists.flatMap { it.songs } else local.toList()
        val shelves = feed.library.playlists + lists.map {
            PlaylistItemModel(it.id, name = it.title, isCloud = false, trackCount = it.songs.size)
        }
        load(text, source, scope, bridge.remoteBridgeOnline, {
            feed.scrollRegistry.clearPrefix("search:shelf:")
            feed.scrollRegistry.clearPrefix("search:main")
        }, shelves, { it.ranked(text, source, order, primary, tracks) }, feed::cacheSearch) { partial ->
            bridge.aggregateSearchBundleStreaming(text, source, partial)
        }
    }

    internal fun load(
        keyword: String, source: String, scope: CoroutineScope, remote: Boolean, resetScroll: () -> Unit,
        shelves: List<PlaylistItemModel> = emptyList(),
        rank: (SearchBundleResult) -> SearchBundleResult = { it },
        cache: (SearchBundleResult) -> Unit = {},
        request: suspend (suspend (SearchBundleResult) -> Unit) -> SearchBundleResult,
    ) {
        val changed = lastQuery != (keyword to source)
        val id = begin(keyword, source, shelves)
        if (!submitted) return
        if (changed) resetScroll()
        if (changed || !streaming) publish(id, rank(SearchBundleResult()))
        if (!streaming) return
        fun apply(snapshot: SearchBundleResult) {
            if (id == generation && (snapshot.hasContent || !result.hasContent)) {
                val rows = rank(snapshot)
                publish(id, rows)
                cache(rows)
            }
        }
        job = scope.launch {
            val started = System.nanoTime()
            try {
                val final = request {
                    withContext(main) { apply(it) }
                }
                apply(final)
                LocalDiagnostics.record(DiagnosticEvent.SEARCH_PAGE, remote, started, 0)
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (_: Exception) {
                if (id == generation) failed = true
                LocalDiagnostics.record(DiagnosticEvent.REQUEST_ERROR, remote, started)
            } finally {
                finish(id)
            }
        }
    }
}

internal const val SUGGEST_DELAY_MS = 60L

internal fun localSuggestions(
    query: String,
    history: List<String>,
    hot: List<String>,
    tracks: List<SongModel>,
    playlists: List<PlaylistItemModel>,
    cached: List<String>,
): List<String> {
    val q = query.trim()
    if (q.isEmpty()) return emptyList()
    val candidates = sequence {
        yieldAll(history)
        yieldAll(hot)
        tracks.forEach {
            yield(it.title)
            yield(it.artistText)
            yield(it.albumName)
        }
        playlists.forEach { yield(it.name) }
        yieldAll(cached)
    }
    return candidates.map { it.trim() }.filter { it.contains(q, true) && !it.equals(q, true) }
        .distinctBy { it.lowercase() }.take(8).toList()
}
