// 通过系统文件选择器交换 JSON，支持 Activity 重建保留导出请求、损坏库安全恢复与离线歌单编辑。
package dev.codaomni.android

import dev.codaomni.android.ui.components.PaneAlertDialog
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.*
import kotlin.math.roundToInt
import kotlinx.coroutines.*

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PlaylistEditor(actions: LibraryActions) {
    val store = actions.store
    val resolver = LocalContext.current.contentResolver
    val scope = rememberCoroutineScope()
    val lists = store.lists
    val current = lists.firstOrNull { it.id == store.selected }
    var pendingExportToken by rememberSaveable { mutableStateOf<String?>(null) }

    val saveFile = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        val token = pendingExportToken
        pendingExportToken = null
        if (token == null) return@rememberLauncherForActivityResult
        if (uri == null) {
            scope.launch(Dispatchers.IO) { store.clearPendingExport(token) }
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val payload = checkNotNull(store.consumePendingExport(token)) { "导出内容已失效" }
                    val bytes = payload.toByteArray(Charsets.UTF_8)
                    checkNotNull(resolver.openOutputStream(uri, "wt")).use { out ->
                        out.write(bytes)
                        out.flush()
                    }
                }
                store.notify("已导出 JSON")
            } catch (_: Exception) {
                store.notify("导出失败，请检查文件权限和剩余空间")
            }
        }
    }

    fun launchExport(filename: String, encode: () -> String) {
        scope.launch {
            try {
                val token = withContext(Dispatchers.IO) { store.stagePendingExport(encode()) }
                pendingExportToken = token
                saveFile.launch(filename)
            } catch (_: Exception) {
                store.notify("准备导出文件失败，请检查剩余空间")
            }
        }
    }

    val openFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            try {
                val imported = withContext(Dispatchers.IO) {
                    checkNotNull(resolver.openInputStream(uri)).use { PlaylistJson.read(it) }
                }
                if (imported.isEmpty()) store.notify("文件中没有可导入的本地歌单")
                else store.edit("已合并歌单并去重") { mergePlaylists(it, imported) }
            } catch (_: Exception) {
                store.notify("无法导入，请检查 JSON 格式、曲目字段及文件大小（最多 16 MB）")
            }
        }
    }

    SongActions(actions) { song ->
        launchExport("song.json") { PlaylistJson.exportSong(song) }
    }

    val adding = store.adding
    if (!store.open && adding == null) return
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<LocalPlaylist?>(null) }
    var title by rememberSaveable { mutableStateOf("") }

    fun close() {
        when {
            adding != null -> store.adding = null
            current != null -> store.selected = null
            else -> store.open = false
        }
    }

    fun update(list: LocalPlaylist, change: (LocalPlaylist) -> LocalPlaylist) {
        store.edit { all -> all.map { if (it.id == list.id) change(it) else it } }
    }

    fun play(list: LocalPlaylist, index: Int) {
        actions.nav.playback.playSongList(list.songs, index, "local:${list.id}")
    }

    PaneAlertDialog(
        onDismissRequest = ::close,
        title = { Text(if (adding != null) "加入自建歌单" else current?.title ?: "自建歌单", maxLines = 2) },
        text = {
            Column {
                if (store.corrupted) {
                    Text(
                        "检测到本地歌单文件损坏，已保留原件并暂停写入，避免误覆盖。",
                        color = MaterialTheme.colorScheme.error,
                        fontSize = 13.sp,
                    )
                    TextButton(onClick = { store.recoverCorruptStore() }) { Text("备份原件并恢复空库") }
                }
                if (current == null || adding != null) {
                    FlowRow {
                        TextButton(enabled = store.ready, onClick = { editing = ""; title = "" }) { Text("新建") }
                        if (adding == null) {
                            TextButton(enabled = store.ready, onClick = {
                                openFile.launch(arrayOf("application/json", "text/*", "application/octet-stream"))
                            }) { Text("导入") }
                            TextButton(enabled = lists.isNotEmpty(), onClick = {
                                launchExport("coda-playlists.json") { PlaylistJson.encodeAll(lists) }
                            }) { Text("导出全部") }
                        }
                    }
                    if (lists.isEmpty() && !store.corrupted) Text("可混合收录不同平台的歌曲，离线也能编辑。")
                    LazyColumn(Modifier.heightIn(max = 320.dp)) {
                        itemsIndexed(lists, key = { _, item -> item.id }) { index, list ->
                            EditorRow(list.title, "${list.songs.size} 首", index, { to ->
                                store.edit { it.moved(index, to) }
                            }, {
                                if (adding == null) store.selected = list.id else {
                                    store.edit("已加入「${list.title}」") { all ->
                                        all.map { if (it.id == list.id && it.songs.none { row -> row.songKey == adding.songKey })
                                            it.update(it.songs + adding) else it }
                                    }
                                    store.adding = null
                                }
                            }) {
                                if (adding == null) TextButton(onClick = { deleting = list }) { Text("删除") }
                            }
                        }
                    }
                } else {
                    FlowRow {
                        TextButton(onClick = { editing = current.id; title = current.title }) { Text("重命名") }
                        TextButton(onClick = {
                            launchExport("${current.title.ifBlank { "coda-playlist" }}.json") { PlaylistJson.encodeSingle(current) }
                        }) { Text("导出") }
                    }
                    if (current.songs.isEmpty()) Text("点曲目旁的 ••• 或播放页红心，可添加歌曲。")
                    else TextButton(onClick = { play(current, 0) }) { Text("播放全部 · ${current.songs.size} 首") }
                    LazyColumn(Modifier.heightIn(max = 320.dp)) {
                        itemsIndexed(current.songs, key = { _, song -> song.songKey }) { index, song ->
                            EditorRow(song.title, "${song.artistText} · ${song.sourceId}", index, { to ->
                                update(current) { it.update(it.songs.moved(index, to)) }
                            }, { play(current, index) }) {
                                TextButton(onClick = {
                                    update(current) { list -> list.update(list.songs.filterNot { it.songKey == song.songKey }) }
                                }) { Text("移除") }
                            }
                        }
                    }
                }
                Text("长按 ≡ 拖动排序，JSON 仅含引用，不含音频文件。", fontSize = 12.sp)
            }
        },
        confirmButton = { TextButton(onClick = ::close) { Text(if (current != null) "返回" else "完成") } },
    )
    editing?.let { id ->
        val valid = title.isNotBlank() && lists.none { it.id != id && it.title.equals(title.trim(), true) }
        PaneAlertDialog(onDismissRequest = { editing = null }, title = { Text(if (id.isEmpty()) "新建歌单" else "重命名") },
            text = {
                OutlinedTextField(title, { title = it }, singleLine = true, isError = title.isNotBlank() && !valid,
                    label = { Text("歌单名称") })
            },
            confirmButton = {
                TextButton(enabled = valid, onClick = {
                    val name = title.trim()
                    store.edit("歌单已保存") { all ->
                        if (id.isEmpty()) all + LocalPlaylist(name, listOfNotNull(adding)) else all.map {
                            if (it.id == id) it.copy(title = name, updatedAt = System.currentTimeMillis()) else it
                        }
                    }
                    editing = null
                    store.adding = null
                }) { Text("保存") }
            })
    }
    deleting?.let { list ->
        PaneAlertDialog(onDismissRequest = { deleting = null }, title = { Text("删除「${list.title}」？") },
            text = { Text("只移除此歌单，保留音频文件及其他收藏。") },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text("取消") } },
            confirmButton = {
                TextButton(onClick = {
                    store.edit("歌单已删除") { all -> all.filterNot { it.id == list.id } }
                    deleting = null
                }) { Text("删除") }
            })
    }
}

@Composable
private fun EditorRow(
    title: String, subtitle: String, index: Int, move: (Int) -> Unit, click: () -> Unit,
    trailing: @Composable () -> Unit,
) {
    var delta by remember { mutableFloatStateOf(0f) }
    val onMove by rememberUpdatedState(move)
    val rowHeight = maxOf(64.dp, with(LocalDensity.current) { 46.sp.toDp() + 16.dp })
    Row(Modifier.fillMaxWidth().height(rowHeight), verticalAlignment = Alignment.CenterVertically) {
        Text("≡", Modifier.width(32.dp).offset(y = with(LocalDensity.current) { delta.toDp() }).pointerInput(index, rowHeight) {
            detectDragGesturesAfterLongPress(
                onDragStart = { delta = 0f }, onDragCancel = { delta = 0f },
                onDragEnd = {
                    val to = index + (delta / rowHeight.toPx()).roundToInt()
                    if (to != index) onMove(to)
                    delta = 0f
                },
            ) { change, amount -> change.consume(); delta += amount.y }
        }, fontSize = 22.sp)
        TextButton(onClick = click, modifier = Modifier.weight(1f)) {
            Column(Modifier.fillMaxWidth()) {
                Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(subtitle, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        trailing()
    }
}
