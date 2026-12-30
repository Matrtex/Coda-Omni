// 挂载在主页面背景层内的自建歌单全屏详情宿主，统一走全应用 iOS 风格转场并保持父页零闪抽。
package dev.codaomni.android.ui.screens

import androidx.compose.animation.AnimatedContent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import dev.codaomni.android.LibraryActions
import dev.codaomni.android.PlaylistEditorHost
import dev.codaomni.android.ui.components.LocalImmersiveHeroSetter
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.components.appPageTransition
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.moved

@Composable
internal fun LocalPlaylistDetailHost(
    actions: LibraryActions,
    host: PlaylistEditorHost,
    isLight: Boolean,
    frame: Modifier,
) {
    val store = actions.store
    val activeId = store.selected?.takeIf { id -> store.lists.any { it.id == id } }
    val motion = LocalMotion.current
    val parentHeroSetter = LocalImmersiveHeroSetter.current
    val snapshots = remember { mutableMapOf<String, LocalPlaylist>() }
    store.lists.forEach { snapshots[it.id] = it }
    AnimatedContent(
        targetState = activeId,
        transitionSpec = {
            appPageTransition(
                motion = motion,
                isPush = targetState != null,
                hasInitialContent = initialState != null,
                hasTargetContent = targetState != null,
            )
        },
        label = "localPlaylistDetailNav",
    ) { selectedId ->
        val playlist = selectedId?.let { id -> store.lists.firstOrNull { it.id == id } ?: snapshots[id] }
            ?: return@AnimatedContent
        val isActive = selectedId == activeId
        val playback = actions.nav.playback
        CompositionLocalProvider(
            LocalDetailFrame provides frame,
            LocalImmersiveHeroSetter provides if (isActive) parentHeroSetter else null,
        ) {
            LocalPlaylistDetailScreen(
                playlist = playlist,
                activeSongKey = playback.currentSong?.songKey,
                isPlaying = playback.isPlaying,
                isLight = isLight,
                exportRetryPending = host.exportRetryPending,
                onBack = { if (isActive) store.closePlaylist() },
                onPlayTrack = { idx -> host.play(playlist, idx) },
                onAddAllToQueue = {
                    if (playlist.songs.isNotEmpty()) {
                        playback.appendPage(playlist.songs)
                        store.notify("已将 ${playlist.songs.size} 首加入播放队列")
                    }
                },
                onEnqueueNext = playback::enqueueNext,
                onPickCover = { host.pickCoverForPlaylist(playlist.id) },
                onResetCover = { host.clearCoverForPlaylist(playlist.id) },
                onEditMetadata = { host.openEditDialog(playlist) },
                onExportPlaylist = { host.exportSingle(playlist) },
                onRetryExport = host::retryExport,
                onDiscardExport = host::discardExport,
                onMoveTrack = { from, to -> host.update(playlist) { it.update(it.songs.moved(from, to)) } },
                onRemoveTrack = { song -> host.update(playlist) { list -> list.update(list.songs.filterNot { it.songKey == song.songKey }) } },
                onDeletePlaylist = { host.requestDelete(playlist) },
            )
        }
    }
}
