// 管理 Android 页面数据、详情返回栈和跨页面滚动位置。

package dev.codaomni.android

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.android.ui.components.AlbumWallFilter
import dev.codaomni.android.ui.components.AlbumWallPosition
import dev.codaomni.android.ui.components.ScrollPositionRegistry
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistItemModel
import dev.codaomni.shared.BootstrapCatalogModel
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.PluginForceUpdateItemModel
import dev.codaomni.shared.PluginForceUpdateStatusModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.RecommendationShelf
import dev.codaomni.shared.SearchBundleResult
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.aggregateSearchBundleStreaming
import dev.codaomni.shared.fetchBootstrap
import dev.codaomni.shared.fetchPluginUpdateStatus
import dev.codaomni.shared.PackageProgress
import dev.codaomni.shared.PluginRepoEntryModel
import dev.codaomni.shared.downloadPackages
import dev.codaomni.shared.triggerForcePluginUpdate
import dev.codaomni.shared.DiagnosticEvent
import dev.codaomni.shared.LocalDiagnostics
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import dev.codaomni.shared.recommendations
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flow

@Stable
class AppFeedState(private val store: AndroidLocalStore) {
    internal val library = AccountLibraryState(store.loadLocalLikes(), store.loadLegacyLikes(), store::saveLocalLikes).apply {
        select(dev.codaomni.shared.LikeSort.entries.firstOrNull { it.name == store.getString("likes_sort") }
            ?: dev.codaomni.shared.LikeSort.NEWEST)
        saveSort = { store.putString("likes_sort", it.name) }
    }
    var accountRevision by mutableStateOf(0L)
        private set

    fun clearAccountCaches() {
        accountRevision++
        discoverReqSeq.incrementAndGet()
        discoverInitialized = false
        discoverLoading = false
        discoverTopic = ""
        discoverHotKeywords = emptyList()
        discoverSongs = emptyList()
        discoverArtists = emptyList()
        discoverAlbums = emptyList()
        details.clear()
        cachedSearch = emptyList()
        hotKeywordsCache.clear()
        home.clear()
        wallPositions.clear()
        searchWallExtraAlbums = emptyList()
        store.remove("home_bundle_snapshot_v1")
    }

    // 全应用横/纵向滚动位置持久化注册表
    val scrollRegistry = ScrollPositionRegistry()

    // 主页持久化状态（跨 Tab 切换保持滚动与数据，支持按源缓存瞬切与冷启动快照瞬显）
    internal val home = HomeRecommendations()
    val homeSourceId get() = home.source
    val homeBundle get() = home.bundle
    val homeUserPlaylists: List<PlaylistItemModel>
        get() = library.playlists.filter { homeSourceId == "aggregate" || it.sourceId.equals(homeSourceId, true) }
    val homeLoading get() = home.loading
    val homeRefreshing get() = home.refreshing

    // 社区扩展目录持久化状态（进入「我的」首帧即显零空白）
    var hubCatalog by mutableStateOf(BootstrapCatalogModel(false))
    var hubCatalogInitialized by mutableStateOf(false)
    internal val checks = CatalogSchedule()
    var hubBusy by mutableStateOf<String?>(null)
    var download by mutableStateOf<PackageProgress?>(null)
    var forceUpdateStatus by mutableStateOf<PluginForceUpdateStatusModel?>(null)
    private val localForceUpdateInFlight = HashSet<String>()
    private var lastForceUpdateRev = 0L
    var catalogRevision = 0

    suspend fun installPackages(bridge: BridgeApiClient, entries: List<PluginRepoEntryModel>): PackageProgress? {
        if (entries.isEmpty() || hubBusy != null) return null
        hubBusy = entries.singleOrNull()?.id ?: "__all__"
        catalogRevision++
        return try {
            val result = bridge.downloadPackages(entries) { download = it }
            loadCatalog(bridge)
            result
        } finally {
            hubBusy = null
        }
    }

    suspend fun loadCatalog(bridge: BridgeApiClient, refresh: Boolean = false): BootstrapCatalogModel {
        val revision = ++catalogRevision
        val model = bridge.fetchBootstrap(refresh)
        if (revision == catalogRevision) {
            hubCatalog = model
            hubCatalogInitialized = true
            model.pluginUpdateStatus?.let { forceUpdateStatus = it }
            if (refresh) checks.checked(android.os.SystemClock.elapsedRealtime())
        }
        return model
    }

