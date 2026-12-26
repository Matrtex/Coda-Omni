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

internal class SearchState(
    private val main: CoroutineDispatcher = Dispatchers.Main,
) {
    var results by mutableStateOf(SearchBundleResult())
        private set
    var busy by mutableStateOf(false)
        private set
    var failed by mutableStateOf(false)
        private set
    private var job: Job? = null
    private var query: Pair<String, String>? = null
    private var generation = 0L

    fun cancel(clear: Boolean = false) {
        generation++
        job?.cancel()
        busy = false
        if (clear) {
            query = null
            results = SearchBundleResult()
            failed = false
        }
    }

    fun search(
        keyword: String,
        source: String,
        local: List<SongModel>,
        scope: CoroutineScope,
        bridge: BridgeApiClient,
        feed: AppFeedState,
    ) {
        load(keyword, source, local, scope, bridge.remoteBridgeOnline, {
            feed.scrollRegistry.clearPrefix("search:shelf:")
            feed.scrollRegistry.clearPrefix("search:main")
        }) { partial -> bridge.aggregateSearchBundleStreaming(keyword.trim(), source, partial) }
    }

    internal fun load(
        keyword: String,
        source: String,
        local: List<SongModel>,
        scope: CoroutineScope,
        remote: Boolean,
        resetScroll: () -> Unit,
        request: suspend (suspend (SearchBundleResult) -> Unit) -> SearchBundleResult,
    ) {
        val text = keyword.trim()
        val changed = query != (text to source)
        cancel(changed || text.isEmpty())
        if (text.isEmpty()) return
        query = text to source
        val matched = local.filter { it.title.contains(text, true) || it.artistText.contains(text, true) }
        if (changed) {
            resetScroll()
            results = SearchBundleResult(songs = matched)
        }
        val id = generation
        busy = true
        failed = false
        fun apply(snapshot: SearchBundleResult) {
            if (id == generation && (snapshot.hasContent || !results.hasContent)) {
                results = snapshot.copy(songs = matched + snapshot.songs)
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
                if (id == generation) busy = false
            }
        }
    }
}
