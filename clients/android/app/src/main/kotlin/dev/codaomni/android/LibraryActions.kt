// 曲目行和播放大屏共用精确实体入口，本机收藏与平台红心分别操作。
package dev.codaomni.android

import dev.codaomni.android.ui.components.PaneAlertDialog
import dev.codaomni.android.ui.components.CodaSfGlyph
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.*
import kotlinx.coroutines.launch

internal val LocalActions = staticCompositionLocalOf<LibraryActions?> { null }

internal class LibraryActions(
    val nav: DetailNavigation,
    val library: AccountLibraryState,
    val store: PlaylistStore,
    val platforms: () -> List<PlatformAccountModel>,
) {
    var chooseArtist by mutableStateOf<SongModel?>(null)
    var writing by mutableStateOf(false)
    fun artist(song: SongModel) {
        if (song.artists.size > 1) chooseArtist = song
        else if (song.artists.singleOrNull()?.id == song.artistId && song.artistId.isNotBlank()) nav.artist(song.artists.single())
        else nav.artist(song.sourceId, song.artistId, song.artistText)
    }
    fun album(song: SongModel) {
        nav.album(AlbumItemModel(song.albumId, song.sourceId, song.albumName, song.artistText, song.coverUrl,
            artistId = song.artistId))
    }
    fun cloud(song: SongModel, account: PlatformAccountModel) {
        val ticket = library.currentTicket
        if (writing || library.syncing) return
        val liked = song.songKey !in library.cloudKeys
        writing = true
        nav.scope.launch {
            try {
                val status = nav.bridge.setCloudLiked(account, song, liked)
                if (!library.isCurrent(ticket) || account !in platforms()) {
                    store.notify(CloudWrite.CHANGED.message)
                } else if (status == CloudWrite.SAVED) {
                    val next = library.beginSync()
                    library.sync(next, platforms(), account.sourceId, load = nav.bridge::fetchAccountLibrary)
                    store.notify(when {
                        !library.isCurrent(next) -> CloudWrite.CHANGED.message
                        account.sourceId in library.failures || (song.songKey in library.cloudKeys) != liked ->
                            "平台已受理，红心状态待刷新核对"
                        liked -> "已加入云端红心"
                        else -> "已取消云端红心"
                    })
                } else store.notify(status.message)
            } finally {
                writing = false
            }
        }
    }
}

@Composable
internal fun SongLinks(song: SongModel, color: Color, size: TextUnit = 12.sp, centered: Boolean = false, fallback: (() -> Unit)? = null) {
    val actions = LocalActions.current
    val online = song.sourceId != "local"
    val align = if (centered) androidx.compose.ui.Alignment.CenterHorizontally else androidx.compose.ui.Alignment.Start
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(5.dp, align)) {
        Text(song.artistText, color = color, fontSize = size, maxLines = 1, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.alignByBaseline().weight(1f, fill = false).clickable(enabled = online && (actions != null || fallback != null)) {
                if (actions != null) actions.artist(song) else fallback?.invoke()
            })
        if (song.albumName.isNotBlank()) {
            Text("·", Modifier.alignByBaseline(), color = color, fontSize = size)
            Text(song.albumName, color = color, fontSize = size, maxLines = 1, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.alignByBaseline().weight(1f, fill = false).clickable(enabled = online && actions != null) {
                    actions?.album(song)
                })
        }
    }
}

@Composable
internal fun SongActions(actions: LibraryActions, exportSong: (SongModel) -> Unit) {
    val store = actions.store
    val library = actions.library
    actions.chooseArtist?.let { song ->
        PaneAlertDialog(onDismissRequest = { actions.chooseArtist = null }, title = { Text("选择歌手") },
            text = {
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(song.artists) { artist ->
                        TextButton(onClick = {
                            actions.chooseArtist = null
                            actions.nav.artist(song.sourceId, artist.id, artist.name)
                        }, enabled = artist.id.isNotBlank()) { Text(artist.name) }
                    }
                }
            }, confirmButton = {})
    }
    store.actions?.let { song ->
        val local = library.local.any { it.songKey == song.songKey }
        val cloud = song.songKey in library.cloudKeys
        val account = actions.platforms().firstOrNull { it.sourceId == song.sourceId && it.enabled && it.loggedIn }
        val canWrite = account != null && account.hasLibrary && account.supportsSetLiked
        val hint = when {
            account != null && account.sourceId in library.failures -> "请先重试该平台的喜欢列表同步，再操作云端红心。"
            canWrite || song.sourceId == "local" -> null
            account == null -> "登录对应平台后可检查云端红心权限"
            else -> "此来源未声明云端红心写入能力"
        }
        val dismiss = { store.actions = null }
        SongActionPanel(song.title, hint, dismiss) {
            SongActionRow(if (local) "取消本机收藏" else "加入本机收藏",
                if (local) CodaSfGlyph.StarFill else CodaSfGlyph.StarOutline) {
                dismiss()
                store.notify(if (library.toggle(song)) "已加入本机收藏" else "已取消本机收藏")
            }
            if (account != null && canWrite && account.sourceId !in library.failures) {
                SongActionRow(
                    if (cloud) "取消云端红心 · ${account.name}" else "加入云端红心 · ${account.name}",
                    if (cloud) CodaSfGlyph.HeartFill else CodaSfGlyph.HeartOutline,
                    enabled = !actions.writing && !library.syncing,
                ) {
                    dismiss()
                    actions.cloud(song, account)
                }
            }
            SongActionRow("加入自建歌单", CodaSfGlyph.PlaylistAdd) {
                dismiss()
                store.adding = song
            }
            SongActionRow("导出单曲 JSON", CodaSfGlyph.Share) {
                dismiss()
                exportSong(song)
            }
        }
    }
}
