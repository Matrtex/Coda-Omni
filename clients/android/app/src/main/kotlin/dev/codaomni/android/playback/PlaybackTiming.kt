// 记录播放时长并管理独立于切歌的睡眠倒计时。
package dev.codaomni.android.playback

import androidx.compose.runtime.*
import dev.codaomni.android.storage.AndroidLocalStore
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.*

internal class PlaybackTiming(
    private val scope: CoroutineScope,
    private val localStore: AndroidLocalStore?,
    private val showToast: (String) -> Unit,
    private val pause: () -> Unit,
) {
    private var sleepJob: Job? = null
    var sleepMinutesLeft by mutableIntStateOf(0)
        private set
    var sessionStartedMs = 0L
    val records = mutableStateListOf<ListeningRecordModel>().apply {
        localStore?.loadHistory()?.let { addAll(it) }
    }

    fun flushListeningRecord(currentSong: SongModel?) {
        val song = currentSong ?: return
        if (sessionStartedMs <= 0L) return
        val elapsed = System.currentTimeMillis() - sessionStartedMs
        sessionStartedMs = 0L
        if (elapsed >= 3000L) {
            records.add(
                0,
                ListeningRecordModel(song = song, playedAtMs = System.currentTimeMillis(), listenedMs = elapsed),
            )
            if (records.size > 120) records.removeRange(120, records.size)
            localStore?.saveHistory(records)
        }
    }

    fun cycleSleepTimer() {
        val presets = listOf(0, 15, 30, 60)
        val next = presets[(presets.indexOf(sleepMinutesLeft) + 1) % presets.size]
        sleepJob?.cancel()
        sleepMinutesLeft = next
        if (next > 0) {
            showToast("已开启 $next 分钟睡眠定时")
            sleepJob = scope.launch {
                while (sleepMinutesLeft > 0) {
                    delay(60_000L)
                    sleepMinutesLeft -= 1
                }
                pause()
            }
        } else {
            showToast("已关闭睡眠定时")
        }
    }
}
