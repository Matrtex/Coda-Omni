// 展示资料库同步状态，并让用户逐首选择和撤回旧版混存的在线收藏。

package dev.codaomni.android.ui.screens

import dev.codaomni.android.ui.components.PaneAlertDialog
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import dev.codaomni.shared.LikeSort
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.AccountLibraryState
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.groupPaper

@Composable
internal fun LibrarySyncStatus(syncing: Boolean, spec: LiquidGlassSpec, loading: Boolean = false) {
    Row(
        Modifier.fillMaxWidth().padding(vertical = 5.dp),
        horizontalArrangement = Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (syncing) CircularProgressIndicator(Modifier.size(13.dp), color = spec.secondaryInk, strokeWidth = 1.5.dp)
        val message = when {
            !syncing -> "部分资料库同步失败，请稍后刷新"
            loading -> "正在加载首页…"
            else -> "正在同步歌单和喜欢…"
        }
        Text(message, color = spec.secondaryInk, fontSize = 12.sp)
    }
}

@Composable
internal fun LikedLibraryHeader(library: AccountLibraryState, spec: LiquidGlassSpec) {
    if (library.syncing || library.failed) LibrarySyncStatus(library.syncing, spec)
    if (library.recoverable.isEmpty()) return
    var open by remember { mutableStateOf(false) }
    Text(
        "恢复旧版收藏",
        modifier = Modifier.clickable { open = true }.padding(horizontal = 18.dp, vertical = 12.dp),
        color = spec.secondaryInk,
        fontSize = 13.sp,
    )
    if (!open) return
    val initial = remember {
        val localKeys = library.local.mapTo(mutableSetOf()) { it.songKey }
        library.recoverable.map { it.songKey }.filterTo(mutableSetOf()) { it in localKeys }.toSet()
    }
    var selected by remember { mutableStateOf(initial) }
    PaneAlertDialog(
        onDismissRequest = { open = false },
        title = { Text("恢复旧版收藏") },
        text = {
            Column {
                Text("旧版记录包含曾同步的云端喜欢。只勾选要保留在本机的曲目，取消勾选可撤回。平台收藏不会改变。")
                LazyColumn(Modifier.fillMaxWidth().heightIn(max = 320.dp)) {
                    items(library.recoverable, key = { it.songKey }) { song ->
                        val checked = song.songKey in selected
                        Row(
                            modifier = Modifier.fillMaxWidth().toggleable(checked, role = Role.Checkbox) { keep ->
                                selected = if (keep) selected + song.songKey else selected - song.songKey
                            }.padding(vertical = 9.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(9.dp),
                        ) {
                            Checkbox(checked = checked, onCheckedChange = null)
                            Column(Modifier.weight(1f)) {
                                Text(song.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text("${song.artistText} · ${song.sourceId}", fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                enabled = initial != selected,
                onClick = { library.restoreSelection(selected); open = false },
            ) { Text("保存选择") }
        },
        dismissButton = { TextButton(onClick = { open = false }) { Text("取消") } },
    )
}


@Composable
internal fun LikeControls(
    library: AccountLibraryState,
    spec: LiquidGlassSpec,
    visible: Int,
    play: () -> Unit,
    retry: (String) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    val listing = library.listing
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            if (library.syncing || library.failed) "已显示 $visible 首" else "已加载 $visible / ${listing.total}",
            Modifier.weight(1f), color = spec.secondaryInk, fontSize = 12.sp,
        )
        Column {
            TextButton(onClick = { expanded = true }) { Text("${library.sort.label} ▾", color = spec.activeAccent) }
            DropdownMenu(
                expanded = expanded,
                onDismissRequest = { expanded = false },
                shape = IosSquircleShape(16.dp),
                containerColor = spec.groupPaper,
            ) {
                LikeSort.entries.forEach { order ->
                    DropdownMenuItem(text = { Text(order.label) }, onClick = { library.select(order); expanded = false })
                }
            }
        }
        TextButton(enabled = listing.total > 0, onClick = play) { Text("播放全部", color = spec.activeAccent) }
    }
    if (library.sort in listOf(LikeSort.NEWEST, LikeSort.OLDEST) && listing.all.any { it.likedAt == null }) {
        Text("缺少添加时间的歌曲排在末尾", color = spec.secondaryInk, fontSize = 12.sp)
    }
    if (!library.syncing && library.failed) {
        Row {
            library.failures.forEach { id ->
                TextButton(onClick = { retry(id) }) { Text("重试 $id", color = spec.activeAccent) }
            }
        }
    }
}
