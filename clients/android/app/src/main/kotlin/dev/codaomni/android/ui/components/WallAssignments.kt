// 先保留按下及仍在视口内的卡片，再从已去重的专辑池为新格点分配封面。
package dev.codaomni.android.ui.components

import dev.codaomni.shared.AlbumItemModel

internal data class WallCell(val row: Int, val col: Int)

private val AlbumItemModel.identity get() = if (id.isBlank()) "$name|$artistName" else albumKey

internal class WallAssignments {
    private var previous = emptyMap<WallCell, AlbumItemModel>()

    fun assign(
        cells: List<WallCell>,
        pool: List<AlbumItemModel>,
        seed: Int,
        pressed: WallCell?,
    ): Map<WallCell, AlbumItemModel> {
        if (pool.isEmpty()) return emptyMap()
        val pinned = pressed?.let { previous[it] }
        val available = if (pinned == null || pinned in pool) pool
        else AlbumWallFilter.filterRealAlbums(listOf(pinned) + pool)
        val byKey = available.associateBy { it.identity }
        val used = HashSet<String>()
        val result = mutableMapOf<WallCell, AlbumItemModel>()
        fun retain(cell: WallCell) {
            val old = previous[cell] ?: return
            val current = byKey[old.identity] ?: return
            if (used.add(current.identity)) result[cell] = current
        }
        if (pressed != null && pressed in cells) retain(pressed)
        cells.forEach(::retain)
        for (cell in cells) {
            if (cell in result) continue
            val start = resolveAlbumWallIndex(cell.row, cell.col, seed, available.size)
            val chosen = if (used.size >= available.size) available[start] else {
                available.indices.firstNotNullOfOrNull { step ->
                    available[(start + step) % available.size].takeIf { used.add(it.identity) }
                } ?: available[start]
            }
            result[cell] = chosen
        }
        previous = result
        return result
    }
}

class AlbumWallPosition {
    internal var x: Float? = null
    internal var y: Float? = null
    internal val assignments = WallAssignments()
}
