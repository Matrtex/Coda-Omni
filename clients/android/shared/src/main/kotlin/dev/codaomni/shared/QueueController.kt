// Android 与 Wear OS 共享的播放队列状态机（顺序/列表循环/单曲循环/随机，含下一首插播与单曲移除）。

package dev.codaomni.shared

import kotlin.random.Random

class QueueController(private val waitForPlayback: Boolean = false) {
    private val history = mutableListOf<String>()
    private var historyIndex = -1
    private val pending = mutableListOf<String>()
    private var confirmed = false
    private var tracks: List<SongModel> = emptyList()
    private var cursor: Int = -1
    var loopMode: LoopMode = LoopMode.REPEAT_ALL
        set(value) {
            if (value == field) return
            field = value
            history.clear()
            historyIndex = -1
            if (confirmed) confirmPlayback()
        }

    val canAutoSkip: Boolean
        get() = tracks.size > 1 && loopMode != LoopMode.REPEAT_ONE &&
            (loopMode != LoopMode.SEQUENCE || cursor < tracks.lastIndex)

    /** 以歌曲键而非列表下标记录，拖动不会改变历史指向。 */
    fun confirmPlayback() {
        val key = currentSong?.songKey ?: return
        confirmed = true
        if (loopMode != LoopMode.SHUFFLE || history.getOrNull(historyIndex) == key) return
        history.subList(historyIndex + 1, history.size).clear()
        history.add(key)
        if (history.size > 200) history.removeAt(0)
        historyIndex = history.lastIndex
    }

    private fun select(index: Int): SongModel? {
        cursor = index
        confirmed = false
        pending.remove(currentSong?.songKey)
        if (!waitForPlayback) confirmPlayback()
        return currentSong
    }

    fun selectIndex(index: Int): SongModel? = if (index in tracks.indices) select(index) else null

    private fun stepHistory(direction: Int): SongModel? {
        var next = historyIndex
        if (direction > 0 || history.getOrNull(next) == currentSong?.songKey) next += direction
        while (next in history.indices) {
            val index = tracks.indexOfFirst { it.songKey == history[next] }
            if (index >= 0 && index != cursor) {
                historyIndex = next
                return select(index)
            }
            next += direction
        }
        return null
    }

    val currentSong: SongModel?
        get() = tracks.getOrNull(cursor)

    val currentIndex: Int
        get() = cursor

    val allTracks: List<SongModel>
        get() = tracks

    fun setQueue(songs: List<SongModel>, startIndex: Int = 0) {
        clear()
        tracks = songs.toList()
        if (tracks.isNotEmpty()) select(startIndex.coerceIn(0, tracks.lastIndex))
    }

    /** 将指定曲目插入当前播放项之后作为下一首；若队列为空则直接置为首曲。 */
    fun enqueueNext(song: SongModel): Int {
        if (tracks.isEmpty()) {
            tracks = listOf(song)
            select(0)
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
        pending.remove(song.songKey)
        pending.add(0, song.songKey)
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
            select(0)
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
        val key = list.removeAt(index).songKey
        pending.remove(key)
        for (i in history.indices.reversed()) {
            if (history[i] == key) {
                history.removeAt(i)
                if (i <= historyIndex) historyIndex--
            }
        }
        val wasCurrent = index == cursor
        if (list.isEmpty()) {
            clear()
            return null
        }
        if (index < cursor) {
            cursor -= 1
        } else if (index == cursor) {
            cursor = cursor.coerceAtMost(list.lastIndex)
        }
        tracks = list
        if (wasCurrent) select(cursor)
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
        pending.clear()
        history.clear()
        historyIndex = -1
        confirmed = false
        tracks = emptyList()
        cursor = -1
    }

    fun peekNext(): SongModel? {
        if (!canAutoSkip) return null
        if (loopMode == LoopMode.SHUFFLE) {
            val key = pending.firstOrNull() ?: history.getOrNull(historyIndex + 1) ?: return null
            return tracks.firstOrNull { it.songKey == key }
        }
        return tracks.getOrNull(cursor + 1) ?: tracks.firstOrNull()
    }

    fun moveNext(manual: Boolean = true): SongModel? {
        if (tracks.isEmpty()) return null
        if (loopMode == LoopMode.REPEAT_ONE && !manual) return currentSong
        if (loopMode == LoopMode.SHUFFLE && tracks.size > 1) {
            val inserted = pending.firstOrNull()
            if (inserted != null) {
                val index = tracks.indexOfFirst { it.songKey == inserted }
                if (index >= 0) return select(index)
            }
            stepHistory(1)?.let { return it }
            val next = Random.nextInt(tracks.size - 1)
            return select(if (next >= cursor) next + 1 else next)
        }
        if (cursor < tracks.lastIndex) return select(cursor + 1)
        if (loopMode == LoopMode.REPEAT_ALL || loopMode == LoopMode.REPEAT_ONE) return select(0)
        return null
    }

    fun movePrevious(): SongModel? {
        if (tracks.isEmpty()) return null
        if (loopMode == LoopMode.SHUFFLE) return stepHistory(-1)
        return select(if (cursor > 0) cursor - 1 else tracks.lastIndex)
    }
}
