// 用曲目键校准队列索引，并在环形封面流中选择最近的目标槽位。
package dev.codaomni.android.ui.nowplaying

import dev.codaomni.shared.SongModel

internal fun selectedCoverIndex(queue: List<SongModel>, index: Int, key: String): Int {
    if (queue.getOrNull(index)?.songKey == key) return index
    return queue.indexOfFirst { it.songKey == key }.takeIf { it >= 0 } ?: index.coerceIn(0, queue.lastIndex)
}

internal fun nearestCoverSlot(current: Int, target: Int, count: Int): Int {
    if (count < 3) return target
    var delta = target - Math.floorMod(current, count)
    if (delta > count / 2) delta -= count
    if (delta < -count / 2) delta += count
    return current + delta
}
