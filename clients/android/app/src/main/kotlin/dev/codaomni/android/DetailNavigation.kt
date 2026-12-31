// 集中保存各层详情与游标，分页和补队列复用同一读取器。
package dev.codaomni.android

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.android.playback.PlaybackCoordinator
import dev.codaomni.android.ui.screens.ArtistTitleEntry
import dev.codaomni.shared.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

internal fun AlbumItemModel.target() = DetailTarget(
    sourceId, id, name, DetailKind.ALBUM, coverUrl, artistName, artistId, trackCount, publishDate,
)
internal fun PlaylistItemModel.target() =
    DetailTarget(sourceId, id, name, DetailKind.PLAYLIST, coverUrl, count = trackCount, playlist = this)

internal class DetailRows(val target: DetailTarget, bridge: BridgeApiClient) {
    private val bridge = bridge
    private var reader = DetailReader(bridge, target)
    private val mutex = Mutex()
    var meta by mutableStateOf<DetailPage?>(null)
        private set
    var songs by mutableStateOf(emptyList<SongModel>())
        private set
    var albums by mutableStateOf(emptyList<AlbumItemModel>())
        private set
    var next by mutableStateOf<Int?>(0)
        private set
    var error by mutableStateOf(false)
        private set
    val total get() = when {
        next == null -> maxOf(songs.size, albums.size)
        else -> meta?.total ?: target.count
    }

    var artistReady by mutableStateOf(false)
        private set
    var supplementFailed by mutableStateOf(false)
        private set

    suspend fun fillArtist() {
        if (artistReady) return
        try {
            supplementArtist()
            artistReady = true
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            supplementFailed = true
            artistReady = true
        }
    }

    private suspend fun supplementArtist() {
        val current = meta ?: return
        if (current.cover != null && current.description.isNotBlank()) return
        val info = reader.artistMetadata() ?: return
        meta = current.copy(
            cover = info.cover ?: current.cover, referer = info.referer ?: current.referer,
            description = current.description.ifBlank { info.description }, name = info.name,
            aliases = (current.aliases + info.aliases).distinct(),
            music = current.music.copy(
                tags = (current.music.tags + info.music.tags).distinct(),
                genres = (current.music.genres + info.music.genres).distinct(),
                subtitle = current.music.subtitle.ifBlank { info.music.subtitle },
            ),
        )
    }

    suspend fun retryEmpty() {
        mutex.withLock {
            if (songs.isNotEmpty() || albums.isNotEmpty() || (next == 0 && !error)) return
            reader = DetailReader(bridge, target)
            artistReady = false
            supplementFailed = false
            meta = null
            error = false
            next = 0
        }
        load(0)
    }

    suspend fun load(offset: Int) = mutex.withLock {
        if (offset != next) return@withLock
        try {
            val version = bridge.playbackGeneration.value
            val page = reader.read(offset)
            currentCoroutineContext().ensureActive()
            if (target.kind == DetailKind.ALBUM) check(version == bridge.playbackGeneration.value)
            val tracks = (songs + page.songs).distinctBy { it.songKey }
            val records = (albums + page.albums).distinctBy { it.albumKey }
            check(page.next == null || tracks.size > songs.size || records.size > albums.size)
            if (meta == null) meta = page
            songs = tracks
            albums = records
            error = false
            next = page.next
        } catch (e: CancellationException) {
            if (target.kind != DetailKind.ALBUM) throw e
            currentCoroutineContext().ensureActive()
            error = true
        } catch (_: Exception) {
            error = true
        }
    }
}

internal class DetailEntry(val rows: DetailRows, val albums: DetailRows? = null, val expanded: Boolean = false) {
    val titleEntry = if (!expanded && albums != null) ArtistTitleEntry() else null
}

internal class DetailNavigation {
    val stack = mutableStateListOf<DetailEntry>()
    private var generation = 0L
    private var playRequest = 0L
    private var albumLoad: Job? = null
    private data class RecentAlbum(val rows: DetailRows, val version: Long, val until: Long)
    private val recentAlbums = linkedMapOf<Pair<String, String>, RecentAlbum>()
    lateinit var bridge: BridgeApiClient
    lateinit var playback: PlaybackCoordinator
    lateinit var scope: CoroutineScope
    var dismissPlayer: () -> Unit = {}

