// Android 与 Wear OS 共享的播放队列状态机（顺序/列表循环/单曲循环/随机，含下一首插播与单曲移除）。

package dev.codaomni.shared

import kotlin.random.Random

class QueueController {
    private var tracks: List<SongModel> = emptyList()
    private var cursor: Int = -1
    var loopMode: LoopMode = LoopMode.REPEAT_ALL

    val currentSong: SongModel?
        get() = tracks.getOrNull(cursor)

    val currentIndex: Int
        get() = cursor

    val allTracks: List<SongModel>
        get() = tracks

    fun setQueue(songs: List<SongModel>, startIndex: Int = 0) {
        tracks = songs.toList()
        cursor = if (tracks.isEmpty()) -1 else startIndex.coerceIn(0, tracks.lastIndex)
    }

    /** 将指定曲目插入当前播放项之后作为下一首；若队列为空则直接置为首曲。 */
    fun enqueueNext(song: SongModel): Int {
        if (tracks.isEmpty()) {
            tracks = listOf(song)
            cursor = 0
            return 0
        }
        val list = tracks.toMutableList()
        val existingIdx = list.indexOfFirst { it.songKey == song.songKey }
        if (existingIdx == cursor) {
            return cursor
        }
        if (existingIdx >= 0) {
            list.removeAt(existingIdx)
            if (existingIdx < cursor) {
                cursor -= 1
            }
        }
        val insertIdx = (cursor + 1).coerceIn(0, list.size)
        list.add(insertIdx, song)
        tracks = list
        return insertIdx
    }

    /** 追加曲目到队尾（已存在同 songKey 时保持原位不重复添加）。 */
    fun appendPage(songs: List<SongModel>) {
        val seen = tracks.mapTo(hashSetOf()) { it.songKey }
        tracks = tracks + songs.filter { seen.add(it.songKey) }
        if (cursor < 0 && tracks.isNotEmpty()) cursor = 0
    }

    fun addToQueue(song: SongModel): Int {
        if (tracks.isEmpty()) {
            tracks = listOf(song)
            cursor = 0
            return 0
        }
        val existingIdx = tracks.indexOfFirst { it.songKey == song.songKey }
        if (existingIdx >= 0) return existingIdx
        val list = tracks.toMutableList()
        list.add(song)
        tracks = list
        return list.lastIndex
    }

    /** 移除指定索引曲目并安全维护游标，返回移除后的当前曲目。 */
    fun removeAt(index: Int): SongModel? {
        if (index !in tracks.indices) return currentSong
        val list = tracks.toMutableList()
        list.removeAt(index)
        if (list.isEmpty()) {
            tracks = emptyList()
            cursor = -1
            return null
        }
        if (index < cursor) {
            cursor -= 1
        } else if (index == cursor) {
            cursor = cursor.coerceAtMost(list.lastIndex)
        }
        tracks = list
        return currentSong
    }

    /** 拖动排序待播队列中的曲目，并精确维护当前播放游标（正在播放的歌曲不会中断）。 */
    fun moveItem(fromIndex: Int, toIndex: Int): Boolean {
        if (fromIndex !in tracks.indices || toIndex !in tracks.indices || fromIndex == toIndex) {
            return false
        }
        val list = tracks.toMutableList()
        val moved = list.removeAt(fromIndex)
        list.add(toIndex, moved)
        tracks = list
        cursor = when {
            cursor == fromIndex -> toIndex
            fromIndex < cursor && toIndex >= cursor -> cursor - 1
            fromIndex > cursor && toIndex <= cursor -> cursor + 1
            else -> cursor
        }
        return true
    }

    fun clear() {
        tracks = emptyList()
        cursor = -1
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
