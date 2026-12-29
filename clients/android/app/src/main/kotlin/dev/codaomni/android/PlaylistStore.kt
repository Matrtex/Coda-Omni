// 私有 JSON 文件串行原子写入、损坏库安全备份恢复与导出暂存管理，确保保存成功后才更新界面状态。
package dev.codaomni.android

import android.content.Context
import android.util.AtomicFile
import androidx.compose.runtime.*
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.PlaylistCoverImage
import dev.codaomni.shared.PlaylistCoverValidator
import dev.codaomni.shared.PlaylistJson
import dev.codaomni.shared.SongModel
import org.json.JSONObject
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.File
import java.io.FileOutputStream
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.UUID

internal class PlaylistStore(context: Context, private val scope: CoroutineScope, val notify: (String) -> Unit) {
    private val filesDir = context.filesDir
    private val exportStageDir = context.cacheDir.resolve("playlist-exports")
    private val file = AtomicFile(filesDir.resolve("playlists.json"))
    private val mutex = Mutex()
    private val initJob: Job
    var lists by mutableStateOf(emptyList<LocalPlaylist>())
        private set
    var ready by mutableStateOf(false)
        private set
    var corrupted by mutableStateOf(false)
        private set
    var corruptBackupName by mutableStateOf<String?>(null)
        private set
    var creating by mutableStateOf(false)
    var open by mutableStateOf(false)
    var selected by mutableStateOf<String?>(null)
    var adding by mutableStateOf<SongModel?>(null)
    var actions by mutableStateOf<SongModel?>(null)

    /** 直接进入指定自建歌单的全屏详情页，同时关闭底层管理弹窗。 */
    fun openPlaylist(playlistId: String) {
        selected = playlistId
        open = false
    }

    /** 打开自建歌单管理弹窗（不打开具体歌单详情）。 */
    fun openManager() {
        selected = null
        open = true
    }

    /** 退出当前自建歌单全屏详情页。 */
    fun closePlaylist() {
        selected = null
    }

    init {
        initJob = scope.launch {
            try {
                lists = withContext(Dispatchers.IO) {
                    try {
                        PlaylistJson.decode(file.readFully().decodeToString(throwOnInvalidSequence = true), true)
                    } catch (_: java.io.FileNotFoundException) {
                        check(!file.baseFile.exists())
                        emptyList()
                    }
                }
                corrupted = false
                ready = true
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                corrupted = true
                ready = false
                notify("本地歌单文件损坏，已保留原件并暂停写入，可先备份再恢复空库")
            }
        }
    }

    suspend fun awaitInit() {
        initJob.join()
    }

    fun edit(message: String = "", change: (List<LocalPlaylist>) -> List<LocalPlaylist>): Job =
        scope.launch {
            initJob.join()
            mutex.withLock {
                if (!ready) {
                    notify(if (corrupted) "本地歌单文件损坏，请先在歌单管理中备份原件并恢复空库" else "本地歌单暂不可写")
                    return@withLock
                }
                val updated = change(lists)
                if (updated == lists) return@withLock notify("没有新增内容")
                try {
                    withContext(Dispatchers.IO) {
                        writeAtomic(PlaylistJson.encode(updated, true).toByteArray(Charsets.UTF_8))
                    }
                    lists = updated
                    if (message.isNotEmpty()) notify(message)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    notify("保存歌单失败，已保留原文件，请检查剩余空间")
                }
            }
        }

    /** 将损坏的 playlists.json 完整备份至同目录带时间戳文件并校验一致后，再原子初始化空歌单库。 */
    fun recoverCorruptStore(): Job =
        scope.launch {
            initJob.join()
            mutex.withLock {
                if (!corrupted || ready) return@withLock
                try {
                    val backupName = withContext(Dispatchers.IO) {
                        val source = file.baseFile
                        require(source.isFile) { "未找到待备份的损坏文件" }
                        val originalBytes = source.readBytes()
                        val name = "playlists.corrupt.${System.currentTimeMillis()}.json"
                        val backupFile = File(filesDir, name)
                        backupFile.writeBytes(originalBytes)
                        require(backupFile.isFile && backupFile.readBytes().contentEquals(originalBytes)) {
                            "备份文件校验失败"
                        }
                        writeAtomic("[]".toByteArray(Charsets.UTF_8))
                        name
                    }
                    lists = emptyList()
                    corrupted = false
                    corruptBackupName = backupName
                    ready = true
                    notify("已备份损坏原件为 $backupName 并恢复空歌单库")
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    notify("备份损坏歌单失败，原件保持不变")
                }
            }
        }

    /** 将待导出 JSON 落盘至应用缓存并返回轻量令牌，确保系统文件选择器期间 Activity 重建后不丢导出请求。 */
    fun stagePendingExport(json: String): String {
        exportStageDir.mkdirs()
        val token = "export-${UUID.randomUUID()}.json"
        File(exportStageDir, token).writeText(json, Charsets.UTF_8)
        return token
    }

    /** 读取待导出内容但暂不删除，确保写盘失败时可重试；写入成功后调用 clearPendingExport 清理。 */
    fun readPendingExport(token: String): String? {
        val target = resolveStageFile(token) ?: return null
        if (!target.isFile) return null
        return target.readText(Charsets.UTF_8)
    }

    fun consumePendingExport(token: String): String? {
        val target = resolveStageFile(token) ?: return null
        if (!target.isFile) return null
        return try {
            target.readText(Charsets.UTF_8)
        } finally {
            target.delete()
        }
    }

    fun clearPendingExport(token: String?) {
        if (token.isNullOrBlank()) return
        resolveStageFile(token)?.delete()
    }

    /** 将创建/编辑歌单期间暂选的封面写入缓存并返回轻量令牌，防止系统选图期间 Activity 重建丢图。 */
    fun stageDraftCover(cover: PlaylistCoverImage): String {
        val (validated, _) = PlaylistCoverValidator.validate(cover)
        exportStageDir.mkdirs()
        val token = "cover-${UUID.randomUUID()}.json"
        File(exportStageDir, token).writeText(PlaylistCoverValidator.toJson(validated).toString(), Charsets.UTF_8)
        return token
    }

    fun readDraftCover(token: String?): PlaylistCoverImage? {
        if (token.isNullOrBlank()) return null
        val target = resolveStageFile(token) ?: return null
        if (!target.isFile) return null
        return runCatching {
            PlaylistCoverValidator.validateJson(JSONObject(target.readText(Charsets.UTF_8))).first
        }.getOrNull()
    }

    fun clearDraftCover(token: String?) {
        if (token.isNullOrBlank()) return
        resolveStageFile(token)?.delete()
    }

    private fun resolveStageFile(token: String): File? {
        if (token.isBlank() || '/' in token || '\\' in token || ".." in token) return null
        return File(exportStageDir, token)
    }

    private fun writeAtomic(bytes: ByteArray) {
        filesDir.mkdirs()
        val target = file.baseFile
        val tmp = File(filesDir, ".playlists.${UUID.randomUUID()}.tmp")
        try {
            FileOutputStream(tmp).use { out ->
                out.write(bytes)
                out.fd.sync()
            }
            try {
                Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
            } catch (_: AtomicMoveNotSupportedException) {
                Files.move(tmp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
            }
            File(filesDir, "playlists.json.bak").delete()
            File(filesDir, "playlists.json.new").delete()
        } catch (e: Exception) {
            tmp.delete()
            throw e
        }
    }
}
