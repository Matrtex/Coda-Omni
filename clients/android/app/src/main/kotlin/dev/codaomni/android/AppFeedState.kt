// Android 全局持久化页面数据、详情 LRU 缓存与横/纵向滚动位置宿主：彻底消除切页重建、返回重刷与重复请求。

package dev.codaomni.android

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.android.ui.components.ScrollPositionRegistry
import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.ArtistItemModel
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.aggregateSearchBundleStreaming
import dev.codaomni.shared.fetchSourceLibrary
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import java.util.concurrent.atomic.AtomicLong

// 仅在本次刷新复用首个登录平台的喜欢列表，null 表示本次没有读取该列表。
internal data class HomeLibraries(
    val playlists: List<PlaylistItemModel> = emptyList(),
    val likedSongs: List<SongModel>? = null,
)

internal suspend fun fetchHomeLibraries(
    sourceIds: List<String>,
    likedSourceId: String?,
    fetchPlaylists: suspend (String) -> List<PlaylistItemModel>,
    fetchLocalLibrary: suspend (String) -> Pair<List<PlaylistItemModel>, List<SongModel>>,
): HomeLibraries = coroutineScope {
    val libraries = sourceIds.distinct().map { sourceId ->
        async {
            try {
                if (sourceId == likedSourceId) {
                    val (playlists, liked) = fetchLocalLibrary(sourceId)
                    HomeLibraries(playlists, liked)
                } else {
                    HomeLibraries(fetchPlaylists(sourceId))
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                HomeLibraries()
            }
        }
    }.awaitAll()
    HomeLibraries(libraries.flatMap { it.playlists }, libraries.firstNotNullOfOrNull { it.likedSongs })
}

@Stable
class AppFeedState {
    // 全应用横/纵向滚动位置持久化注册表
    val scrollRegistry = ScrollPositionRegistry()

    // 主页持久化状态（跨 Tab 切换保持滚动与数据，支持按源缓存瞬切与冷启动快照瞬显）
    var homeSourceId by mutableStateOf("aggregate")
    var homeBundle by mutableStateOf(RecommendBundleModel())
    var homeUserPlaylists by mutableStateOf<List<PlaylistItemModel>>(emptyList())
    var homeLoading by mutableStateOf(true)
    var homeRefreshing by mutableStateOf(false)
    var homeInitialized by mutableStateOf(false)

    // 社区扩展目录持久化状态（进入「我的」首帧即显零空白）
    var hubCatalog by mutableStateOf(BootstrapCatalogModel(false))
    var hubCatalogInitialized by mutableStateOf(false)

    // 新发现页持久化状态（1:1 对齐 Windows 新发现：热词、平台筛选、流式并发单曲/歌手/专辑）
    var discoverSourceId by mutableStateOf("aggregate")
    var discoverTopic by mutableStateOf("")
    var discoverHotKeywords by mutableStateOf<List<String>>(emptyList())
    var discoverSongs by mutableStateOf<List<SongModel>>(emptyList())
    var discoverArtists by mutableStateOf<List<ArtistItemModel>>(emptyList())
    var discoverAlbums by mutableStateOf<List<AlbumItemModel>>(emptyList())
    var discoverLoading by mutableStateOf(false)
    var discoverInitialized by mutableStateOf(false)

    // 搜索页无限二维专辑墙扩展发现池与随机重排种子
    var searchWallExtraAlbums by mutableStateOf<List<AlbumItemModel>>(emptyList())
    var searchWallSeed by mutableStateOf(0)
    private var searchWallLoadingMore = false
    private var searchWallSeedCursor = 0
    private var lastSearchWallFetchMs = 0L

    // 详情页、按源主页与热搜词会话级内存 LRU 缓存
    private val homeSourceCache = HashMap<String, Pair<RecommendBundleModel, List<PlaylistItemModel>>>()
    private val artistDetailCache = object : LinkedHashMap<String, ArtistDetailModel>(48, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ArtistDetailModel>?): Boolean = size > 40
    }
    private val albumDetailCache = object : LinkedHashMap<String, AlbumDetailModel>(48, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, AlbumDetailModel>?): Boolean = size > 40
    }
    private val playlistDetailCache = object : LinkedHashMap<String, List<SongModel>>(48, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<SongModel>>?): Boolean = size > 40
    }
    private val hotKeywordsCache = HashMap<String, List<String>>()

    private val homeReqSeq = AtomicLong(0L)
    private val discoverReqSeq = AtomicLong(0L)

    fun seedHomeFromDiskSnapshot(snapshot: RecommendBundleModel?) {
        if (snapshot == null || homeInitialized) return
        homeBundle = snapshot
        homeLoading = false
    }

    fun artistCacheKey(sourceId: String, artistId: String, artistName: String): String =
        "${sourceId.lowercase()}:${artistId.ifBlank { artistName.trim().lowercase() }}"

    fun albumCacheKey(sourceId: String, albumId: String, albumName: String): String =
        "${sourceId.lowercase()}:${albumId.ifBlank { albumName.trim().lowercase() }}"

    fun playlistCacheKey(sourceId: String, playlistId: String): String =
        "${sourceId.lowercase()}:$playlistId"

    fun getCachedArtistDetail(sourceId: String, artistId: String, artistName: String): ArtistDetailModel? =
        artistDetailCache[artistCacheKey(sourceId, artistId, artistName)]

    fun getCachedAlbumDetail(sourceId: String, albumId: String, albumName: String): AlbumDetailModel? =
        albumDetailCache[albumCacheKey(sourceId, albumId, albumName)]

    fun getCachedPlaylistDetail(sourceId: String, playlistId: String): List<SongModel>? =
        playlistDetailCache[playlistCacheKey(sourceId, playlistId)]

    fun getCachedHotKeywords(sourceId: String): List<String>? = hotKeywordsCache[sourceId]

    suspend fun fetchArtistDetailCached(
        bridge: BridgeApiClient,
        sourceId: String,
        artistId: String,
        artistName: String,
    ): ArtistDetailModel? {
        val key = artistCacheKey(sourceId, artistId, artistName)
        artistDetailCache[key]?.let { return it }
        val loaded = runCatching { bridge.fetchArtistDetail(sourceId, artistId, artistName) }.getOrNull()
        if (loaded != null && (loaded.hotSongs.isNotEmpty() || loaded.albums.isNotEmpty() || !loaded.avatarUrl.isNullOrBlank())) {
            artistDetailCache[key] = loaded
        }
        return loaded
    }

    suspend fun fetchAlbumDetailCached(
        bridge: BridgeApiClient,
        sourceId: String,
        albumId: String,
        albumName: String,
        artistName: String,
    ): AlbumDetailModel? {
        val key = albumCacheKey(sourceId, albumId, albumName)
        albumDetailCache[key]?.let { return it }
        val loaded = runCatching { bridge.fetchAlbumDetail(sourceId, albumId, albumName, artistName) }.getOrNull()
        if (loaded != null && loaded.tracks.isNotEmpty()) {
            albumDetailCache[key] = loaded
        }
        return loaded
    }

    suspend fun fetchPlaylistDetailCached(
        bridge: BridgeApiClient,
        sourceId: String,
        playlistId: String,
        name: String,
    ): List<SongModel> {
        val key = playlistCacheKey(sourceId, playlistId)
        playlistDetailCache[key]?.let { return it }
        val loaded = runCatching { bridge.fetchPlaylistDetail(sourceId, playlistId, name) }.getOrDefault(emptyList())
        if (loaded.isNotEmpty()) {
            playlistDetailCache[key] = loaded
        }
        return loaded
    }

    suspend fun fetchSearchHotKeywordsCached(bridge: BridgeApiClient, sourceId: String): List<String> {
        hotKeywordsCache[sourceId]?.takeIf { it.isNotEmpty() }?.let { return it }
        val loaded = runCatching { bridge.fetchHotSearchKeywords(sourceId) }.getOrDefault(emptyList())
        if (loaded.isNotEmpty()) {
            hotKeywordsCache[sourceId] = loaded
        }
        return loaded
    }

    /** 原子并发拉取主页推荐与已登录平台云端歌单：按源命中缓存即刻秒切，序号防抖避免旧请求晚到覆盖新选择。 */
    suspend fun loadHomeAtomically(
        bridge: BridgeApiClient,
        authPlatforms: List<PlatformAccountModel>,
        sourceId: String = homeSourceId,
        forceRefresh: Boolean = false,
        likedSourceId: String? = null,
        onSnapshotReady: ((RecommendBundleModel) -> Unit)? = null,
    ): List<SongModel>? {
        val validSource = if (sourceId == "aggregate" ||
            authPlatforms.any { it.enabled && it.sourceId.equals(sourceId, ignoreCase = true) }
        ) {
            sourceId
        } else {
            "aggregate"
        }
        val reqId = homeReqSeq.incrementAndGet()
        homeSourceId = validSource

        val cached = if (!forceRefresh) homeSourceCache[validSource] else null
        if (cached != null) {
            homeBundle = cached.first
            homeUserPlaylists = cached.second
            homeInitialized = true
            homeLoading = false
            homeRefreshing = false
            return null
        }

        val hasVisibleData = homeBundle.tracks.isNotEmpty() || homeBundle.playlists.isNotEmpty() || homeUserPlaylists.isNotEmpty()
        if (!hasVisibleData) homeLoading = true else homeRefreshing = true

        val filterId = if (validSource == "aggregate") null else validSource
        val targetLibs = authPlatforms.filter { pf ->
            pf.enabled && pf.loggedIn && pf.hasLibrary &&
                (validSource == "aggregate" || pf.sourceId.equals(validSource, ignoreCase = true))
        }

        val (fetchedBundle, libraries) = coroutineScope {
            val bundleDeferred = async { runCatching { bridge.fetchRecommendBundle(filterId) }.getOrDefault(RecommendBundleModel()) }
            val fetched = fetchHomeLibraries(
                sourceIds = targetLibs.map { it.sourceId },
                likedSourceId = if (bridge.remoteBridgeOnline) null else likedSourceId,
                fetchPlaylists = bridge::fetchSourcePlaylists,
            ) { source ->
                withContext(Dispatchers.IO) { bridge.pluginEngine.fetchSourceLibrary(source) }
            }
            bundleDeferred.await() to fetched
        }

        if (homeReqSeq.get() != reqId) return libraries.likedSongs
        val fetchedPlaylists = libraries.playlists
        if (fetchedBundle.tracks.isNotEmpty() || fetchedBundle.playlists.isNotEmpty() || fetchedBundle.albums.isNotEmpty() || fetchedPlaylists.isNotEmpty()) {
            homeSourceCache[validSource] = fetchedBundle to fetchedPlaylists
        }
        homeBundle = fetchedBundle
        homeUserPlaylists = fetchedPlaylists
        homeInitialized = true
        homeLoading = false
        homeRefreshing = false
        if (validSource == "aggregate") {
            onSnapshotReady?.invoke(fetchedBundle)
        }
        return libraries.likedSongs
    }

    /** 流式并发拉取新发现页热词与单曲/歌手/专辑：最快平台约 300ms 率先呈现，旧请求自动失效不闪现。 */
    suspend fun loadDiscover(
        bridge: BridgeApiClient,
        authPlatforms: List<PlatformAccountModel>,
        sourceId: String = discoverSourceId,
        topicOverride: String? = null,
        forceShuffle: Boolean = false,
    ) {
        val validSource = if (sourceId == "aggregate" ||
            authPlatforms.any { it.enabled && it.sourceId.equals(sourceId, ignoreCase = true) }
        ) {
            sourceId
        } else {
            "aggregate"
        }
        val sourceChanged = validSource != discoverSourceId
        discoverSourceId = validSource

        if (!forceShuffle && !sourceChanged && topicOverride.isNullOrBlank() &&
            discoverInitialized && (discoverSongs.isNotEmpty() || discoverArtists.isNotEmpty() || discoverAlbums.isNotEmpty())
        ) {
            return
        }

        val reqId = discoverReqSeq.incrementAndGet()
        if (forceShuffle || sourceChanged || !topicOverride.isNullOrBlank()) {
            scrollRegistry.clearPrefix("discover:shelf:")
            discoverSongs = emptyList()
            discoverArtists = emptyList()
            discoverAlbums = emptyList()
        }
        discoverLoading = true
        val keywords = if (sourceChanged || discoverHotKeywords.isEmpty() || forceShuffle) {
            val fetched = runCatching { fetchSearchHotKeywordsCached(bridge, validSource) }.getOrDefault(emptyList())
            if (fetched.isNotEmpty()) {
                fetched
            } else {
                homeBundle.tracks
                    .flatMap { listOf(it.artistText.substringBefore('/').trim(), it.title) }
                    .filter { it.isNotBlank() && it != "未知歌手" && it.length <= 14 }
                    .distinct()
                    .shuffled()
                    .take(16)
            }
        } else {
            discoverHotKeywords
        }

        if (discoverReqSeq.get() != reqId) return
        val chosenTopic = topicOverride?.trim()?.takeIf { it.isNotEmpty() } ?: run {
            val pool = keywords.filter { !it.equals(discoverTopic, ignoreCase = true) }.ifEmpty { keywords }
            pool.randomOrNull().orEmpty()
        }
        discoverHotKeywords = keywords
        discoverTopic = chosenTopic

        if (chosenTopic.isEmpty()) {
            discoverInitialized = true
            discoverLoading = false
            return
        }

        val finalBundle = bridge.aggregateSearchBundleStreaming(chosenTopic, validSource) { partial ->
            if (discoverReqSeq.get() != reqId) return@aggregateSearchBundleStreaming
            withContext(Dispatchers.Main) {
                if (discoverReqSeq.get() != reqId) return@withContext
                discoverSongs = partial.songs
                discoverArtists = partial.artists
                discoverAlbums = partial.albums
                if (partial.songs.isNotEmpty() || partial.artists.isNotEmpty() || partial.albums.isNotEmpty()) {
                    discoverLoading = false
                }
            }
        }

        if (discoverReqSeq.get() != reqId) return
        discoverSongs = finalBundle.songs
        discoverArtists = finalBundle.artists
        discoverAlbums = finalBundle.albums
        discoverInitialized = true
        discoverLoading = false
    }

    /** 搜索页无限专辑墙按需向在线插件增量发现真实音乐专辑（严剔个人歌单/UGC/重复封面，封顶 180 张）。 */
    suspend fun loadMoreSearchWallAlbums(
        bridge: BridgeApiClient,
        sourceId: String,
        hotKeywords: List<String>,
        force: Boolean = false,
    ) {
        if (searchWallLoadingMore || searchWallExtraAlbums.size >= 180) return
        val now = System.currentTimeMillis()
        if (!force && now - lastSearchWallFetchMs < 1_200L) return
        searchWallLoadingMore = true
        lastSearchWallFetchMs = now
        try {
            val seeds = (hotKeywords + SEARCH_WALL_DISCOVERY_SEEDS).distinctBy { it.lowercase() }
            if (seeds.isEmpty()) return
            val picked = seeds[searchWallSeedCursor++ % seeds.size]
            val res = runCatching { bridge.aggregateSearchBundleStreaming(picked, sourceId) {} }.getOrNull() ?: return
            val directAlbums = dev.codaomni.android.ui.components.AlbumWallFilter.filterRealAlbums(res.albums)
            val incoming = if (directAlbums.size >= 6) {
                directAlbums
            } else {
                val fromSongs = res.songs.mapNotNull {
                    dev.codaomni.android.ui.components.AlbumWallFilter.extractRealAlbumFromSong(it)
                }
                dev.codaomni.android.ui.components.AlbumWallFilter.filterRealAlbums(directAlbums + fromSongs)
            }
            if (incoming.isEmpty()) return
            val merged = dev.codaomni.android.ui.components.AlbumWallFilter
                .filterRealAlbums(searchWallExtraAlbums + incoming)
                .take(180)
            searchWallExtraAlbums = merged
        } finally {
            searchWallLoadingMore = false
        }
    }

    companion object {
        private val SEARCH_WALL_DISCOVERY_SEEDS = listOf(
            "爵士", "独立摇滚", "古典", "R&B", "灵魂乐", "民谣", "电子", "粤语", "蓝调", "原声",
            "都市流行", "后摇", "嘻哈", "氛围音乐", "英伦摇滚", "放克", "器乐", "摇滚专辑",
        )
    }
}
