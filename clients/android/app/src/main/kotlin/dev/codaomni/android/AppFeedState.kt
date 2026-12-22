// Android 全局持久化页面数据宿主：原子并发拉取主页与新发现数据，彻底消除启动跳动与切页重建刷新。

package dev.codaomni.android

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistItemModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.aggregateSearchAlbums
import dev.codaomni.shared.aggregateSearchArtists
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

@Stable
class AppFeedState {
    // 主页持久化状态（跨 Tab 切换保持滚动与数据，原子提交杜绝布局跳动）
    var homeSourceId by mutableStateOf("aggregate")
    var homeBundle by mutableStateOf(RecommendBundleModel())
    var homeUserPlaylists by mutableStateOf<List<PlaylistItemModel>>(emptyList())
    var homeLoading by mutableStateOf(true)
    var homeInitialized by mutableStateOf(false)

    // 新发现页持久化状态（1:1 对齐 Windows 新发现：热词、平台筛选、单曲/歌手/专辑）
    var discoverSourceId by mutableStateOf("aggregate")
    var discoverTopic by mutableStateOf("")
    var discoverHotKeywords by mutableStateOf<List<String>>(emptyList())
    var discoverSongs by mutableStateOf<List<SongModel>>(emptyList())
    var discoverArtists by mutableStateOf<List<ArtistItemModel>>(emptyList())
    var discoverAlbums by mutableStateOf<List<AlbumItemModel>>(emptyList())
    var discoverLoading by mutableStateOf(false)
    var discoverInitialized by mutableStateOf(false)

    private val homeMutex = Mutex()
    private val discoverMutex = Mutex()

    /** 原子并发拉取主页推荐与已登录平台云端歌单，单帧同步提交杜绝「我的歌单」后插导致页面跳动。 */
    suspend fun loadHomeAtomically(
        bridge: BridgeApiClient,
        authPlatforms: List<PlatformAccountModel>,
        sourceId: String = homeSourceId,
    ) = homeMutex.withLock {
        val validSource = if (sourceId == "aggregate" ||
            authPlatforms.any { it.enabled && it.sourceId.equals(sourceId, ignoreCase = true) }
        ) {
            sourceId
        } else {
            "aggregate"
        }
        homeSourceId = validSource
        if (!homeInitialized) homeLoading = true

        val filterId = if (validSource == "aggregate") null else validSource
        val targetLibs = authPlatforms.filter { pf ->
            pf.enabled && pf.loggedIn && pf.hasLibrary &&
                (validSource == "aggregate" || pf.sourceId.equals(validSource, ignoreCase = true))
        }

        val (fetchedBundle, fetchedPlaylists) = coroutineScope {
            val bundleDeferred = async { runCatching { bridge.fetchRecommendBundle(filterId) }.getOrDefault(RecommendBundleModel()) }
            val plDeferred = targetLibs.map { pf ->
                async { runCatching { bridge.fetchSourcePlaylists(pf.sourceId) }.getOrDefault(emptyList()) }
            }
            bundleDeferred.await() to plDeferred.awaitAll().flatten()
        }

        // 单帧原子赋值，保证平台条、我的歌单与推荐歌单同步出现
        homeBundle = fetchedBundle
        homeUserPlaylists = fetchedPlaylists
        homeInitialized = true
        homeLoading = false
    }

    /** 并发拉取新发现页热词与当前探索主题的单曲/歌手/专辑（支持手动点热词与换一批）。 */
    suspend fun loadDiscover(
        bridge: BridgeApiClient,
        authPlatforms: List<PlatformAccountModel>,
        sourceId: String = discoverSourceId,
        topicOverride: String? = null,
        forceShuffle: Boolean = false,
    ) = discoverMutex.withLock {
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
            return@withLock
        }

        discoverLoading = true
        val keywords = if (sourceChanged || discoverHotKeywords.isEmpty() || forceShuffle) {
            val fetched = runCatching { bridge.fetchHotSearchKeywords(validSource) }.getOrDefault(emptyList())
            if (fetched.isNotEmpty()) {
                fetched
            } else {
                // 无热搜接口时回退当前主页曲目提取的随机探索词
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

        val chosenTopic = topicOverride?.trim()?.takeIf { it.isNotEmpty() } ?: run {
            val pool = keywords.filter { !it.equals(discoverTopic, ignoreCase = true) }.ifEmpty { keywords }
            pool.randomOrNull().orEmpty()
        }

        if (chosenTopic.isEmpty()) {
            discoverHotKeywords = keywords
            discoverTopic = ""
            discoverSongs = emptyList()
            discoverArtists = emptyList()
            discoverAlbums = emptyList()
            discoverInitialized = true
            discoverLoading = false
            return@withLock
        }

        val (songs, artists, albums) = coroutineScope {
            val sDef = async { runCatching { bridge.aggregateSearchSongs(chosenTopic, validSource) }.getOrDefault(emptyList()) }
            val arDef = async { runCatching { bridge.aggregateSearchArtists(chosenTopic, validSource) }.getOrDefault(emptyList()) }
            val alDef = async { runCatching { bridge.aggregateSearchAlbums(chosenTopic, validSource) }.getOrDefault(emptyList()) }
            val rawSongs = sDef.await()
            val rawArtists = arDef.await()
            val rawAlbums = alDef.await()
            Triple(
                if (topicOverride == null) rawSongs.shuffled() else rawSongs,
                if (topicOverride == null) rawArtists.shuffled() else rawArtists,
                if (topicOverride == null) rawAlbums.shuffled() else rawAlbums,
            )
        }

        discoverHotKeywords = keywords
        discoverTopic = chosenTopic
        discoverSongs = songs
        discoverArtists = artists
        discoverAlbums = albums
        discoverInitialized = true
        discoverLoading = false
    }
}
