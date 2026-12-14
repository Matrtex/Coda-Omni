// Android 与 Wear OS 共享的播放队列状态机（顺序/列表循环/单曲循环/随机）。

package dev.codaomni.shared

import kotlin.random.Random

class QueueController {
    private var tracks: List<SongModel> = emptyList()
    private var cursor: Int = -1
    var loopMode: LoopMode = LoopMode.REPEAT_ALL

    val currentSong: SongModel?
        get() = tracks.getOrNull(cursor)

    val allTracks: List<SongModel>
        get() = tracks

    fun setQueue(songs: List<SongModel>, startIndex: Int = 0) {
        tracks = songs.toList()
        cursor = if (tracks.isEmpty()) -1 else startIndex.coerceIn(0, tracks.lastIndex)
    }

    fun moveNext(manual: Boolean = true): SongModel? {
        if (tracks.isEmpty()) return null
        if (loopMode == LoopMode.REPEAT_ONE && !manual) return currentSong
        if (loopMode == LoopMode.SHUFFLE && tracks.size > 1) {
            var next = Random.nextInt(tracks.size)
            if (next == cursor) next = (cursor + 1) % tracks.size
            cursor = next
            return currentSong
        }
        if (cursor + 1 < tracks.size) {
            cursor++
            return currentSong
        }
        if (loopMode == LoopMode.REPEAT_ALL || loopMode == LoopMode.REPEAT_ONE) {
            cursor = 0
            return currentSong
        }
        return null
    }

    fun movePrevious(): SongModel? {
        if (tracks.isEmpty()) return null
        cursor = if (cursor > 0) cursor - 1 else tracks.lastIndex
        return currentSong
    }
}