    fun clear() {
        generation++
        recentAlbums.clear()
        closeDetails()
    }

    fun closeDetails() {
        albumLoad?.cancel()
        stack.clear()
    }

    fun back() {
        if (stack.isNotEmpty()) stack.removeAt(stack.lastIndex)
        loadVisibleAlbum()
    }

    // 播放入口和详情共用同源读取器及其互斥锁，失败和空结果不跨入口保留。
    private fun rowsFor(target: DetailTarget): DetailRows {
        if (target.kind != DetailKind.ALBUM) return DetailRows(target, bridge)
        val key = target.source to target.id
        val version = bridge.playbackGeneration.value
        val now = android.os.SystemClock.elapsedRealtime()
        recentAlbums.values.removeAll {
            it.version != version || it.until <= now || it.rows.error ||
                (it.rows.next == null && it.rows.songs.isEmpty()) || it.rows.songs.size > 100
        }
        recentAlbums[key]?.let { return it.rows }
        val rows = DetailRows(target, bridge)
        recentAlbums[key] = RecentAlbum(rows, version, now + 30_000L)
        if (recentAlbums.size > 8) recentAlbums.remove(recentAlbums.keys.first())
        return rows
    }

    // 从点击即启动首批读取，退出立即取消，不等待出场动画销毁旧页面。
    private fun loadVisibleAlbum() {
        albumLoad?.cancel()
        val rows = stack.lastOrNull()?.rows ?: return
        if (rows.target.kind != DetailKind.ALBUM || rows.next != 0 || rows.error) return
        albumLoad = scope.launch(start = CoroutineStart.UNDISPATCHED) { rows.load(0) }
    }

    fun artist(source: String, id: String, name: String) = open(DetailTarget(source, id, name, DetailKind.ARTIST_SONGS))
    fun artist(item: ArtistItemModel) =
        open(DetailTarget(item.sourceId, item.id, item.name, DetailKind.ARTIST_SONGS, item.avatarUrl, count = item.musicSize))
    fun album(album: AlbumItemModel) = open(album.target())
    fun playlist(playlist: PlaylistItemModel) = open(playlist.target())
    fun expand(rows: DetailRows) { stack.add(DetailEntry(rows, expanded = true)) }

    private fun open(target: DetailTarget) {
        if (!target.valid) return playback.showToast("缺少同源详情 ID")
        dismissPlayer()
        val albums = if (target.kind == DetailKind.ARTIST_SONGS) DetailRows(target.copy(kind = DetailKind.ARTIST_ALBUMS), bridge) else null
        stack.add(DetailEntry(rowsFor(target), albums))
        loadVisibleAlbum()
    }

    fun play(target: DetailTarget) {
        if (!target.valid) return playback.showToast("缺少同源详情 ID")
        if (playback.activePlaylistKey == target.key) return playback.togglePlayPause()
        play(rowsFor(target))
    }

    fun play(rows: DetailRows, index: Int = 0, append: Boolean = false) {
        val request = ++playRequest
        val session = generation
        val original = playback.queueRevision
        scope.launch {
            if (rows.next == 0) rows.load(0)
            if (generation != session || request != playRequest || original != playback.queueRevision) return@launch
            if (rows.songs.isEmpty()) {
                playback.showToast(if (rows.error) "曲目加载失败，请重试" else "暂无曲目")
                return@launch
            }
            if (append) playback.appendPage(rows.songs) else playback.playSongList(rows.songs, index, rows.target.key)
            val token = playback.queueRevision
            var count = rows.songs.size
            while (generation == session && token == playback.queueRevision) {
                val offset = rows.next ?: break
                rows.load(offset)
                if (generation != session || token != playback.queueRevision) break
                if (rows.error) {
                    playback.showToast("后续曲目加载失败，可在详情重试")
                    break
                }
                playback.appendPage(rows.songs.drop(count))
                count = rows.songs.size
            }
        }
    }
}
