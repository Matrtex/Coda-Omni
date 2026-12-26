// 管理本机收藏、可选的旧版恢复和仅在当前登录会话中可见的各平台资料库。

package dev.codaomni.android

import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.shared.AccountLibrary
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.LikeSort
import dev.codaomni.shared.LikeList
import dev.codaomni.shared.sortedLikes
import dev.codaomni.shared.PlaylistItemModel
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll

@Stable
internal class AccountLibraryState(
    saved: List<SongModel>?,
    legacy: List<SongModel>,
    private val persist: (List<SongModel>) -> Unit,
) {
    private val legacyTracks = legacy.distinctBy { it.songKey }.partition {
        it.sourceId.equals("local", true) || !it.localUri.isNullOrBlank()
    }
    val recoverable = legacyTracks.second
    var local by mutableStateOf((saved ?: legacyTracks.first).distinctBy { it.songKey })
        private set
    private var accounts = emptyMap<String, PlatformAccountModel>()
    private var snapshots by mutableStateOf(emptyMap<String, AccountLibrary>())
    var sort by mutableStateOf(LikeSort.NEWEST)
        private set
    var saveSort: (LikeSort) -> Unit = {}
    fun select(order: LikeSort) {
        sort = order
        saveSort(order)
    }
    var failures by mutableStateOf(emptySet<String>())
        private set
    private var generation = 0L
    var syncing by mutableStateOf(false)
        private set
    var messages by mutableStateOf(emptyMap<String, String>())
        private set
    val failed get() = failures.isNotEmpty()

    val playlists by derivedStateOf {
        snapshots.values.flatMap { it.playlists.orEmpty() }.distinctBy { it.playlistKey }
    }
    val cloudKeys by derivedStateOf {
        snapshots.values.flatMap { it.likedSongs.orEmpty() }.mapTo(hashSetOf()) { it.songKey }
    }
    val listing by derivedStateOf {
        LikeList(sortedLikes(snapshots.values.flatMap { it.likedSongs.orEmpty() }, local, sort))
    }
    val likes get() = listing.all
    val currentTicket get() = generation

    fun beginSync(changedSourceId: String? = null, resetAll: Boolean = false): Long {
        syncing = true
        if (resetAll) {
            messages = emptyMap()
            snapshots = emptyMap()
            failures = emptySet()
            accounts = emptyMap()
        } else if (changedSourceId != null) {
            messages = messages - changedSourceId
            snapshots = snapshots - changedSourceId
            failures = failures - changedSourceId
            accounts = accounts - changedSourceId
        }
        return ++generation
    }

    fun isCurrent(ticket: Long) = generation == ticket

    fun finish(ticket: Long) {
        if (isCurrent(ticket)) syncing = false
    }

    fun publishLists(ticket: Long, source: String, lists: List<dev.codaomni.shared.PlaylistItemModel>) {
        if (!isCurrent(ticket)) return
        val previous = snapshots[source] ?: return
        snapshots = snapshots + (source to previous.copy(playlists = lists))
    }

    // 歌单摘要按来源即时发布，喜欢全部就绪后统一发布，避免慢平台的结果改变已展示的首批顺序。
    suspend fun sync(
        ticket: Long,
        platforms: List<PlatformAccountModel>,
        onlySourceId: String? = null,
        summary: (suspend (String) -> List<PlaylistItemModel>?)? = null,
        load: suspend (String) -> AccountLibrary?,
    ) {
        if (!isCurrent(ticket)) return
        val active = platforms.filter { it.enabled && it.loggedIn && it.hasLibrary }.associateBy { it.sourceId }
        val unchanged = active.keys.filter { active[it] == accounts[it] }.toSet()
        messages = messages.filterKeys { it in unchanged && onlySourceId != null && it != onlySourceId }
        failures = failures.intersect(unchanged)
        accounts = active
        snapshots = active.keys.associateWith { id ->
            snapshots[id]?.takeIf { id in unchanged } ?: AccountLibrary(null, null)
        }
        try {
            val complete = mutableMapOf<String, List<SongModel>>()
            coroutineScope {
                active.keys.filter { onlySourceId == null || it == onlySourceId }.map { source ->
                    async {
                        if (!isCurrent(ticket)) return@async
                        if (summary != null) {
                            val lists = try {
                                summary(source)
                            } catch (e: CancellationException) {
                                throw e
                            } catch (_: Exception) {
                                null
                            }
                            if (!isCurrent(ticket)) return@async
                            if (lists != null) {
                                val previous = snapshots[source] ?: return@async
                                snapshots = snapshots + (source to previous.copy(playlists = lists))
                            }
                        }
                        val data = try {
                            load(source)
                        } catch (e: CancellationException) {
                            throw e
                        } catch (_: Exception) {
                            null
                        }
                        if (!isCurrent(ticket)) return@async
                        val playlists = data?.playlists
                        val liked = data?.likedSongs
                        val message = when {
                            data?.restricted == true -> "账号权限受限，请检查授权"
                            data == null -> "资料库同步失败，请重试"
                            playlists == null -> "歌单同步失败，请重试"
                            liked == null -> "喜欢列表同步失败，请重试"
                            playlists.isEmpty() && liked.isEmpty() -> "资料库为空"
                            else -> "已同步 ${playlists.size} 个歌单、${liked.size} 首喜欢"
                        }
                        messages = messages + (source to message)
                        failures = if (playlists == null || liked == null || data.restricted) failures + source else failures - source
                        if (data?.restricted == true) {
                            snapshots = snapshots + (source to AccountLibrary(null, null, restricted = true))
                            return@async
                        }
                        playlists?.let { publishLists(ticket, source, it) }
                        liked?.let { complete[source] = it }
                    }
                }.awaitAll()
            }
            if (isCurrent(ticket)) snapshots = snapshots.mapValues { (id, previous) ->
                complete[id]?.let { previous.copy(likedSongs = it) } ?: previous
            }
        } finally {
            finish(ticket)
        }
    }

    fun toggle(song: SongModel): Boolean {
        val key = song.songKey
        val added = local.none { it.songKey == key }
        replaceLocal(if (added) listOf(song.copy(likedAt = System.currentTimeMillis())) + local else local.filterNot { it.songKey == key })
        return added
    }

    fun importLocal(songs: List<SongModel>): Int {
        val known = local.mapTo(mutableSetOf()) { it.songKey }
        val added = songs.filter { known.add(it.songKey) }
        if (added.isNotEmpty()) {
            replaceLocal(added + local)
        }
        return added.size
    }

    fun restoreSelection(selected: Set<String>) {
        val keys = recoverable.mapTo(mutableSetOf()) { it.songKey }
        val restored = recoverable.filter { it.songKey in selected }
        val retained = local.filter { it.songKey !in keys || it.songKey in selected }

        replaceLocal((retained + restored).distinctBy { it.songKey })
    }

    private fun replaceLocal(songs: List<SongModel>) {
        if (local == songs) return
        local = songs
        persist(songs)
    }
}