    /** 发现目录中已安装插件存在更高版本或强制更新要求时，自动执行去重升级并同步状态提示。 */
    suspend fun enforceCatalogUpdates(
        bridge: BridgeApiClient,
        model: BootstrapCatalogModel,
        onUpdated: suspend () -> Unit,
    ) {
        if (model.stale) return
        if (bridge.remoteBridgeOnline) {
            var status = model.pluginUpdateStatus
            val hasPending = model.items.any { it.installed && (it.forceUpdate || it.updateAvailable || it.belowMinVersion) }
            if (status == null && hasPending) {
                forceUpdateStatus = PluginForceUpdateStatusModel("updating", true, 0L, "正在更新必要插件…")
                status = bridge.triggerForcePluginUpdate()
            }
            if (status != null) {
                forceUpdateStatus = status
                var current: PluginForceUpdateStatusModel = status
                while (current.state == "updating" || current.state == "checking") {
                    kotlinx.coroutines.delay(1_200L)
                    current = bridge.fetchPluginUpdateStatus() ?: break
                    forceUpdateStatus = current
                }
                if (current.state == "up_to_date" && current.updatedIds.isNotEmpty() && current.revision > lastForceUpdateRev) {
                    lastForceUpdateRev = current.revision
                    onUpdated()
                }
            }
            return
        }
        val candidates = model.items.filter {
            it.installed && (it.forceUpdate || it.updateAvailable || it.belowMinVersion) && it.id !in localForceUpdateInFlight
        }
        if (candidates.isEmpty()) return
        candidates.forEach { localForceUpdateInFlight.add(it.id) }
        val names = candidates.take(2).joinToString("、") { it.name }
        forceUpdateStatus = PluginForceUpdateStatusModel(
            state = "updating",
            blocking = true,
            revision = ++lastForceUpdateRev,
            message = "正在更新必要插件：$names…",
        )
        try {
            val res = installPackages(bridge, candidates)
            if (res == null) {
                forceUpdateStatus = PluginForceUpdateStatusModel(
                    state = "failed",
                    blocking = true,
                    revision = ++lastForceUpdateRev,
                    message = "插件更新暂被占用，请重试",
                    failedCount = candidates.size,
                )
            } else {
                val realFailures = res.failures.filterNot { res.failureErrors[it.id]?.contains("被卸载") == true }
                if (realFailures.isNotEmpty()) {
                    val failNames = realFailures.take(2).joinToString("、") { it.name }
                    val firstErr = realFailures.firstOrNull()?.let { res.failureErrors[it.id] }.orEmpty()
                    val failItems = realFailures.map { entry ->
                        PluginForceUpdateItemModel(
                            id = entry.id,
                            name = entry.name,
                            currentVersion = entry.installedVersion,
                            targetVersion = entry.version,
                            minVersion = entry.minVersion,
                            required = entry.required,
                            forceUpdate = entry.forceUpdate,
                            status = "failed",
                            error = res.failureErrors[entry.id] ?: "下载或校验失败",
                            attempts = 1,
                        )
                    }
                    forceUpdateStatus = PluginForceUpdateStatusModel(
                        state = "failed",
                        blocking = true,
                        revision = ++lastForceUpdateRev,
                        message = if (firstErr.isNotBlank()) "插件更新失败（$failNames）：$firstErr" else "插件更新失败（$failNames），请重试",
                        failedCount = realFailures.size,
                        items = failItems,
                    )
                } else {
                    forceUpdateStatus = PluginForceUpdateStatusModel(
                        state = "up_to_date",
                        blocking = false,
                        revision = ++lastForceUpdateRev,
                        message = if (res.completed > 0) "已自动更新 ${res.completed} 个插件至最新版本" else "",
                        updatedIds = candidates.filter { c -> res.failures.none { it.id == c.id } }.map { it.id },
                    )
                    if (res.completed > 0) onUpdated()
                }
            }
        } finally {
            candidates.forEach { localForceUpdateInFlight.remove(it.id) }
        }
    }

