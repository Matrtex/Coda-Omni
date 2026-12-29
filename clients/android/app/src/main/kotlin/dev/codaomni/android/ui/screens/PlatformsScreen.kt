// 个人中心展示账号、音乐资产与歌单，二级子页与系统设置由主界面宿主统一承载。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.platformAccent
import dev.codaomni.android.ui.components.compactGlass
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AppFeedState
import dev.codaomni.android.target
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.PlaylistGroupFilterBar
import dev.codaomni.android.ui.components.ProfileIdentityStrip
import dev.codaomni.android.ui.components.HomeLayoutComparison
import dev.codaomni.android.ui.components.HomeMenuComparison
import dev.codaomni.android.ui.components.ProfileLibraryEntries
import dev.codaomni.android.ui.components.ProfileManagementEntries
import dev.codaomni.android.ui.components.LocalHomeMenu
import dev.codaomni.android.ui.components.HomeMenuPlan
import dev.codaomni.android.ui.components.ProfileMenuEntries
import dev.codaomni.android.ui.components.ProfilePlaylistListRow
import dev.codaomni.android.ui.components.ProfileQuickAssetStrip
import dev.codaomni.android.ui.components.ProfileSubpage
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.rememberPageScrollPadding
import androidx.compose.foundation.lazy.LazyListState
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.groupUserPlaylistsByPlatform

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
) {
    val twoColumns = useTwoColumns()
    val spec = LiquidGlassSpec.of(isLight)
    val platforms = initialPlatforms
    val library = feedState.library
    val listing = library.listing
    var selectedGroupKey by remember { mutableStateOf("all") }
    val userPlaylists = library.playlists
    val playlistGroups = remember(userPlaylists) { groupUserPlaylistsByPlatform(userPlaylists) }
    val loggedInPlatforms = remember(platforms) { platforms.filter { it.enabled && it.loggedIn } }

    LaunchedEffect(playlistGroups) {
        if (selectedGroupKey != "all" && playlistGroups.none { it.key == selectedGroupKey }) selectedGroupKey = "all"
    }

    val visiblePlaylists = remember(userPlaylists, playlistGroups, selectedGroupKey) {
        if (selectedGroupKey == "all") userPlaylists
        else playlistGroups.firstOrNull { it.key == selectedGroupKey }?.playlists ?: userPlaylists
    }
    val hasLocalLists = dev.codaomni.android.LocalActions.current?.store?.lists?.isNotEmpty() == true
    val minimal = LocalHomeMenu.current.plan == HomeMenuPlan.C
    SyncLiquidGlassScroll(listState)
    val scrollPadding = rememberPageScrollPadding()

    val identity: @Composable () -> Unit = {
        ProfileIdentityStrip(
            loggedInAccount = loggedInAccount,
            loggedInPlatforms = loggedInPlatforms,
            headerAvatarBmp = headerAvatarBmp,
            playlistCount = userPlaylists.size,
            installedPlatformCount = platforms.size,
            spec = spec,
            onOpenPlatformManager = { onOpenSubpage(ProfileSubpage.PLATFORM_MANAGER) },
        )
    }
    val assets: @Composable () -> Unit = {
        ProfileQuickAssetStrip(
            likedCount = when {
                library.syncing -> "同步中"
                library.failed -> "部分同步"
                else -> "${listing.total} 首"
            },
            recentCount = recentTracks.size,
            localCount = localTracks.size,
            isLight = isLight,
            spec = spec,
            onOpenLiked = { onOpenSubpage(ProfileSubpage.LIKED) },
            onOpenRecent = { onOpenSubpage(ProfileSubpage.RECENT) },
            onOpenLocal = { onOpenSubpage(ProfileSubpage.LOCAL) },
        )
    }
    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = scrollPadding,
        verticalArrangement = Arrangement.spacedBy(if (twoColumns) 8.dp else 16.dp),
    ) {
        item(key = "profile-identity-strip") {
            if (twoColumns && minimal) {
                Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        identity()
                        HomeLayoutComparison(spec)
                        HomeMenuComparison(spec)
                        ProfileLibraryEntries(spec, onOpenSubpage)
                    }
                    Box(Modifier.weight(1f)) { ProfileManagementEntries(spec, onOpenSubpage) }
                }
            } else if (twoColumns) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    Box(Modifier.weight(1f)) { identity() }
                    Box(Modifier.weight(1f)) { assets() }
                }
            } else identity()
        }

        if (minimal && !twoColumns) item(key = "profile-management") {
            ProfileMenuEntries(spec, onOpenSubpage)
        } else if (!twoColumns) item(key = "profile-quick-assets") {
            assets()
        }

        if (minimal && (userPlaylists.isNotEmpty() || hasLocalLists)) {
            item(key = "profile-gallery") {
                MagazinePlaylists(feedState, userPlaylists, activePlaylistKey, isPlaying, spec,
                    onOpenAll = null, onNavigate = onOpenSubpage, profile = true)
            }
        }

        item(key = "local-playlists") {
            val store = dev.codaomni.android.LocalActions.current?.store
            if (store != null) {
                val label = if (store.corrupted) {
                    "自建歌单 · 本地歌单损坏，点击备份原件并恢复"
                } else {
                    "自建歌单 · ${store.lists.size}    新建 / 导入 / 导出"
                }
                Text(
                    label,
                    Modifier.fillMaxWidth().iosTactileClickable(enabled = store.ready || store.corrupted) {
                        store.open = true
                    }.padding(vertical = 14.dp),
                    color = if (store.corrupted) MaterialTheme.colorScheme.error else spec.activeAccent,
                    fontWeight = FontWeight.SemiBold,
                )
            }
        }

        item(key = "profile-playlists-header") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        Text(
                            text = if (minimal && (userPlaylists.isNotEmpty() || hasLocalLists)) "平台歌单" else "我的歌单",
                            color = spec.foregroundInk,
                            fontSize = 19.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            softWrap = false,
                        )
                        if (userPlaylists.isNotEmpty()) {
                            Text(
                                text = userPlaylists.size.toString(),
                                color = spec.mutedInk,
                                fontSize = 13.5.sp,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }

                    Box(
                        modifier = Modifier
                            .size(30.dp)
                            .compactGlass(spec.isLight)
                            .semantics { contentDescription = "刷新歌单" }
                            .iosTactileClickable {
                                onRefreshAll()
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(glyph = CodaSfGlyph.Refresh, tint = spec.secondaryInk, size = 14.dp)
                    }
                }

                if (playlistGroups.isNotEmpty()) {
                    PlaylistGroupFilterBar(
                        groups = playlistGroups,
                        totalCount = userPlaylists.size,
                        selectedGroupKey = selectedGroupKey,
                        spec = spec,
                        onSelectGroup = { selectedGroupKey = it },
                        persistKey = "profile:playlists:groups",
                    )
                }
            }
        }

        if (library.syncing || library.failed) {
            item(key = "profile-library-sync") { LibrarySyncStatus(library.syncing, spec) }
        }
        if (visiblePlaylists.isEmpty() && !library.syncing && !library.failed && loggedInPlatforms.any { it.hasLibrary }) {
            item(key = "profile-playlists-zero") {
                Text("暂无已同步的云端歌单，可点击右上角刷新重试", color = spec.secondaryInk, fontSize = 12.5.sp, modifier = Modifier.padding(vertical = 12.dp))
            }
        }
        if (visiblePlaylists.isEmpty() && !library.syncing && loggedInPlatforms.none { it.hasLibrary }) {
            item(key = "profile-playlists-empty") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(IosSquircleShape(16.dp))
                        .background(spec.surfaceCardBg)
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
                            .compactGlass(spec.isLight)
                            .padding(horizontal = 13.dp, vertical = 7.dp),
                    ) {
                        Text("去登录", color = spec.platformAccent, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false)
                    }
                }
            }
        } else {
            adaptiveRows(visiblePlaylists, twoColumns, key = { idx, pl -> "prof-pl-${pl.playlistKey}-$idx" }) { idx, pl ->
                ProfilePlaylistListRow(
                    playlist = pl,
                    isActive = activePlaylistKey == pl.playlistKey,
                    isPlaying = isPlaying,
                    isLight = isLight,
                    spec = spec,
                    onOpen = { feedState.details.playlist(pl) },
                    onPlay = { feedState.details.play(pl.target()) },
                    showDivider = idx + 1 < visiblePlaylists.size,
                )
            }
        }
    }
}
