// 个人中心展示账号、音乐资产与歌单，二级子页与系统设置由主界面宿主统一承载。

package dev.codaomni.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.LocalActions
import dev.codaomni.android.PlaylistStore
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlaylistGroupSection
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PlatformPreferences
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.fetchAccountLibrary
import dev.codaomni.shared.groupUserPlaylistsByPlatform
import dev.codaomni.shared.logoutAuth
import dev.codaomni.shared.togglePlatform
import dev.codaomni.shared.uninstallPlugin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch

class ProfileDeckHostCallbacks(
    val preferences: PlatformPreferences,
    val busyPluginId: String?,
    val messages: Map<String, String>,
    val onMove: (String, Int) -> Unit,
    val onToggle: (PlatformAccountModel) -> Unit,
    val loginContent: @Composable (PlatformAccountModel, () -> Unit) -> Unit,
    val onSync: (PlatformAccountModel) -> Unit,
    val onLogout: (PlatformAccountModel) -> Unit,
    val onUninstall: (String, String) -> Unit,
)

@Composable
fun rememberProfileDeckCallbacks(
    bridge: BridgeApiClient,
    feedState: AppFeedState,
    platforms: List<PlatformAccountModel>,
    isLight: Boolean,
    scope: CoroutineScope,
    onRefresh: (changedSource: String?, resetAccounts: Boolean) -> Unit,
    onOrderChanged: () -> Unit,
    onStatusMessage: (String) -> Unit,
): ProfileDeckHostCallbacks {
    val library = feedState.library
    return ProfileDeckHostCallbacks(
        preferences = bridge.pluginEngine.preferences,
        busyPluginId = feedState.hubBusy,
        messages = library.messages,
        onMove = { id, index ->
            bridge.pluginEngine.preferences.move(platforms.map { it.sourceId }, id, index)
            onOrderChanged()
        },
        onToggle = { pf ->
            scope.launch {
                if (bridge.togglePlatform(pf.sourceId, !pf.enabled)) onRefresh(pf.sourceId, false)
                else onStatusMessage("切换失败，请重试")
            }
        },
        loginContent = { target, close ->
            PlatformAuthContent(bridge, target, isLight) { nick ->
                close()
                onStatusMessage("已登录「${target.name}」（$nick）")
                onRefresh(target.sourceId, false)
            }
        },
        onSync = { pf ->
            if (!library.syncing) scope.launch {
                val ticket = library.beginSync()
                library.sync(ticket, platforms, pf.sourceId, load = bridge::fetchAccountLibrary)
                if (library.isCurrent(ticket)) onStatusMessage(library.messages[pf.sourceId] ?: "资料库同步失败")
            }
        },
        onLogout = { pf ->
            scope.launch {
                feedState.hubBusy = pf.pluginId
                if (bridge.logoutAuth(pf.sourceId)) {
                    onRefresh(pf.sourceId, false)
                    onStatusMessage("已退出「${pf.name}」账号")
                } else {
                    onStatusMessage("退出失败，请重试")
                }
                feedState.hubBusy = null
            }
        },
        onUninstall = { pluginId, name ->
            scope.launch {
                feedState.hubBusy = pluginId
                if (bridge.uninstallPlugin(pluginId)) {
                    onRefresh(null, true)
                    feedState.loadCatalog(bridge)
                    onStatusMessage("已卸载「$name」")
                }
                feedState.hubBusy = null
            }
        },
    )
}

