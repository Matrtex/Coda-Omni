// Android 无限二维唱片墙错行排布、邻域无重映射、真实专辑准入过滤与点击/拖拽分离单元测试。

package dev.codaomni.android.ui.components

import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class InfiniteAlbumWallTest {
    @Test
    fun albumWallRowOffsetStaggersAdjacentRowsAndSupportsNegativeRows() {
        val tileSize = 150f
        val off0 = computeAlbumWallRowOffsetPx(0, seed = 0, tileSizePx = tileSize)
        val off1 = computeAlbumWallRowOffsetPx(1, seed = 0, tileSizePx = tileSize)
        val offNeg = computeAlbumWallRowOffsetPx(-1, seed = 0, tileSizePx = tileSize)
        assertTrue(off0 in 0f..tileSize)
        assertTrue(off1 in 0f..tileSize)
        assertTrue(offNeg in 0f..tileSize)
        assertTrue("相邻行水平错缝应明显错开", abs(off1 - off0) > 20f)
    }

    @Test
    fun albumWallLatticeHasZeroAdjacentOrStaggeredDuplicates() {
        val poolSize = 24
        for (r in -3..3) {
            for (c in -3..3) {
                val cur = resolveAlbumWallIndex(r, c, seed = 2, itemCount = poolSize)
                assertFalse(cur == resolveAlbumWallIndex(r, c + 1, seed = 2, itemCount = poolSize))
                assertFalse(cur == resolveAlbumWallIndex(r + 1, c - 1, seed = 2, itemCount = poolSize))
                assertFalse(cur == resolveAlbumWallIndex(r + 1, c, seed = 2, itemCount = poolSize))
                assertFalse(cur == resolveAlbumWallIndex(r + 1, c + 1, seed = 2, itemCount = poolSize))
            }
        }
    }

    @Test
    fun realAlbumFilterEliminatesPersonalPlaylistsUgcAndDuplicateCovers() {
        val candidates = listOf(
            AlbumItemModel("al-1", "apple", "Random Access Memories", "Daft Punk", "https://img.test/ram.jpg?w=300"),
            AlbumItemModel("al-dup", "qq", "Random Access Memories", "Daft Punk", "https://img.test/ram.jpg?w=600"),
            AlbumItemModel("pl-1", "netease", "深夜emo个人私藏歌单合集", "某网友", "https://img.test/ugc.jpg"),
            AlbumItemModel("dj-1", "kugou", "2026抖音热歌车载DJ串烧", "群星", "https://img.test/dj.jpg"),
            AlbumItemModel("rad-1", "netease", "睡前助眠白噪音电台", "播客主播", "https://img.test/radio.jpg"),
            AlbumItemModel("", "netease", "缺少真实专辑ID", "歌手A", "https://img.test/noid.jpg"),
        )
        val clean = AlbumWallFilter.filterRealAlbums(candidates)
        assertEquals(1, clean.size)
        assertEquals("al-1", clean[0].id)

        val validSong = SongModel(
            id = "s-1",
            sourceId = "apple",
            title = "Instant Crush",
            artistText = "Daft Punk",
            albumName = "Random Access Memories",
            albumId = "al-1",
            coverUrl = "https://img.test/ram.jpg",
        )
        assertNotNull(AlbumWallFilter.extractRealAlbumFromSong(validSong))

        val noAlbumSong = SongModel(
            id = "s-2",
            sourceId = "netease",
            title = "未知来源单曲",
            artistText = "歌手B",
            albumName = "",
            albumId = "",
            coverUrl = "https://img.test/single.jpg",
        )
        assertNull(AlbumWallFilter.extractRealAlbumFromSong(noAlbumSong))
    }

    @Test
    fun clickVsDragSeparationMatchesStrictRules() {
        assertTrue(
            shouldTreatWallGestureAsClick(
                wasDragging = false,
                stoppedFastGlide = false,
                totalDragPx = 3f,
                downX = 100f,
                downY = 100f,
                upX = 102f,
                upY = 101f,
                thresholdPx = 16f,
            ),
        )
        assertFalse(
            shouldTreatWallGestureAsClick(
                wasDragging = true,
                stoppedFastGlide = false,
                totalDragPx = 80f,
                downX = 100f,
                downY = 100f,
                upX = 180f,
                upY = 110f,
                thresholdPx = 16f,
            ),
        )
        assertFalse(
            shouldTreatWallGestureAsClick(
                wasDragging = false,
                stoppedFastGlide = false,
                totalDragPx = 32f,
                downX = 100f,
                downY = 100f,
                upX = 100f,
                upY = 100f,
                thresholdPx = 16f,
            ),
        )
        assertFalse(
            shouldTreatWallGestureAsClick(
                wasDragging = false,
                stoppedFastGlide = true,
                totalDragPx = 0f,
                downX = 100f,
                downY = 100f,
                upX = 100f,
                upY = 100f,
                thresholdPx = 16f,
            ),
        )
    }

    @Test
    fun driftDirectionNormalizesReleaseVelocityAndFallsBackWhenSlow() {
        val (dx, dy) = computeWallDriftDirection(300f, 400f, 1f, 0f)
        assertTrue(abs(dx - 0.6f) < 0.001f && abs(dy - 0.8f) < 0.001f)

        val (fx, fy) = computeWallDriftDirection(5f, 3f, 0.848f, 0.530f)
        assertEquals(0.848f, fx, 0.0001f)
        assertEquals(0.530f, fy, 0.0001f)
    }

    private fun records(count: Int) = List(count) {
        AlbumItemModel("$it", "demo", "专辑$it", "歌手$it", "https://img.test/$it.jpg")
    }

    @Test
    fun equivalentProxyCoversAndCrossPlatformEditionsShareOneTile() {
        val original = records(1).first()
        val mirror = original.copy(id = "x", sourceId = "other", name = " 专辑0 ", coverUrl = "https://other.test/x")
        val proxy = original.copy(id = "y", name = "另一张",
            coverUrl = "/api/proxy/image?url=http%3A%2F%2Fimg.test%2F0.jpg%3Fw%3D500&size=300")
        assertEquals(listOf(original), AlbumWallFilter.filterRealAlbums(listOf(original, mirror, proxy)))
    }

    @Test
    fun fullViewportKeepsOverlappingSlotsAcrossMotionAndLateSources() {
        val wall = WallAssignments()
        fun cells(left: Int) = (-3..3).flatMap { r -> (left until left + 9).map { c -> WallCell(r, c) } }
        val pool = records(64)
        val first = wall.assign(cells(-4), pool, 5, null)
        assertEquals(63, first.values.distinct().size)
        val next = wall.assign(cells(-3), records(96).reversed(), 5, null)
        assertEquals(63, next.values.distinct().size)
        next.keys.intersect(first.keys).forEach { assertEquals(first[it], next[it]) }
    }

    @Test(timeout = 2000)
    fun smallPoolMayRepeatButFillingItPreservesThePressedCard() {
        val slots = (0..18).map { WallCell(-1, it) }
        val wall = WallAssignments()
        val before = wall.assign(slots, records(1), 0, null)
        assertEquals(1, before.values.distinct().size)
        val after = wall.assign(slots, records(20), 0, slots.last())
        assertEquals(before[slots.last()], after[slots.last()])
        assertEquals(19, after.values.distinct().size)
        val mirror = records(20).map { it.copy(sourceId = "mirror") }
        val pinned = wall.assign(slots, mirror, 0, slots.last())
        assertEquals(before[slots.last()], pinned[slots.last()])
        assertEquals(19, pinned.values.distinctBy { it.coverUrl }.size)
    }
}
