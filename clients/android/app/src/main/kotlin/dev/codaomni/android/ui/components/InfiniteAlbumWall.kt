// Android 无限二维 1:1 纯直角零缝隙错行唱片墙：120fps 全向惯性拖拽、自动缓慢巡航与纯封面美学。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.codaomni.shared.AlbumItemModel
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

const val ALBUM_WALL_ROW_STAGGER_RATIO = 0.38196601125
private const val EXPLORE_REGION_SPAN = 4

private data class VisibleAlbumWallTile(
    val key: WallCell,
    val worldX: Float,
    val worldY: Float,
    val sizePx: Float,
    val sizeDp: Dp,
    val album: AlbumItemModel,
)

private class WallMotionState {
    var pressed: WallCell? = null
    var velX: Float = 0f
    var velY: Float = 0f
    var driftDirX: Float = 0.848f
    var driftDirY: Float = 0.530f
    var driftFactor: Float = 0.75f
    var isPointerDown: Boolean = false
    var isDragging: Boolean = false
    var inertiaActive: Boolean = false
    var lastInteractEndNanos: Long = 0L
}

private val ALBUM_WALL_SEAM_DARK = Color(0x16FFFFFF)
private val ALBUM_WALL_SEAM_LIGHT = Color(0x12000000)

/** 计算第 row 行的确定性黄金比例水平错行偏移（px），还原实体唱片墙有机错缝。 */
fun computeAlbumWallRowOffsetPx(row: Int, seed: Int, tileSizePx: Float): Float {
    val raw = row * ALBUM_WALL_ROW_STAGGER_RATIO + seed * 0.2718281828
    val frac = raw - floor(raw)
    return (frac * tileSizePx).toFloat()
}

/** 二维互质晶格映射：保证任意相邻水平与错行上下接触的 1:1 封面在池大小 ≥ 12 时零重复。 */
fun resolveAlbumWallIndex(row: Int, col: Int, seed: Int, itemCount: Int): Int {
    if (itemCount <= 1) return 0
    val baseOffset = positiveMod(
        ((mixWallHash(seed, 0x51F2A9, 1, 7).toLong() and 0xFFFFFFFFL) % itemCount.toLong()).toInt().toLong(),
        itemCount,
    )
    val colStep = findCoprimeWallStep(
        itemCount,
        (((mixWallHash(seed, 19, 3, 11).toLong() and 0xFFFFFFFFL) % max(1, itemCount).toLong()).toInt()) or 1,
    )
    val rowMultiplier = pickRowMultiplier(itemCount, seed)
    val rowStep = positiveMod(rowMultiplier.toLong() * colStep.toLong(), itemCount)
    val raw = baseOffset.toLong() + col.toLong() * colStep.toLong() + row.toLong() * rowStep.toLong()
    return positiveMod(raw, itemCount)
}

/** 严格区分轻点与拖拽：拖动过、最远移动超阈值、起止位移超阈值或用于急停高速滑行的触控均不打开专辑。 */
fun shouldTreatWallGestureAsClick(
    wasDragging: Boolean,
    stoppedFastGlide: Boolean,
    totalDragPx: Float,
    downX: Float,
    downY: Float,
    upX: Float,
    upY: Float,
    thresholdPx: Float,
): Boolean {
    if (wasDragging || stoppedFastGlide || totalDragPx >= thresholdPx) return false
    val dx = upX - downX
    val dy = upY - downY
    return dx * dx + dy * dy < thresholdPx * thresholdPx
}

/** 按最近一次拖拽或惯性滑行速度归一化自动缓慢漂移方向；速度过低时保留原方向。 */
fun computeWallDriftDirection(
    vx: Float,
    vy: Float,
    fallbackX: Float,
    fallbackY: Float,
    minSpeedPx: Float = 20f,
): Pair<Float, Float> {
    val speed = hypot(vx.toDouble(), vy.toDouble()).toFloat()
    return if (speed > minSpeedPx) (vx / speed) to (vy / speed) else fallbackX to fallbackY
}