@Composable
fun PlatformsScreen(
    feedState: AppFeedState,
    initialPlatforms: List<PlatformAccountModel>,
    listState: LazyListState,
    onOpenSubpage: (ProfileSubpage) -> Unit,
    localTracks: List<SongModel>,
    recentTracks: List<SongModel>,
    activePlaylistKey: String?,
    isPlaying: Boolean,
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    isLight: Boolean,
    onRefreshAll: () -> Unit,
    deckCallbacks: ProfileDeckHostCallbacks? = null,
) {
    val twoColumns = useTwoColumns()
    val spec = LiquidGlassSpec.of(isLight)
    val platforms = initialPlatforms
    val library = feedState.library
    val listing = library.listing
    var selectedGroupKey by rememberSaveable { mutableStateOf("all") }
    var profileDeckExpanded by rememberSaveable { mutableStateOf(false) }
    var profileDeckReordering by rememberSaveable { mutableStateOf(false) }
    val userPlaylists = library.playlists
    val playlistGroups = remember(userPlaylists) { groupUserPlaylistsByPlatform(userPlaylists) }
    val loggedInPlatforms = remember(platforms) { platforms.filter { it.enabled && it.loggedIn } }
    val installedDeckSources = remember(platforms) { installedSources(platforms, emptyList()) }
    val fallbackPrefs = remember { BridgeApiClient().pluginEngine.preferences }
    val scope = rememberCoroutineScope()
    val focusManager = LocalFocusManager.current
    val motion = LocalMotion.current
    val deckAnchorFocusRequester = remember { FocusRequester() }

    LaunchedEffect(profileDeckExpanded) {
        if (!profileDeckExpanded) profileDeckReordering = false
    }

    LaunchedEffect(playlistGroups) {
        if (selectedGroupKey != "all" && playlistGroups.none { it.key == selectedGroupKey }) selectedGroupKey = "all"
    }

    val visiblePlaylists = remember(userPlaylists, playlistGroups, selectedGroupKey) {
        if (selectedGroupKey == "all") userPlaylists
        else playlistGroups.firstOrNull { it.key == selectedGroupKey }?.playlists ?: userPlaylists
    }
    SyncLiquidGlassScroll(listState)
    val scrollPadding = rememberPageScrollPadding()

    val identity: @Composable () -> Unit = {
        if (installedDeckSources.isEmpty()) {
            ProfileIdentityStrip(
                loggedInAccount = loggedInAccount,
                loggedInPlatforms = loggedInPlatforms,
                headerAvatarBmp = headerAvatarBmp,
                playlistCount = userPlaylists.size,
                installedPlatformCount = platforms.size,
                wide = twoColumns,
                spec = spec,
                onOpenPlatformManager = { onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
            )
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(deckAnchorFocusRequester)
                        .focusable(),
                ) {
                    SourceDeckHeading(
                        title = "账号管理",
                        sourceCount = installedDeckSources.size,
                        expanded = profileDeckExpanded,
                        spec = spec,
                        onToggle = { profileDeckExpanded = !profileDeckExpanded },
                        reordering = profileDeckReordering,
                        onToggleReordering = { profileDeckReordering = !profileDeckReordering },
                        horizontalInset = false,
                        showSourceCount = false,
                        trailingAction = {
                            Row(
                                modifier = Modifier
                                    .sizeIn(minWidth = 48.dp, minHeight = 36.dp)
                                    .semantics { contentDescription = "管理音乐平台与账号" }
                                    .iosTactileClickable(role = Role.Button) {
                                        onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER)
                                    }
                                    .padding(horizontal = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(3.dp),
                            ) {
                                Text("管理", color = spec.indexMuted, fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                CodaSfIcon(CodaSfGlyph.ChevronRight, spec.indexMuted, 11.dp)
                            }
                        },
                    )
                }
                SourceAccountDeck(
                    sources = installedDeckSources,
                    expanded = profileDeckExpanded,
                    onExpandedChange = { profileDeckExpanded = it },
                    reordering = profileDeckReordering,
                    list = listState,
                    preferences = deckCallbacks?.preferences ?: fallbackPrefs,
                    spec = spec,
                    messages = deckCallbacks?.messages ?: emptyMap(),
                    progress = feedState.download,
                    busyId = deckCallbacks?.busyPluginId,
                    onMove = deckCallbacks?.onMove ?: { _, _ -> onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                    onToggle = deckCallbacks?.onToggle ?: { onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                    onDownload = { onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                    loginContent = deckCallbacks?.loginContent ?: { _, close ->
                        close()
                        onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER)
                    },
                    onSync = deckCallbacks?.onSync ?: { onRefreshAll() },
                    onLogout = deckCallbacks?.onLogout ?: { onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                    onUninstall = deckCallbacks?.onUninstall ?: { _, _ -> onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
                    listItemKey = "profile-identity-strip",
                )
                if (installedDeckSources.size > 1 && profileDeckExpanded && !profileDeckReordering) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 34.dp)
                            .semantics { contentDescription = "收起账号管理" }
                            .iosTactileClickable(
                                pressedScale = 0.98f,
                                role = Role.Button,
                                onClickLabel = "收起账号管理",
                                onClick = {
                                    focusManager.clearFocus()
                                    profileDeckExpanded = false
                                    scope.launch {
                                        if (listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0) {
                                            if (motion) listState.animateScrollToItem(0, 0)
                                            else listState.scrollToItem(0, 0)
                                        }
                                        runCatching { deckAnchorFocusRequester.requestFocus() }
                                    }
                                },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        SourceDeckCollapsePill(
                            spec = spec,
                            horizontalPadding = 10.dp,
                            verticalPadding = 3.5.dp,
                        )
                    }
                }
            }
        }
    }
    val assets: @Composable () -> Unit = {
        ProfileQuickAssetStrip(
            likedCount = when {
                library.syncing -> "…"
                library.failed && listing.total == 0 -> "--"
                else -> "${listing.total}"
            },
            recentCount = recentTracks.size,
            localCount = localTracks.size,
            spec = spec,
            onOpenLiked = { onOpenSubpage(ProfileSubpage.LIKED) },
            onOpenRecent = { onOpenSubpage(ProfileSubpage.RECENT) },
            onOpenLocal = { onOpenSubpage(ProfileSubpage.LOCAL) },
        )
    }
    val store = LocalActions.current?.store
    val columns = if (twoColumns) 2 else 1
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = scrollPadding,
    ) {
        item(key = "profile-identity-strip") {
            if (twoColumns) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    Box(Modifier.weight(1f)) { identity() }
                    Box(Modifier.weight(1f)) { assets() }
                }
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    identity()
                    assets()
                }
            }
        }
        if (store != null) item(key = "local-playlists") { PersonalShelf(store, spec) }
        item(key = "profile-playlists-header") {
            Column(Modifier.padding(top = 10.dp, bottom = 6.dp)) {
                LibraryHeading("我的歌单", visiblePlaylists.size, spec) {
                    Row(Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                        .semantics { contentDescription = "刷新歌单" }
                        .iosTactileClickable(enabled = !library.syncing, role = Role.Button, onClick = onRefreshAll),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        CodaSfIcon(CodaSfGlyph.Refresh, spec.platformAccent, 16.dp)
                        Text(if (library.syncing) "同步中" else "刷新", color = spec.platformAccent, fontSize = 14.sp)
                    }
                }
                if (playlistGroups.isNotEmpty()) LibraryFilters(playlistGroups, selectedGroupKey, spec) {
                    selectedGroupKey = it
                }
            }
        }

        if (library.syncing || library.failed) {
            item(key = "profile-library-sync") { LibrarySyncStatus(library.syncing, spec) }
        }
        if (visiblePlaylists.isEmpty() && !library.syncing && !library.failed && loggedInPlatforms.any { it.hasLibrary }) {
            item(key = "profile-playlists-zero") {
                Text("暂无已同步的云端歌单，可点击刷新重试", color = spec.secondaryInk, fontSize = 12.5.sp, modifier = Modifier.padding(vertical = 12.dp))
            }
        }
        if (visiblePlaylists.isEmpty() && !library.syncing && loggedInPlatforms.none { it.hasLibrary }) {
            item(key = "profile-playlists-empty") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(IosSquircleShape(IndexRadii.GroupCard))
                        .background(spec.groupPaper)
                        .iosTactileClickable { onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) }
                        .padding(horizontal = 16.dp, vertical = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("同步你的云端歌单", color = spec.foregroundInk, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold)
                        Text("登录音乐平台账号后自动展示", color = spec.secondaryInk, fontSize = 12.sp)
                    }
                    Spacer(modifier = Modifier.width(12.dp))
                    Box(
                        modifier = Modifier
                            .padding(horizontal = 4.dp, vertical = 7.dp),
                    ) {
                        Text("去登录", color = spec.platformAccent, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false)
                    }
                }
            }
        } else {
            adaptiveRows(visiblePlaylists, twoColumns, key = { _, pl -> "prof-pl-${pl.playlistKey}" }) { idx, pl ->
                ProfilePlaylistListRow(
                    playlist = pl,
                    isActive = activePlaylistKey == pl.playlistKey,
                    isPlaying = isPlaying,
                    isLight = isLight,
                    spec = spec,
                    onOpen = { feedState.details.playlist(pl) },
                    onPlay = { feedState.details.play(pl.target()) },
                    first = idx < columns,
                    last = idx + columns >= visiblePlaylists.size,
                )
            }
        }
    }
}

