// 以查询和来源为单位管理搜索生命周期，迟到的结果和结束事件不能覆盖新请求。
package dev.codaomni.android

import androidx.compose.runtime.*
import dev.codaomni.shared.*
import kotlinx.coroutines.*

internal class SearchSession(private val scope: CoroutineScope, private val bridge: BridgeApiClient) {
    var keyword by mutableStateOf("")
        private set
    var source by mutableStateOf("aggregate")
        private set
    var loading by mutableStateOf(false)
        private set
    var streaming by mutableStateOf(false)
        private set
    var results by mutableStateOf(SearchBundleResult())
        private set
    private var job: Job? = null
    private var revision = 0

    fun change(text: String = keyword, target: String = source) {
        revision++
        job?.cancel()
        keyword = text
        source = target
        loading = false
        streaming = false
        results = SearchBundleResult()
    }

    fun search(target: String, local: List<SongModel>) {
        change(target = target)
        val query = keyword.trim()
        if (query.isEmpty()) return
        val ticket = revision
        val matches = if (source == "aggregate") local.filter {
            it.title.contains(query, true) || it.artistText.contains(query, true)
        } else emptyList()
        results = SearchBundleResult(songs = matches)
        loading = matches.isEmpty()
        streaming = true
        fun apply(batch: SearchBundleResult) {
            if (ticket != revision) return
            results = SearchBundleResult(
                (results.songs + batch.songs).filter { target == "aggregate" || it.sourceId == target }.distinctBy { it.songKey },
                (results.artists + batch.artists).filter { target == "aggregate" || it.sourceId == target }.distinctBy { it.artistKey },
                (results.albums + batch.albums).filter { target == "aggregate" || it.sourceId == target }.distinctBy { it.albumKey },
            )
            if (results != SearchBundleResult()) loading = false
        }
        job = scope.launch {
            try {
                apply(bridge.aggregateSearchBundleStreaming(query, target) { batch ->
                    withContext(Dispatchers.Main) { apply(batch) }
                })
            } finally {
                if (ticket == revision) {
                    loading = false
                    streaming = false
                }
            }
        }
    }
}
