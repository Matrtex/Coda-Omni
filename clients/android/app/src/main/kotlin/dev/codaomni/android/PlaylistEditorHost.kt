// 自建歌单共享控制器：统一托管系统文件/图片选择器、Activity 重建保活暂存与弹窗编辑状态。
package dev.codaomni.android

import android.content.Context
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.platform.LocalContext
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.PlaylistCoverImage
import dev.codaomni.shared.PlaylistJson
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.mergePlaylists
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal class PlaylistEditorHost(
    private val actions: LibraryActions,
    private val onLaunchImport: () -> Unit,
    private val onLaunchExport: (filename: String, encode: () -> String) -> Unit,
    private val onRetryExportAction: () -> Unit,
    private val onDiscardExportAction: () -> Unit,
    private val onLaunchPickCover: (target: String) -> Unit,
    private val onResetDraftCoverAction: () -> Unit,
    private val onClearDraftCoverAction: () -> Unit,
    private val exportRetryPendingProvider: () -> Boolean,
    private val draftCoverProvider: () -> PlaylistCoverImage?,
    private val draftCoverClearedProvider: () -> Boolean,
    private val editingProvider: () -> String?,
    private val setEditingAction: (String?) -> Unit,
    private val titleProvider: () -> String,
    private val setTitleAction: (String) -> Unit,
    private val deletingProvider: () -> LocalPlaylist?,
    private val setDeletingAction: (LocalPlaylist?) -> Unit,
) {
    val exportRetryPending: Boolean get() = exportRetryPendingProvider()
    val draftCover: PlaylistCoverImage? get() = draftCoverProvider()
    val draftCoverCleared: Boolean get() = draftCoverClearedProvider()
    val editing: String? get() = editingProvider()
    var title: String
        get() = titleProvider()
        set(value) = setTitleAction(value)
    val deleting: LocalPlaylist? get() = deletingProvider()

    fun openCreateDialog() {
        onResetDraftCoverAction()
        setEditingAction("")
        setTitleAction("")
    }

    fun openEditDialog(list: LocalPlaylist) {
        onResetDraftCoverAction()
        setEditingAction(list.id)
        setTitleAction(list.title)
    }

    fun closeEditDialog() {
        onResetDraftCoverAction()
        setEditingAction(null)
    }

    fun requestDelete(list: LocalPlaylist) = setDeletingAction(list)

    fun dismissDelete() = setDeletingAction(null)

    fun pickCoverForPlaylist(playlistId: String) = onLaunchPickCover(playlistId)

    fun pickCoverForDraft() = onLaunchPickCover("__draft__")

    fun clearDraftCover() = onClearDraftCoverAction()

    fun clearCoverForPlaylist(playlistId: String) {
        actions.store.edit("已恢复默认封面") { all ->
            all.map {
                if (it.id == playlistId) it.copy(coverImage = null, updatedAt = System.currentTimeMillis()) else it
            }
        }
    }

    fun importPlaylists() = onLaunchImport()

    fun exportAll(lists: List<LocalPlaylist>) {
        onLaunchExport("coda-playlists.json") { PlaylistJson.encodeAll(lists) }
    }

    fun exportSingle(list: LocalPlaylist) {
        onLaunchExport("${list.title.ifBlank { "coda-playlist" }}.json") { PlaylistJson.encodeSingle(list) }
    }

    fun exportSong(song: SongModel) {
        onLaunchExport("song.json") { PlaylistJson.exportSong(song) }
    }

    fun retryExport() = onRetryExportAction()

    fun discardExport() = onDiscardExportAction()

    fun update(list: LocalPlaylist, change: (LocalPlaylist) -> LocalPlaylist) {
        actions.store.edit { all -> all.map { if (it.id == list.id) change(it) else it } }
    }

    fun play(list: LocalPlaylist, index: Int) {
        actions.nav.playback.playSongList(list.songs, index, "local:${list.id}")
    }

    fun confirmDelete(list: LocalPlaylist) {
        val store = actions.store
        store.edit("歌单已删除") { all -> all.filterNot { it.id == list.id } }
        if (store.selected == list.id) store.closePlaylist()
        setDeletingAction(null)
    }

    fun saveDraft(id: String, finalCover: PlaylistCoverImage?) {
        val store = actions.store
        val adding = store.adding
        val name = title.trim()
        store.edit("歌单已保存") { all ->
            if (id.isEmpty()) {
                all + LocalPlaylist(name, listOfNotNull(adding), coverImage = finalCover)
            } else {
                all.map {
                    if (it.id == id) {
                        it.copy(title = name, coverImage = finalCover, updatedAt = System.currentTimeMillis())
                    } else it
                }
            }
        }
        closeEditDialog()
        store.adding = null
    }
}

