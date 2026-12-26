// 私有 JSON 文件串行原子写入，保存成功后才在界面发布新歌单。
package dev.codaomni.android

import android.content.Context
import android.util.AtomicFile
import androidx.compose.runtime.*
import dev.codaomni.shared.LocalPlaylist
import dev.codaomni.shared.PlaylistJson
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.*
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

internal class PlaylistStore(context: Context, private val scope: CoroutineScope, val notify: (String) -> Unit) {
    private val file = AtomicFile(context.filesDir.resolve("playlists.json"))
    private val mutex = Mutex()
    var lists by mutableStateOf(emptyList<LocalPlaylist>())
        private set
    var ready by mutableStateOf(false)
        private set
    var open by mutableStateOf(false)
    var selected by mutableStateOf<String?>(null)
    var adding by mutableStateOf<SongModel?>(null)
    var actions by mutableStateOf<SongModel?>(null)

    init {
        scope.launch {
            try {
                lists = withContext(Dispatchers.IO) {
                    try {
                        PlaylistJson.decode(file.readFully().decodeToString(throwOnInvalidSequence = true), true)
                    } catch (_: java.io.FileNotFoundException) {
                        check(!file.baseFile.exists())
                        emptyList()
                    }
                }
                ready = true
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                notify("本地歌单文件损坏，已保留原件并暂停写入")
            }
        }
    }

    fun edit(message: String = "", change: (List<LocalPlaylist>) -> List<LocalPlaylist>) {
        scope.launch {
            mutex.withLock {
                if (!ready) return@withLock notify("本地歌单暂不可写")
                val updated = change(lists)
                if (updated == lists) return@withLock notify("没有新增内容")
                try {
                    withContext(Dispatchers.IO) {
                        val json = PlaylistJson.encode(updated, true)
                        val stream = file.startWrite()
                        try {
                            stream.write(json.toByteArray())
                            file.finishWrite(stream)
                        } catch (e: Exception) {
                            file.failWrite(stream)
                            throw e
                        }
                    }
                    lists = updated
                    if (message.isNotEmpty()) notify(message)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    notify("保存歌单失败，请检查剩余空间")
                }
            }
        }
    }
}
