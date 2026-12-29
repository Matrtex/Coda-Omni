// 自建歌单管理弹窗、新建/编辑歌单大封面弹窗与删除确认浮层。
package dev.codaomni.android

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.*
import dev.codaomni.shared.PlaylistCoverImage
import dev.codaomni.shared.moved
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlin.math.roundToInt

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PlaylistEditor(actions: LibraryActions, host: PlaylistEditorHost) {
    val store = actions.store
    val lists = store.lists
    val adding = store.adding
    val spec = LocalGlassSpec.current

    SongActions(actions) { song -> host.exportSong(song) }

    if (store.creating) LaunchedEffect(Unit) {
        host.openCreateDialog()
        store.creating = false
    }

    val editing = host.editing
    val deleting = host.deleting
    val showManagerSheet = editing == null && deleting == null && (adding != null || (store.open && store.selected == null))
    if (!showManagerSheet && editing == null && deleting == null) return

    fun closeSheet() {
        if (adding != null) store.adding = null else store.open = false
    }

    if (showManagerSheet) IndexSheet("INDEX", spec, dismiss = ::closeSheet) {
        Text(
            text = if (adding != null) "加入自建歌单" else "自建歌单",
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            color = spec.foregroundInk,
            fontSize = 20.sp,
            fontWeight = FontWeight.SemiBold,
        )
        if (store.corrupted) {
            Text(
                "检测到本地歌单文件损坏，已保留原件并暂停写入，避免误覆盖。",
                color = MaterialTheme.colorScheme.error,
                fontSize = 13.sp,
            )
            PrimaryAuthActionPill("备份原件并恢复空库", spec, enabled = true) {
                store.recoverCorruptStore()
            }
        }
        if (host.exportRetryPending) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PlaylistAction(onClick = host::retryExport) { Text("重试导出") }
                PlaylistAction(onClick = host::discardExport) { Text("放弃导出") }
            }
        }
        if (adding == null) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                PlaylistActionTile(
                    glyph = CodaSfGlyph.Plus,
                    label = "新建",
                    spec = spec,
                    enabled = store.ready,
                    modifier = Modifier.weight(1f),
                    onClick = host::openCreateDialog,
                )
                PlaylistActionTile(
                    glyph = CodaSfGlyph.Import,
                    label = "导入",
                    spec = spec,
                    enabled = store.ready,
                    modifier = Modifier.weight(1f),
                    onClick = host::importPlaylists,
                )
                PlaylistActionTile(
                    glyph = CodaSfGlyph.Share,
                    label = "导出全部",
                    spec = spec,
                    enabled = lists.isNotEmpty(),
                    modifier = Modifier.weight(1f),
                    onClick = { host.exportAll(lists) },
                )
            }
        } else {
            PrimaryAuthActionPill("新建歌单", spec, enabled = store.ready) {
                host.openCreateDialog()
            }
        }
        if (lists.isEmpty() && !store.corrupted) {
            Text("可混合收录不同平台的歌曲，离线也能编辑。", color = spec.indexMuted, fontSize = 13.sp)
        }
        if (lists.isNotEmpty()) {
            LazyColumn(
                Modifier.heightIn(max = 320.dp)
                    .clip(IosSquircleShape(IndexRadii.GroupCard))
                    .background(spec.groupPaper),
            ) {
                itemsIndexed(lists, key = { _, item -> item.id }) { index, list ->
                    EditorRow(
                        title = list.title,
                        subtitle = "${list.songs.size} 首",
                        index = index,
                        cover = list.coverImage,
                        showCover = true,
                        fallback = list.songs.firstOrNull()?.coverUrl,
                        divider = index < lists.lastIndex,
                        move = { to -> store.edit { it.moved(index, to) } },
                        click = {
                            if (adding == null) {
                                store.openPlaylist(list.id)
                            } else {
                                store.edit("已加入「${list.title}」") { all ->
                                    all.map {
                                        if (it.id == list.id && it.songs.none { row -> row.songKey == adding.songKey }) {
                                            it.update(it.songs + adding)
                                        } else it
                                    }
                                }
                                store.adding = null
                            }
                        },
                    ) {
                        if (adding == null) {
                            PlaylistAction(danger = true, onClick = { host.requestDelete(list) }) { Text("删除") }
                        }
                    }
                }
            }
            Text("长按右侧手柄拖动排序。自选封面仅保存在本机。", fontSize = 12.sp, color = spec.indexMuted)
        }
    }

    editing?.let { id ->
        val existingList = lists.firstOrNull { it.id == id }
        val previewCover = when {
            host.draftCover != null -> host.draftCover
            host.draftCoverCleared -> null
            else -> existingList?.coverImage
        }
        val previewBmp = previewCover?.let { cover ->
            key(cover) {
                produceState<ImageBitmap?>(null, cover) {
                    value = withContext(Dispatchers.Default) { PlaylistCoverCodec.decodeForDisplay(cover) }
                }.value
            }
        }
        val valid = host.title.isNotBlank() && lists.none { it.id != id && it.title.equals(host.title.trim(), true) }
        PlatformDialog(if (id.isEmpty()) "新建歌单" else "编辑歌单", spec, host::closeEditDialog) {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                PlaylistEditableCover(
                    customCover = previewCover,
                    coverBitmap = previewBmp,
                    size = LocalPlaylistLayoutTokens.DialogCoverSize,
                    cornerRadius = LocalPlaylistLayoutTokens.DialogCoverRadius,
                    isEditingCover = true,
                    spec = spec,
                    onPickCover = host::pickCoverForDraft,
                )
                if (previewCover != null) {
                    PlaylistAction(onClick = host::clearDraftCover) { Text("恢复默认封面") }
                }
            }
            PlatformField(host.title, { host.title = it }, "歌单名称", spec)
            if (host.title.isNotBlank() && !valid) {
                Text("已有同名歌单", color = spec.platformAccent, fontSize = 13.sp)
            }
            PrimaryAuthActionPill("保存", spec, enabled = valid && store.ready) {
                host.saveDraft(id, previewCover)
            }
            SecondaryAuthActionPill("取消", spec, true, Modifier.fillMaxWidth(), onClick = host::closeEditDialog)
        }
    }

    deleting?.let { list ->
        PlatformConfirm(
            "删除「${list.title}」？",
            "只移除此歌单，保留音频文件及其他收藏。",
            "删除",
            spec,
            dismiss = host::dismissDelete,
        ) {
            host.confirmDelete(list)
        }
    }
}