@Composable
internal fun LibraryFilters(groups: List<PlaylistGroupSection>, selected: String, spec: LiquidGlassSpec,
    select: (String) -> Unit) {
    val multi = remember(groups) { groups.map { it.sourceId }.distinct().size > 1 }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val tight = maxWidth / (groups.size + 1) < 84.dp * LocalDensity.current.fontScale
        val labels = remember(groups, tight) {
            listOf("全部") + groups.map {
                when {
                    multi -> it.chipLabel(true)
                    tight && it.groupName == "创建的歌单" -> "创建"
                    tight && it.groupName == "收藏的歌单" -> "收藏"
                    else -> it.groupName
                }
            }
        }
        IndexSegments(labels, groups.indexOfFirst { it.key == selected } + 1, spec, Modifier.fillMaxWidth()) {
            select(groups.getOrNull(it - 1)?.key ?: "all")
        }
    }
}

@Composable
private fun LibraryHeading(title: String, count: Int?, spec: LiquidGlassSpec,
    actions: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = 2.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, Modifier.semantics { heading() }, fontWeight = FontWeight.Bold, fontSize = 21.sp,
            letterSpacing = (-0.4).sp, color = spec.foregroundInk)
        if (count != null) Text("$count", color = spec.subtitleInk, fontSize = 13.5.sp, fontFamily = FontFamily.Monospace)
        Spacer(Modifier.weight(1f))
        actions()
    }
}

