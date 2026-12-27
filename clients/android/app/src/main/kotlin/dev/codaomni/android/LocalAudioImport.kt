// 通过系统文档选择器分别申请音频文件或同目录歌词的只读访问。
package dev.codaomni.android

import dev.codaomni.android.ui.components.PaneAlertDialog
import android.content.Intent
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import dev.codaomni.android.playback.PlaybackCoordinator
import dev.codaomni.android.playback.importAudioFolder
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
internal fun rememberAudioImport(playback: PlaybackCoordinator, add: (List<SongModel>, Boolean) -> Int): () -> Unit {
    var choosing by remember { mutableStateOf(false) }
    val resolver = LocalContext.current.contentResolver
    val scope = rememberCoroutineScope()
    fun accept(tracks: List<SongModel>, folder: Boolean = false) {
        val count = add(tracks, folder)
        playback.showToast(if (tracks.isEmpty()) "该目录没有音频文件" else "已导入 $count 首本机音频")
    }
    val audio = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) accept(uris.mapIndexed { index, uri ->
            val name = uri.lastPathSegment?.substringAfterLast('/') ?: "本地音轨 ${index + 1}"
            SongModel(
                id = "android-${System.currentTimeMillis()}-$index", sourceId = "local",
                title = name.substringBeforeLast('.'), artistText = "本机音频", localUri = uri.toString(),
            )
        })
    }
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
        if (tree != null) scope.launch {
            val tracks = withContext(Dispatchers.IO) {
                runCatching {
                    resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    resolver.importAudioFolder(tree)
                }.getOrNull()
            }
            if (tracks != null) accept(tracks, true) else playback.showToast("无法读取该目录，请重新授权")
        }
    }
    if (choosing) {
        PaneAlertDialog(
            onDismissRequest = { choosing = false },
            title = { Text("导入本机音频") },
            text = { Text("选择文件夹可读取同目录的同名歌词。选择音频文件时仅读取文件内的歌词。") },
            confirmButton = {
                TextButton(onClick = { choosing = false; folder.launch(null) }) { Text("选择文件夹") }
            },
            dismissButton = {
                TextButton(onClick = { choosing = false; audio.launch(arrayOf("audio/*")) }) { Text("选择音频文件") }
            },
        )
    }
    return { choosing = true }
}