/** 检测当前系统环境是否支持原生 Photo Picker 相册照片墙，支持时免额外存储权限直接弹图库网格。 */
internal fun isPhotoPickerSupported(context: Context): Boolean =
    runCatching { ActivityResultContracts.PickVisualMedia.isPhotoPickerAvailable(context) }.getOrDefault(false)

/** 优先调起原生相册照片墙，不支持或拉起失败时优雅回退至系统文档选择器。 */
internal fun launchCoverPicker(
    photoPickerSupported: Boolean,
    launchPhotoPicker: () -> Unit,
    launchFallback: () -> Unit,
): Boolean {
    if (photoPickerSupported && runCatching(launchPhotoPicker).isSuccess) return true
    return runCatching(launchFallback).isSuccess
}

@Composable
internal fun rememberPlaylistEditorHost(actions: LibraryActions): PlaylistEditorHost {
    val store = actions.store
    val context = LocalContext.current
    val resolver = context.contentResolver
    val scope: CoroutineScope = rememberCoroutineScope()
    var pendingExportToken by rememberSaveable { mutableStateOf<String?>(null) }
    var pendingExportFilename by rememberSaveable { mutableStateOf<String?>(null) }
    var exportRetryPending by rememberSaveable { mutableStateOf(false) }
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    var title by rememberSaveable { mutableStateOf("") }
    var draftCoverToken by rememberSaveable { mutableStateOf<String?>(null) }
    var draftCoverCleared by rememberSaveable { mutableStateOf(false) }
    var pendingCoverTarget by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by remember { mutableStateOf<LocalPlaylist?>(null) }

    val draftCover = remember(draftCoverToken) { store.readDraftCover(draftCoverToken) }

    fun resetDraftCover() {
        val oldToken = draftCoverToken
        draftCoverToken = null
        draftCoverCleared = false
        if (oldToken != null) scope.launch(Dispatchers.IO) { store.clearDraftCover(oldToken) }
    }

    val saveFile = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        val token = pendingExportToken ?: return@rememberLauncherForActivityResult
        if (uri == null) {
            pendingExportToken = null
            pendingExportFilename = null
            exportRetryPending = false
            scope.launch(Dispatchers.IO) { store.clearPendingExport(token) }
            return@rememberLauncherForActivityResult
        }
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val payload = checkNotNull(store.readPendingExport(token)) { "导出内容已失效" }
                    val bytes = payload.toByteArray(Charsets.UTF_8)
                    checkNotNull(resolver.openOutputStream(uri, "wt")).use { out ->
                        out.write(bytes)
                        out.flush()
                    }
                    store.clearPendingExport(token)
                }
                pendingExportToken = null
                pendingExportFilename = null
                exportRetryPending = false
                store.notify("已导出 JSON")
            } catch (_: Exception) {
                exportRetryPending = true
                store.notify("导出失败，已保留暂存内容，可点「重试导出」重新保存")
            }
        }
    }

    fun handlePickedCover(uri: Uri?) {
        val target = pendingCoverTarget
        pendingCoverTarget = null
        if (uri == null || target == null) return
        scope.launch {
            try {
                val processed = withContext(Dispatchers.IO) {
                    checkNotNull(resolver.openInputStream(uri)).use { PlaylistCoverCodec.processLocalCoverStream(it) }
                }
                if (target == "__draft__") {
                    val prevToken = draftCoverToken
                    val newToken = withContext(Dispatchers.IO) { store.stageDraftCover(processed) }
                    draftCoverToken = newToken
                    draftCoverCleared = false
                    if (prevToken != null) withContext(Dispatchers.IO) { store.clearDraftCover(prevToken) }
                    store.notify("已更新封面预览")
                } else {
                    store.edit("已更新歌单封面（仅离线保存）") { all ->
                        all.map {
                            if (it.id == target) it.copy(coverImage = processed, updatedAt = System.currentTimeMillis()) else it
                        }
                    }
                }
            } catch (e: Exception) {
                store.notify("封面处理失败，已保留原封面：${e.message ?: "图片无效"}")
            }
        }
    }

    val pickVisualCover = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia(), ::handlePickedCover)
    val pickFallbackCover = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument(), ::handlePickedCover)

    val openFile = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            try {
                val imported = withContext(Dispatchers.IO) {
                    checkNotNull(resolver.openInputStream(uri)).use { PlaylistJson.read(it) }
                }
                if (imported.isEmpty()) store.notify("文件中没有可导入的本地歌单")
                else store.edit("已合并歌单并去重") { mergePlaylists(it, imported) }
            } catch (_: Exception) {
                store.notify("无法导入，请检查 JSON 格式、封面或曲目字段及文件大小（最多 16 MB）")
            }
        }
    }

    fun launchExport(filename: String, encode: () -> String) {
        scope.launch {
            try {
                val oldToken = pendingExportToken
                val token = withContext(Dispatchers.IO) {
                    if (oldToken != null) store.clearPendingExport(oldToken)
                    store.stagePendingExport(encode())
                }
                pendingExportToken = token
                pendingExportFilename = filename
                exportRetryPending = false
                saveFile.launch(filename)
            } catch (_: Exception) {
                store.notify("准备导出文件失败，请检查剩余空间")
            }
        }
    }

    return remember(actions, scope) {
        PlaylistEditorHost(
            actions = actions,
            onLaunchImport = { openFile.launch(arrayOf("application/json", "text/*", "application/octet-stream")) },
            onLaunchExport = ::launchExport,
            onRetryExportAction = {
                if (pendingExportToken != null) saveFile.launch(pendingExportFilename ?: "coda-playlists.json")
            },
            onDiscardExportAction = {
                val tok = pendingExportToken
                pendingExportToken = null
                pendingExportFilename = null
                exportRetryPending = false
                if (tok != null) scope.launch(Dispatchers.IO) { store.clearPendingExport(tok) }
            },
            onLaunchPickCover = { target ->
                pendingCoverTarget = target
                val launched = launchCoverPicker(
                    photoPickerSupported = isPhotoPickerSupported(context),
                    launchPhotoPicker = {
                        pickVisualCover.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    },
                    launchFallback = { pickFallbackCover.launch(arrayOf("image/*")) },
                )
                if (!launched) {
                    pendingCoverTarget = null
                    store.notify("当前设备无法打开图片选择器")
                }
            },
            onResetDraftCoverAction = ::resetDraftCover,
            onClearDraftCoverAction = {
                val old = draftCoverToken
                draftCoverToken = null
                draftCoverCleared = true
                if (old != null) scope.launch(Dispatchers.IO) { store.clearDraftCover(old) }
            },
            exportRetryPendingProvider = { exportRetryPending && pendingExportToken != null },
            draftCoverProvider = { draftCover },
            draftCoverClearedProvider = { draftCoverCleared },
            editingProvider = { editing },
            setEditingAction = { editing = it },
            titleProvider = { title },
            setTitleAction = { title = it },
            deletingProvider = { deleting },
            setDeletingAction = { deleting = it },
        )
    }
}
