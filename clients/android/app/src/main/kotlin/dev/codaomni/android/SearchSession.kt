// 搜索页的请求生命周期、资料库结果和本地联想。
package dev.codaomni.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.Job

internal class SearchSession {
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
    var job: Job? = null
    val searching get() = streaming && result == SearchBundleResult()

    fun reset() {
        generation++
        job?.cancel()
        job = null
        streaming = false
        submitted = false
        result = SearchBundleResult()
        playlists = emptyList()
    }

    fun begin(query: String, source: String, library: List<PlaylistItemModel>): Long {
        reset()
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