private fun pickRowMultiplier(count: Int, seed: Int): Int {
    if (count <= 3) return 1
    if (count <= 6) return 2
    val span = max(1, count - 5)
    val preferred = 3 + ((mixWallHash(seed, 31, 7, 13).toLong() and 0xFFFFFFFFL) % span.toLong()).toInt()
    for (tries in 0 until count) {
        val k = 3 + ((preferred - 3 + tries) % span)
        val dbl = (2 * k) % count
        if (dbl != 0 && dbl != 1 && dbl != count - 1) return k
    }
    return min(4, count - 2)
}

private fun findCoprimeWallStep(count: Int, candidate: Int): Int {
    if (count <= 2) return 1
    var step = positiveMod(candidate.toLong(), count).coerceIn(1, count - 1)
    for (tries in 0 until count) {
        if (wallGcd(step, count) == 1) return step
        step = (step + 1) % count
        if (step == 0) step = 1
    }
    return 1
}

private fun wallGcd(a0: Int, b0: Int): Int {
    var a = a0
    var b = b0
    while (b != 0) {
        val next = a % b
        a = b
        b = next
    }
    return a
}

private fun positiveMod(value: Long, mod: Int): Int {
    val r = (value % mod.toLong()).toInt()
    return if (r < 0) r + mod else r
}

private fun floorDiv(a: Int, b: Int): Int = floor(a.toDouble() / b.toDouble()).toInt()

private fun mixWallHash(x: Int, y: Int, i: Int, seed: Int): Int {
    var h = x * 374761393 + y * 668265263 + i * -2048144777 + seed * -1028477379
    h = h xor (h ushr 13)
    h *= 1274126177
    h = h xor (h ushr 16)
    return h
}