@Composable
private fun PersonalShelf(store: PlaylistStore, spec: LiquidGlassSpec) {
    val lists = store.lists
    val large = LocalDensity.current.fontScale > 1.2f
    val cardInset = 8.dp
    val coverRadius = concentricRadius(IndexRadii.MediumCard, cardInset)
    Column(Modifier.padding(top = 12.dp)) {
        LibraryHeading("自建歌单", lists.size.takeIf { store.ready }, spec) {
            if (store.ready && !large) {
                Row(
                    Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                        .iosTactileClickable(role = Role.Button) { store.creating = true }
                        .padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    CodaSfIcon(CodaSfGlyph.Plus, spec.platformAccent, 13.dp)
                    Text("新建", color = spec.platformAccent, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                }
            }
            Row(
                Modifier.sizeIn(minWidth = 48.dp, minHeight = 48.dp)
                    .iosTactileClickable(enabled = store.ready || store.corrupted, role = Role.Button) { store.openManager() }
                    .padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                Text("更多", color = spec.indexMuted, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                CodaSfIcon(CodaSfGlyph.ChevronRight, spec.indexMuted, 11.dp)
            }
        }
        if (lists.isEmpty()) {
            val label = when {
                store.corrupted -> "本地歌单损坏，点击备份原件并恢复"
                store.ready -> "新建或导入歌单"
                else -> "正在读取歌单…"
            }
            Row(Modifier.fillMaxWidth().clip(IosSquircleShape(IndexRadii.MediumCard)).background(spec.groupPaper)
                .iosTactileClickable(enabled = store.ready || store.corrupted) { store.openManager() }
                .heightIn(min = 56.dp).padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(label, Modifier.weight(1f), color = if (store.corrupted) spec.platformAccent else spec.indexMuted)
                if (store.ready || store.corrupted) CodaSfIcon(CodaSfGlyph.ChevronRight, spec.indexMuted, 13.dp)
            }
        } else {
            LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                items(lists, key = { it.id }, contentType = { "personal-list" }) { list ->
                    Row(Modifier.width(if (large) 226.dp else 172.dp)
                        .iosTactileClickable(pressedScale = .97f, role = Role.Button) {
                            store.openPlaylist(list.id)
                        }.clip(IosSquircleShape(IndexRadii.MediumCard)).background(spec.groupPaper)
                        .padding(start = cardInset, top = cardInset, bottom = cardInset, end = 14.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
                        PlaylistSquareCover(list.coverImage, 48.dp, coverRadius, list.songs.firstOrNull()?.coverUrl)
                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(list.title, fontSize = 15.5.sp, color = spec.foregroundInk, fontWeight = FontWeight.SemiBold,
                                maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text("${list.songs.size} 首", color = spec.subtitleInk,
                                style = TextStyle(fontFeatureSettings = "tnum"), fontSize = 13.sp)
                        }
                    }
                }
            }
        }
    }
}
