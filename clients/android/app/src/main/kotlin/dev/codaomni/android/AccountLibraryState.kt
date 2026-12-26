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
    private var hidden by mutableStateOf(emptySet<String>())
    private var generation = 0L
    var syncing by mutableStateOf(false)
        private set
    var messages by mutableStateOf(emptyMap<String, String>())
        private set
    var failed by mutableStateOf(false)
        private set

    val playlists by derivedStateOf {
        snapshots.values.flatMap { it.playlists.orEmpty() }.distinctBy { it.playlistKey }
    }
    val likes by derivedStateOf {
        val cloud = snapshots.values.flatMap { it.likedSongs.orEmpty() }.filterNot { it.songKey in hidden }
        (local + cloud).distinctBy { it.songKey }
    }

    fun beginSync(changedSourceId: String? = null, resetAll: Boolean = false): Long {
        syncing = true
        failed = false
        if (resetAll) {
            messages = emptyMap()
            snapshots = emptyMap()
            hidden = emptySet()
            accounts = emptyMap()
        } else if (changedSourceId != null) {
            messages = messages - changedSourceId
            snapshots = snapshots - changedSourceId
            hidden = hidden.filterNot { it.startsWith("$changedSourceId:", ignoreCase = true) }.toSet()
            accounts = accounts - changedSourceId
        }
        return ++generation
    }

    fun isCurrent(ticket: Long) = generation == ticket

    fun finish(ticket: Long) {
        if (isCurrent(ticket)) syncing = false
    }

    // 平台返回顺序不影响展示顺序。每个平台单独发布，慢请求不会挡住其他平台或首屏推荐。
    suspend fun sync(
        ticket: Long,
        platforms: List<PlatformAccountModel>,
        onlySourceId: String? = null,
        load: suspend (String) -> AccountLibrary?,
    ) {
        if (!isCurrent(ticket)) return
        val active = platforms.filter { it.enabled && it.loggedIn && it.hasLibrary }.associateBy { it.sourceId }
        val unchanged = active.keys.filter { active[it] == accounts[it] }.toSet()
        hidden = hidden.filter { it.substringBefore(':') in unchanged }.toSet()
        messages = messages.filterKeys { it in unchanged && onlySourceId != null && it != onlySourceId }
        accounts = active
        snapshots = active.keys.associateWith { id ->
            snapshots[id]?.takeIf { id in unchanged } ?: AccountLibrary(null, null)
        }
        try {
            coroutineScope {
                active.keys.filter { onlySourceId == null || it == onlySourceId }.map { source ->
                    async {
                        if (!isCurrent(ticket)) return@async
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
                        failed = messages.values.any { "失败" in it || "受限" in it }
                        val previous = snapshots[source] ?: return@async
                        snapshots = snapshots + (source to AccountLibrary(
                            if (data?.restricted == true) null else data?.playlists ?: previous.playlists,
                            if (data?.restricted == true) null else data?.likedSongs ?: previous.likedSongs,
                        ))
                    }
                }.awaitAll()
            }
        } finally {
            finish(ticket)
        }
    }

    fun toggle(song: SongModel): Boolean {
        val key = song.songKey
        if (likes.any { it.songKey == key }) {
            hidden = hidden + key
            replaceLocal(local.filterNot { it.songKey == key })
            return false
        }
        hidden = hidden - key
        replaceLocal(listOf(song) + local)
        return true
    }

    fun importLocal(songs: List<SongModel>): Int {
        val known = local.mapTo(mutableSetOf()) { it.songKey }
        val added = songs.filter { known.add(it.songKey) }
        if (added.isNotEmpty()) {
            hidden = hidden - added.map { it.songKey }.toSet()
            replaceLocal(added + local)
        }
        return added.size
    }

    fun restoreSelection(selected: Set<String>) {
        val keys = recoverable.mapTo(mutableSetOf()) { it.songKey }
        val restored = recoverable.filter { it.songKey in selected }
        val retained = local.filter { it.songKey !in keys || it.songKey in selected }
        hidden = hidden - selected
        replaceLocal((retained + restored).distinctBy { it.songKey })
    }

    private fun replaceLocal(songs: List<SongModel>) {
        if (local == songs) return
        local = songs
        persist(songs)
    }
}