    suspend fun retryForceUpdate(bridge: BridgeApiClient, onUpdated: suspend () -> Unit) {
        val model = loadCatalog(bridge, refresh = true)
        if (bridge.remoteBridgeOnline) {
            forceUpdateStatus = PluginForceUpdateStatusModel("updating", true, 0L, "正在更新必要插件…")
            val next = bridge.triggerForcePluginUpdate()
            if (next != null) {
                forceUpdateStatus = next
                if (next.state != "failed") onUpdated()
            } else {
                forceUpdateStatus = PluginForceUpdateStatusModel("failed", true, ++lastForceUpdateRev, "插件更新失败，请重试", 1)
            }
            return
        }
        enforceCatalogUpdates(bridge, model, onUpdated)
    }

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
    private val wallPositions = mutableMapOf<String, AlbumWallPosition>()
    fun wallPosition(id: String) = wallPositions.getOrPut(id) { AlbumWallPosition() }
    fun shuffleWall() {
        wallPositions.clear()
        searchWallSeed++
    }

    var searchWallExtraAlbums by mutableStateOf<List<AlbumItemModel>>(emptyList())
    var searchWallSeed by mutableStateOf(0)
    private val wallRequests = androidx.compose.runtime.mutableStateMapOf<String, Boolean>()
    fun wallLoading(id: String) = wallRequests[id] == true
    private var searchWallSeedCursor = 0
    private var lastSearchWallFetchMs = 0L

    internal val details = DetailNavigation()
    private val hotKeywordsCache = HashMap<String, List<String>>()

    var primarySearchSource by mutableStateOf(store.getString("search_primary").orEmpty())
        private set
    var history by mutableStateOf(store.getString("search_history").orEmpty().lines().filter { it.isNotBlank() })
        private set
    var cachedSearch by mutableStateOf(emptyList<String>())
        private set

    fun setSearchPriority(id: String) {
        primarySearchSource = if (primarySearchSource == id) "" else id
        store.putString("search_primary", primarySearchSource)
    }

    fun recordSearch(query: String) {
        history = (listOf(query) + history).distinctBy { it.lowercase() }.take(40)
        store.putString("search_history", history.joinToString("\n"))
    }

    fun cacheSearch(batch: SearchBundleResult) {
        cachedSearch = (batch.artists.map { it.name } + batch.albums.map { it.name } +
            batch.songs.flatMap { listOf(it.title, it.artistText, it.albumName) } + cachedSearch)
            .distinctBy { it.lowercase() }.take(500)
    }

    private val discoverReqSeq = AtomicLong(0L)

    fun getCachedHotKeywords(sourceId: String): List<String>? =
        hotKeywordsCache[sourceId] ?: store.getString("hot:$sourceId")?.lines()

    suspend fun fetchSearchHotKeywordsCached(bridge: BridgeApiClient, sourceId: String): List<String> {
        if (sourceId == "library") return emptyList()
        hotKeywordsCache[sourceId]?.takeIf { it.isNotEmpty() }?.let { return it }
        val loaded = runCatching { bridge.fetchHotSearchKeywords(sourceId) }.getOrDefault(emptyList())
        if (loaded.isNotEmpty()) {
            hotKeywordsCache[sourceId] = loaded
            store.putString("hot:$sourceId", loaded.joinToString("\n"))
        }
        return loaded.ifEmpty { getCachedHotKeywords(sourceId).orEmpty() }
    }