@Composable
private fun PlaylistAction(
    enabled: Boolean = true,
    danger: Boolean = false,
    onClick: () -> Unit,
    label: @Composable () -> Unit,
) {
    val spec = LocalGlassSpec.current
    Box(
        Modifier.iosTactileClickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .sizeIn(minHeight = 48.dp, minWidth = 48.dp).padding(horizontal = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        val ink = if (!enabled) spec.mutedInk else if (danger) spec.platformAccent else spec.foregroundInk
        CompositionLocalProvider(LocalContentColor provides ink) {
            ProvideTextStyle(MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.Medium), label)
        }
    }
}

@Composable
private fun EditorRow(
    title: String,
    subtitle: String,
    index: Int,
    cover: PlaylistCoverImage?,
    divider: Boolean,
    showCover: Boolean = false,
    fallback: String? = null,
    move: (Int) -> Unit,
    click: () -> Unit,
    trailing: @Composable () -> Unit,
) {
    var delta by remember { mutableFloatStateOf(0f) }
    val onMove by rememberUpdatedState(move)
    val rowHeight = maxOf(64.dp, with(LocalDensity.current) { 46.sp.toDp() + 16.dp })
    val spec = LocalGlassSpec.current
    Row(
        Modifier.fillMaxWidth().height(rowHeight).padding(start = 12.dp).drawBehind {
            if (divider) {
                val y = size.height - .25.dp.toPx()
                drawLine(
                    spec.rule,
                    androidx.compose.ui.geometry.Offset(if (showCover) 50.dp.toPx() else 0f, y),
                    androidx.compose.ui.geometry.Offset(size.width - 12.dp.toPx(), y),
                    .5.dp.toPx(),
                )
            }
        },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier.weight(1f).fillMaxHeight().iosTactileClickable(pressedScale = .985f, onClick = click),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (showCover) PlaylistSquareCover(cover, 40.dp, concentricRadius(IndexRadii.GroupCard, 12.dp), fallback)
            Column {
                Text(title, color = spec.foregroundInk, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(subtitle, color = spec.indexMuted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        trailing()
        Box(
            Modifier.size(48.dp).offset { IntOffset(0, delta.roundToInt()) }
                .pointerInput(index, rowHeight) {
                    detectDragGesturesAfterLongPress(
                        onDragStart = { delta = 0f },
                        onDragCancel = { delta = 0f },
                        onDragEnd = {
                            val to = index + (delta / rowHeight.toPx()).roundToInt()
                            if (to != index) onMove(to)
                            delta = 0f
                        },
                    ) { change, amount -> change.consume(); delta += amount.y }
                },
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(CodaSfGlyph.DragHandle, spec.indexMuted, 19.dp, "长按拖动排序")
        }
    }
}