/** 全幅通顶通边无限二维 1:1 纯直角零缝隙错行唱片墙（纯封面零文字遮挡，轻点直达专辑详情）。 */
@Composable
fun InfiniteAlbumWall(
    albums: List<AlbumItemModel>,
    layoutSeed: Int,
    isLight: Boolean,
    onAlbumClick: (AlbumItemModel) -> Unit,
    onExploreMore: () -> Unit,
    modifier: Modifier = Modifier,
    position: AlbumWallPosition = remember(layoutSeed) { AlbumWallPosition() },
    paused: Boolean = false,
) {
    if (albums.isEmpty()) return

    val density = LocalDensity.current
    val notifyBackdrop = LocalBackdropScrollNotifier.current
    val latestAlbums by rememberUpdatedState(albums)
    val latestOnAlbumClick by rememberUpdatedState(onAlbumClick)
    val latestOnExploreMore by rememberUpdatedState(onExploreMore)

    BoxWithConstraints(modifier = modifier.fillMaxSize().clipToBounds()) {
        val tileDp = if (maxWidth >= 600.dp) 156.dp else 130.dp
        val viewportWidthPx = with(density) { maxWidth.toPx() }
        val viewportHeightPx = with(density) { maxHeight.toPx() }
        val tilePx = with(density) { tileDp.toPx() }
        val overscanPx = with(density) { 210.dp.toPx() }
        val rowCount = kotlin.math.ceil(viewportHeightPx / tilePx).toInt() + 1
        val dragThresholdPx = with(density) { 8.dp.toPx() }
        val driftSpeedPx = with(density) { 15.dp.toPx() }
        val fastGlideBrakePx = with(density) { 110.dp.toPx() }
        val initialCamX = with(density) { 28.dp.toPx() }
        val initialCamY = with(density) { (-112).dp.toPx() }

        val camX = remember(layoutSeed) { mutableFloatStateOf(position.x ?: initialCamX) }
        val camY = remember(layoutSeed) { mutableFloatStateOf(position.y ?: initialCamY) }
        val motion = remember(layoutSeed, viewportWidthPx, viewportHeightPx) { WallMotionState() }
        val assignedAlbums = position.assignments
        val visitedRegions = remember(layoutSeed) { HashSet<Long>() }
        var visitedRegionCounter by remember(layoutSeed) { mutableIntStateOf(0) }
        val edges = remember(layoutSeed, rowCount) { IntArray(2 * rowCount + 2) { Int.MIN_VALUE } }
        var visibleTiles by remember(layoutSeed) { mutableStateOf<List<VisibleAlbumWallTile>>(emptyList()) }

        fun syncVisibleTiles(force: Boolean) {
            val pool = latestAlbums
            if (pool.isEmpty() || viewportWidthPx <= 1f || viewportHeightPx <= 1f) return
            val cxNow = camX.floatValue
            val cyNow = camY.floatValue
            position.x = cxNow
            position.y = cyNow
            val first = floor(cyNow / tilePx).toInt()
            val last = kotlin.math.ceil((cyNow + viewportHeightPx) / tilePx).toInt() - 1
            var changed = force || edges[0] != first || edges[1] != last
            edges[0] = first
            edges[1] = last
            for (row in first..last) {
                val left = cxNow - computeAlbumWallRowOffsetPx(row, layoutSeed, tilePx)
                val start = floor(left / tilePx).toInt()
                val end = kotlin.math.ceil((left + viewportWidthPx) / tilePx).toInt() - 1
                val index = 2 + 2 * (row - first)
                if (edges[index] != start || edges[index + 1] != end) changed = true
                edges[index] = start
                edges[index + 1] = end
            }
            if (!changed) return
            val cells = buildList {
                for (row in first..last) {
                    val index = 2 + 2 * (row - first)
                    for (col in edges[index]..edges[index + 1]) add(WallCell(row, col))
                }
            }
            val visible = assignedAlbums.assign(cells, pool, layoutSeed, motion.pressed)
            val minRow = floor((cyNow - overscanPx) / tilePx).toInt()
            val maxRow = floor((cyNow + viewportHeightPx + overscanPx) / tilePx).toInt()
            val next = ArrayList<VisibleAlbumWallTile>(48)
            var newlyVisited = 0

            for (row in minRow..maxRow) {
                val rowOffset = computeAlbumWallRowOffsetPx(row, layoutSeed, tilePx)
                val minCol = floor((cxNow - overscanPx - rowOffset) / tilePx).toInt()
                val maxCol = floor((cxNow + viewportWidthPx + overscanPx - rowOffset) / tilePx).toInt()
                val wy = row * tilePx
                val ry = floorDiv(row, EXPLORE_REGION_SPAN)

                for (col in minCol..maxCol) {
                    val regionKey = (floorDiv(col, EXPLORE_REGION_SPAN).toLong() shl 32) xor (ry.toLong() and 0xFFFFFFFFL)
                    if (visitedRegions.add(regionKey)) newlyVisited++
                    val wx = col * tilePx + rowOffset
                    val tileKey = WallCell(row, col)
                    val album = visible[tileKey] ?: pool[resolveAlbumWallIndex(row, col, layoutSeed, pool.size)]
                    next.add(
                        VisibleAlbumWallTile(
                            key = tileKey,
                            worldX = wx,
                            worldY = wy,
                            sizePx = tilePx,
                            sizeDp = tileDp,
                            album = album,
                        ),
                    )
                }
            }
            visibleTiles = next

            if (newlyVisited > 0) {
                visitedRegionCounter += newlyVisited
                if (visitedRegionCounter >= 3) {
                    visitedRegionCounter = 0
                    latestOnExploreMore()
                }
            }
        }

        fun findAlbumAtViewport(vx: Float, vy: Float): VisibleAlbumWallTile? {
            val wx = vx + camX.floatValue
            val wy = vy + camY.floatValue
            return visibleTiles.firstOrNull { t ->
                wx >= t.worldX && wx <= t.worldX + t.sizePx &&
                    wy >= t.worldY && wy <= t.worldY + t.sizePx
            }
        }

        LaunchedEffect(layoutSeed, albums, viewportWidthPx, viewportHeightPx) {
            syncVisibleTiles(force = true)
        }

        // 单一 VSync 帧循环：驱动 120fps 指数阻尼惯性滑行与顺手势自动缓慢巡航，离页自动取消零后台开销
        val animateWall = LocalMotion.current && !paused
        LaunchedEffect(layoutSeed, viewportWidthPx, viewportHeightPx, animateWall) {
            if (!animateWall) return@LaunchedEffect
            var lastNanos = 0L
            var lastBackdropNanos = 0L
            while (true) {
                withFrameNanos { now ->
                    if (lastNanos == 0L) {
                        lastNanos = now
                        return@withFrameNanos
                    }
                    val dt = ((now - lastNanos) / 1_000_000_000f).coerceIn(0.001f, 0.05f)
                    lastNanos = now

                    var moved = false
                    if (motion.inertiaActive && !motion.isPointerDown) {
                        camX.floatValue += motion.velX * dt
                        camY.floatValue += motion.velY * dt
                        val damp = exp(-3.6 * dt).toFloat()
                        motion.velX *= damp
                        motion.velY *= damp
                        moved = true

                        val speed = hypot(motion.velX.toDouble(), motion.velY.toDouble()).toFloat()
                        if (speed < driftSpeedPx * 1.2f) {
                            val (dx, dy) = computeWallDriftDirection(
                                motion.velX,
                                motion.velY,
                                motion.driftDirX,
                                motion.driftDirY,
                                minSpeedPx = 10f,
                            )
                            motion.driftDirX = dx
                            motion.driftDirY = dy
                            motion.velX = 0f
                            motion.velY = 0f
                            motion.inertiaActive = false
                            motion.driftFactor = 1f
                        }
                    } else if (!motion.isPointerDown) {
                        val idleSec = (now - motion.lastInteractEndNanos) / 1_000_000_000f
                        val target = if (idleSec >= 0.7f) 1f else 0f
                        motion.driftFactor += (target - motion.driftFactor) * (1f - exp(-3.0 * dt).toFloat())
                        if (motion.driftFactor > 0.005f) {
                            camX.floatValue += motion.driftDirX * driftSpeedPx * motion.driftFactor * dt
                            camY.floatValue += motion.driftDirY * driftSpeedPx * motion.driftFactor * dt
                            moved = true
                        }
                    }

                    if (moved) {
                        syncVisibleTiles(force = false)
                        if (now - lastBackdropNanos >= 55_000_000L) {
                            lastBackdropNanos = now
                            notifyBackdrop?.invoke()
                        }
                    }
                }
            }
        }

        val fallbackBg = if (isLight) Color(0xFFE9EBF0) else Color(0xFF14151A)
        val seamColor = if (isLight) ALBUM_WALL_SEAM_LIGHT else ALBUM_WALL_SEAM_DARK

        Box(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(layoutSeed, viewportWidthPx, viewportHeightPx, tilePx) {
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        val downPos = down.position
                        val pressedAlbum = findAlbumAtViewport(downPos.x, downPos.y)
                        motion.pressed = pressedAlbum?.key
                        val prevSpeed = hypot(motion.velX.toDouble(), motion.velY.toDouble()).toFloat()
                        val stoppedFastGlide = motion.inertiaActive && prevSpeed > fastGlideBrakePx

                        motion.isPointerDown = true
                        motion.isDragging = false
                        motion.inertiaActive = false
                        motion.driftFactor = 0f
                        motion.velX = 0f
                        motion.velY = 0f

                        val tracker = VelocityTracker()
                        tracker.addPosition(down.uptimeMillis, downPos)
                        var totalDist = 0f
                        var lastPos = downPos
                        var wasDragging = false

                        while (true) {
                            val event = awaitPointerEvent()
                            val change = event.changes.firstOrNull { it.id == down.id } ?: event.changes.first()
                            if (!change.pressed) {
                                lastPos = change.position
                                break
                            }
                            val delta = change.positionChange()
                            if (delta.x != 0f || delta.y != 0f) {
                                lastPos = change.position
                                totalDist = max(totalDist, (lastPos - downPos).getDistance())
                                tracker.addPosition(change.uptimeMillis, lastPos)

                                if (!wasDragging && totalDist >= dragThresholdPx) {
                                    wasDragging = true
                                    motion.isDragging = true
                                }
                                if (wasDragging) {
                                    change.consume()
                                    camX.floatValue -= delta.x
                                    camY.floatValue -= delta.y
                                    syncVisibleTiles(force = false)
                                }
                            }
                        }

                        val rawVel = tracker.calculateVelocity()
                        val releaseVx = (-rawVel.x).coerceIn(-4200f, 4200f)
                        val releaseVy = (-rawVel.y).coerceIn(-4200f, 4200f)
                        motion.pressed = null
                        motion.isPointerDown = false
                        motion.isDragging = false
                        motion.lastInteractEndNanos = System.nanoTime()

                        if (shouldTreatWallGestureAsClick(
                                wasDragging = wasDragging,
                                stoppedFastGlide = stoppedFastGlide,
                                totalDragPx = totalDist,
                                downX = downPos.x,
                                downY = downPos.y,
                                upX = lastPos.x,
                                upY = lastPos.y,
                                thresholdPx = dragThresholdPx,
                            )
                        ) {
                            val releaseAlbum = findAlbumAtViewport(lastPos.x, lastPos.y)
                            if (releaseAlbum != null && pressedAlbum != null && releaseAlbum.key == pressedAlbum.key) {
                                latestOnAlbumClick(pressedAlbum.album)
                            }
                        } else if (wasDragging) {
                            val speed = hypot(releaseVx.toDouble(), releaseVy.toDouble()).toFloat()
                            if (speed > 65f) {
                                val (dx, dy) = computeWallDriftDirection(releaseVx, releaseVy, motion.driftDirX, motion.driftDirY)
                                motion.driftDirX = dx
                                motion.driftDirY = dy
                                motion.velX = releaseVx
                                motion.velY = releaseVy
                                motion.inertiaActive = true
                            } else {
                                val (dx, dy) = computeWallDriftDirection(
                                    -(lastPos.x - downPos.x) * 4f,
                                    -(lastPos.y - downPos.y) * 4f,
                                    motion.driftDirX,
                                    motion.driftDirY,
                                )
                                motion.driftDirX = dx
                                motion.driftDirY = dy
                            }
                        }
                        notifyBackdrop?.invoke()
                    }
                },
        ) {
            // 单一 GPU 世界图层：整面唱片墙合并为一个矩阵平移，零逐帧重组与重排
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        translationX = -camX.floatValue
                        translationY = -camY.floatValue
                    },
            ) {
                for (tile in visibleTiles) {
                    key(tile.key) {
                        AlbumWallTile(tile = tile, fallbackBg = fallbackBg, seamColor = seamColor)
                    }
                }
            }
        }
    }
}

@Composable
private fun AlbumWallTile(
    tile: VisibleAlbumWallTile,
    fallbackBg: Color,
    seamColor: Color,
) {
    val album = tile.album
    val thumb = rememberCachedArtwork(album.coverUrl, album.albumKey, 156, wall = true)

    Box(
        modifier = Modifier
            .graphicsLayer {
                translationX = tile.worldX
                translationY = tile.worldY
            }
            .size(tile.sizeDp)
            .background(fallbackBg, RectangleShape)
            .border(0.5.dp, seamColor, RectangleShape)
            .clipToBounds(),
    ) {
        if (thumb != null) {
            Image(
                bitmap = thumb,
                contentDescription = album.name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}