    /** 首页切换只刷新推荐，账号资料库按登录会话独立同步。 */
    suspend fun loadHome(
        bridge: BridgeApiClient,
        authPlatforms: List<PlatformAccountModel>,
        sourceId: String = homeSourceId,
        forceRefresh: Boolean = false,
    ) {
        val enabled = authPlatforms.filter { it.enabled }
        if (!bridge.remoteBridgeOnline && enabled.any { it.authorizationBridgeUrl != null }) {
            home.unavailable()
            return
        }
        val sources = enabled.map { it.sourceId }.distinct()
        val scope = snapshotScope(if (bridge.remoteBridgeOnline) bridge.baseUrl else "", enabled)
        if (scope != null && home.loading) store.loadHomeSnapshot(scope)?.let(home::seed)
        home.load(sourceId, sources, forceRefresh, { bundle ->
            if (scope != null) store.saveHomeSnapshot(scope, bundle)
        }) { requested ->
            val ids = enabled.filter { it.hasRecommendations && it.sourceId in requested }.map { it.sourceId }
            flow {
                (requested - ids.toSet()).forEach { emit(RecommendationShelf(it, RecommendBundleModel())) }
                emitAll(bridge.recommendations(ids))
            }
        }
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
        if (sourceChanged || (!topicOverride.isNullOrBlank() && topicOverride != discoverTopic)) {
            scrollRegistry.clearPrefix("discover:shelf:")
            discoverSongs = emptyList()
            discoverArtists = emptyList()
            discoverAlbums = emptyList()
        }
        discoverLoading = true
        try {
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
                return
            }

            val finalBundle = bridge.aggregateSearchBundleStreaming(chosenTopic, validSource) { partial ->
                if (discoverReqSeq.get() != reqId) return@aggregateSearchBundleStreaming
                withContext(Dispatchers.Main) {
                    if (discoverReqSeq.get() != reqId) return@withContext
                    if (partial.hasContent) {
                        discoverSongs = partial.songs
                        discoverArtists = partial.artists
                        discoverAlbums = partial.albums
                    }
                }
            }

            if (discoverReqSeq.get() != reqId) return
            if (!finalBundle.hasContent) return
            discoverSongs = finalBundle.songs
            discoverArtists = finalBundle.artists
            discoverAlbums = finalBundle.albums
            discoverInitialized = true
        } catch (cancel: CancellationException) {
            throw cancel
        } catch (_: Exception) {
            LocalDiagnostics.record(DiagnosticEvent.REQUEST_ERROR, bridge.remoteBridgeOnline)
        } finally {
            if (discoverReqSeq.get() == reqId) discoverLoading = false
        }
    }

    /** 搜索页无限专辑墙按需向在线插件增量发现真实音乐专辑（严剔个人歌单/UGC/重复封面，封顶 180 张）。 */
    suspend fun loadMoreSearchWallAlbums(
        bridge: BridgeApiClient,
        sourceId: String,
        hotKeywords: List<String>,
        force: Boolean = false,
    ) {
        if (sourceId == "library" || sourceId in wallRequests || searchWallExtraAlbums.size >= 180) return
        val now = System.currentTimeMillis()
        if (!force && now - lastSearchWallFetchMs < 1_200L) return
        wallRequests[sourceId] = true
        lastSearchWallFetchMs = now
        try {
            val seeds = (hotKeywords + SEARCH_WALL_DISCOVERY_SEEDS).distinctBy { it.lowercase() }
            if (seeds.isEmpty()) return
            val picked = seeds[searchWallSeedCursor++ % seeds.size]
            LocalDiagnostics.record(DiagnosticEvent.WALL_PAGE, bridge.remoteBridgeOnline, cursor = searchWallSeedCursor)
            val revision = accountRevision
            bridge.aggregateSearchBundleStreaming(picked, sourceId) { res ->
                withContext(Dispatchers.Main) {
                    if (revision == accountRevision) appendWallAlbums(res)
                }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            LocalDiagnostics.record(DiagnosticEvent.REQUEST_ERROR, bridge.remoteBridgeOnline)
        } finally {
            wallRequests.remove(sourceId)
        }
    }

    private fun appendWallAlbums(res: SearchBundleResult) {
        val directAlbums = AlbumWallFilter.filterRealAlbums(res.albums)
        val incoming = if (directAlbums.size >= 6) {
            directAlbums
        } else {
            val fromSongs = res.songs.mapNotNull {
                AlbumWallFilter.extractRealAlbumFromSong(it)
            }
            AlbumWallFilter.filterRealAlbums(directAlbums + fromSongs)
        }
        if (incoming.isEmpty()) return
        val merged = AlbumWallFilter
            .filterRealAlbums(searchWallExtraAlbums + incoming)
            .take(180)
        searchWallExtraAlbums = merged
    }

    companion object {
        private val SEARCH_WALL_DISCOVERY_SEEDS = listOf(
            "爵士", "独立摇滚", "古典", "R&B", "灵魂乐", "民谣", "电子", "粤语", "蓝调", "原声",
            "都市流行", "后摇", "嘻哈", "氛围音乐", "英伦摇滚", "放克", "器乐", "摇滚专辑",
        )
    }
}
