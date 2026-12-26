// 主页逐源快照与请求序号。只用同一登录会话已确认的响应替换对应来源。
package dev.codaomni.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.RecommendationShelf
import dev.codaomni.shared.mergeRecommendations
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.Flow

internal fun sameHomeAccounts(before: List<PlatformAccountModel>, after: List<PlatformAccountModel>): Boolean {
    fun keys(rows: List<PlatformAccountModel>) = rows.filter { it.enabled }.associate {
        it.sourceId to listOf(it.pluginId, it.authorizationBridgeUrl, it.loggedIn.toString(),
            it.accountId.ifBlank { it.nickname })
    }
    return keys(before) == keys(after)
}

internal fun snapshotScope(endpoint: String, platforms: List<PlatformAccountModel>): String? {
    val active = platforms.filter { it.enabled }.sortedBy { it.sourceId }
    if (active.any { it.loggedIn && it.accountId.isBlank() }) return null
    val fields = listOf(endpoint) + active.flatMap {
        listOf(it.sourceId, it.pluginId, it.loggedIn.toString(), if (it.loggedIn) it.accountId else "")
    }
    return fields.joinToString("") { "${it.length}:$it" }
}

internal class HomeRecommendations {
    private val shelves = mutableMapOf<String, RecommendBundleModel>()
    private val loaded = mutableSetOf<String>()
    private var generation = 0L
    var source by mutableStateOf("aggregate")
        private set
    var bundle by mutableStateOf(RecommendBundleModel())
        private set
    var loading by mutableStateOf(true)
        private set
    var refreshing by mutableStateOf(false)
        private set
    var failed by mutableStateOf(false)
        private set

    fun clear() {
        generation++
        shelves.clear()
        loaded.clear()
        bundle = RecommendBundleModel()
        loading = true
        refreshing = false
        failed = false
    }

    fun unavailable() {
        generation++
        failed = true
        refreshing = false
        loading = false
    }

    fun seed(snapshot: RecommendBundleModel) {
        if (shelves.isNotEmpty()) return
        val ids = snapshot.tracks.map { it.sourceId } + snapshot.playlists.map { it.sourceId } +
            snapshot.albums.map { it.sourceId }
        ids.distinct().forEach { id ->
            shelves[id] = RecommendBundleModel(
                snapshot.tracks.filter { it.sourceId == id },
                snapshot.playlists.filter { it.sourceId == id },
                snapshot.albums.filter { it.sourceId == id },
            )
        }
    }

    suspend fun load(
        requested: String,
        sources: List<String>,
        force: Boolean,
        save: (RecommendBundleModel) -> Unit,
        fetch: (List<String>) -> Flow<RecommendationShelf>,
    ) {
        val ticket = ++generation
        source = requested.takeIf { it in sources } ?: "aggregate"
        val ids = if (source == "aggregate") sources else listOf(source)
        val pending = ids.filter { force || it !in loaded }.toMutableSet()
        fun display() {
            bundle = mergeRecommendations(ids.mapNotNull { shelves[it] })
            loading = pending.isNotEmpty() && bundle == RecommendBundleModel()
            refreshing = pending.isNotEmpty() && !loading
        }
        failed = false
        display()
        if (pending.isEmpty()) return
        loaded.removeAll(pending)
        try {
            fetch(pending.toList()).collect { shelf ->
                if (ticket != generation || !pending.remove(shelf.sourceId)) return@collect
                val fresh = shelf.bundle
                if (fresh == null) {
                    failed = true
                } else {
                    shelves[shelf.sourceId] = fresh
                    loaded.add(shelf.sourceId)
                }
                display()
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            if (ticket == generation) failed = true
        } finally {
            if (ticket == generation) {
                if (pending.isNotEmpty()) failed = true
                loading = false
                refreshing = false
                if (loaded.isNotEmpty()) save(mergeRecommendations(sources.mapNotNull { shelves[it] }))
            }
        }
    }
}
