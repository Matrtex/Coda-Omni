// 复用 EasyTodo 0338a536 叠卡几何与可中断二阶弹簧，驱动账号叠卡的展收与反向连续运动。
package dev.codaomni.android.ui.components

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

internal const val DECK_REF_HEIGHT_DP = 44f
internal const val DECK_CARD_HEIGHT_DP = 63f
internal const val DECK_CARD_GAP_DP = 10f

internal val DECK_PEEK_AT_44 = floatArrayOf(0f, 8f, 15f)
internal const val DECK_EXPAND_OMEGA = 16.5f
internal const val DECK_EXPAND_ZETA = 0.92f
internal const val DECK_COLLAPSE_OMEGA = 18.5f
internal const val DECK_COLLAPSE_ZETA = 1.0f
internal const val DECK_STAGE_EXPAND_OMEGA = 15.5f
internal const val DECK_STAGE_EXPAND_ZETA = 0.95f
internal const val DECK_STAGE_COLLAPSE_OMEGA = 17.5f
internal const val DECK_STAGE_COLLAPSE_ZETA = 1.0f

/** 解析二阶阻尼弹簧（1:1 复刻 EasyTodo math.rs Spring1D，反向保留位置与速度）。 */
internal class DeckSpring1D(
    initial: Float,
    var omega: Float = DECK_EXPAND_OMEGA,
    var zeta: Float = DECK_EXPAND_ZETA,
) {
    var value: Float = initial
        private set
    var velocity: Float = 0f
        private set
    var target: Float = initial
        private set

    fun snap(newValue: Float) {
        value = newValue
        target = newValue
        velocity = 0f
    }

    fun setTarget(newTarget: Float, newOmega: Float, newZeta: Float) {
        // 中途反向只更新目标与刚度阻尼，严格保留当前 value 与 velocity 连续性。
        target = newTarget
        omega = newOmega
        zeta = newZeta
    }

    fun isSettled(posEps: Float, velEps: Float): Boolean =
        abs(value - target) <= posEps && abs(velocity) <= velEps

    fun step(dtSec: Float, posEps: Float, velEps: Float): Boolean {
        if (isSettled(posEps, velEps)) {
            value = target
            velocity = 0f
            return false
        }
        if (dtSec <= 0f) return true

        val d = value - target
        val v = velocity
        val w = max(0.1f, omega)
        val z = max(0.05f, zeta)
        val dt = dtSec.toDouble()

        val dNext: Double
        val vNext: Double
        if (abs(z - 1f) < 1e-4f) {
            val e = exp(-w * dt)
            val c1 = d.toDouble()
            val c2 = v.toDouble() + w * c1
            dNext = (c1 + c2 * dt) * e
            vNext = (c2 - w * (c1 + c2 * dt)) * e
        } else if (z < 1f) {
            val wd = w * sqrt((1f - z * z).toDouble())
            val e = exp(-z * w * dt)
            val sinT = sin(wd * dt)
            val cosT = cos(wd * dt)
            val a = d.toDouble()
            val b = (v.toDouble() + z * w * a) / wd
            dNext = e * (a * cosT + b * sinT)
            vNext = e * ((b * wd - a * z * w) * cosT - (a * wd + b * z * w) * sinT)
        } else {
            val s = sqrt((z * z - 1f).toDouble())
            val r1 = -w * (z - s)
            val r2 = -w * (z + s)
            val denom = r1 - r2
            val c1 = (v.toDouble() - r2 * d.toDouble()) / denom
            val c2 = d.toDouble() - c1
            val e1 = exp(r1 * dt)
            val e2 = exp(r2 * dt)
            dNext = c1 * e1 + c2 * e2
            vNext = c1 * r1 * e1 + c2 * r2 * e2
        }

        value = (target + dNext).toFloat()
        velocity = vNext.toFloat()

        return if (isSettled(posEps, velEps)) {
            value = target
            velocity = 0f
            false
        } else {
            true
        }
    }
}

internal data class DeckSlotGeometry(
    val visualTop: Float,
    val visualBottom: Float,
    val translateY: Float,
    val scale: Float,
    val opacity: Float,
    val contentOpacity: Float,
)

/** 前三卡顶中锚叠放几何：按 44 高等比换算 0/8/15 底边露边，缩放 1/.945/.89，仅前卡内容可见。 */
internal fun stackedDeckSlotGeometry(
    index: Int,
    cardHeightPx: Float,
    cardGapPx: Float,
): DeckSlotGeometry {
    val depth = index.coerceIn(0, 2)
    val scale = when (index) {
        0 -> 1.0f
        1 -> 0.945f
        2 -> 0.89f
        else -> 0.85f
    }
    val peekDown = if (index == 0) 0f else DECK_PEEK_AT_44[depth] * (cardHeightPx / DECK_REF_HEIGHT_DP)
    val visualBottom = cardHeightPx + peekDown
    val visualTop = visualBottom - cardHeightPx * scale
    val stride = cardHeightPx + cardGapPx
    val translateY = visualTop - index * stride
    val opacity = when (index) {
        0 -> 1.0f
        1 -> 0.96f
        2 -> 0.84f
        else -> 0.0f
    }
    return DeckSlotGeometry(
        visualTop = visualTop,
        visualBottom = visualBottom,
        translateY = translateY,
        scale = scale,
        opacity = opacity,
        contentOpacity = if (index == 0) 1.0f else 0.0f,
    )
}

internal fun stackedDeckHeightPx(count: Int, cardHeightPx: Float): Float {
    if (count <= 0) return 0f
    val maxIdx = (count - 1).coerceAtMost(2)
    val peek = DECK_PEEK_AT_44[maxIdx] * (cardHeightPx / DECK_REF_HEIGHT_DP)
    return cardHeightPx + peek
}

internal fun expandedDeckHeightPx(count: Int, cardHeightPx: Float, cardGapPx: Float): Float {
    if (count <= 0) return 0f
    return count * cardHeightPx + (count - 1).coerceAtLeast(0) * cardGapPx
}

internal fun deckWaveDelayMs(
    index: Int,
    count: Int,
    isExpand: Boolean,
    reducedMotion: Boolean,
): Pair<Float, Float> {
    if (count <= 1) return 0f to 0f
    val maxOrigin = (count - 1).toFloat()
    return if (isExpand) {
        val maxCap = if (reducedMotion) 80f else 115f
        val rowLag = if (reducedMotion) 18f else 36f
        val dist = index.toFloat()
        val slotDelay = (maxCap * (1.0 - exp(-dist * 0.36))).roundToInt().toFloat()
        slotDelay to (slotDelay + rowLag)
    } else {
        val maxCap = if (reducedMotion) 56f else 84f
        val fromBottom = (maxOrigin - index).coerceAtLeast(0f)
        val slotDelay = (maxCap * (1.0 - exp(-fromBottom * 0.38))).roundToInt().toFloat()
        slotDelay to 0f
    }
}

internal class DeckCardSpringState(
    val y: DeckSpring1D,
    val scale: DeckSpring1D,
    val opacity: DeckSpring1D,
    val contentOpacity: DeckSpring1D,
    var slotDelayMs: Float = 0f,
    var contentDelayMs: Float = 0f,
    var targetY: Float = y.target,
    var targetScale: Float = scale.target,
    var targetOpacity: Float = opacity.target,
    var targetContentOpacity: Float = contentOpacity.target,
    var springOmega: Float = DECK_EXPAND_OMEGA,
    var springZeta: Float = DECK_EXPAND_ZETA,
)

/** 帧率无关可中断叠卡弹簧引擎：支持展开、收起、连切与中途反向动量保留，静止时零帧刷新。 */
internal class SourceDeckAnimator {
    var expanded: Boolean = false
        private set
    var active: Boolean = false
        private set
    var frameRevision by mutableIntStateOf(0)
        private set

    val stageHeight = DeckSpring1D(0f, DECK_STAGE_EXPAND_OMEGA, DECK_STAGE_EXPAND_ZETA)
    val reveal = DeckSpring1D(0f, DECK_STAGE_EXPAND_OMEGA, 1.0f)
    private val cards = ArrayList<DeckCardSpringState>()
    private var lastCardHeightPx = 0f
    private var lastCardGapPx = 0f

    val cardCount: Int get() = cards.size

    fun cardAt(index: Int): DeckCardSpringState? = cards.getOrNull(index)

    fun syncGeometry(
        targetExpanded: Boolean,
        count: Int,
        cardHeightPx: Float,
        cardGapPx: Float,
        animate: Boolean,
        reducedMotion: Boolean = false,
    ) {
        val safeCount = count.coerceAtLeast(0)
        val geometryChanged = abs(cardHeightPx - lastCardHeightPx) > 0.5f || abs(cardGapPx - lastCardGapPx) > 0.5f
        val initialized = cards.isNotEmpty() || lastCardHeightPx > 0f
        lastCardHeightPx = cardHeightPx
        lastCardGapPx = cardGapPx

        if (!animate || !initialized || geometryChanged) {
            snap(targetExpanded, safeCount, cardHeightPx, cardGapPx)
            return
        }
        if (safeCount != cards.size) {
            resizeCards(safeCount, cardHeightPx, cardGapPx)
        }
        transition(targetExpanded, safeCount, cardHeightPx, cardGapPx, reducedMotion)
    }

    fun snap(targetExpanded: Boolean, count: Int, cardHeightPx: Float, cardGapPx: Float) {
        expanded = targetExpanded
        val isStacked = !targetExpanded && count > 1
        val targetStage = if (isStacked) {
            stackedDeckHeightPx(count, cardHeightPx)
        } else {
            expandedDeckHeightPx(count, cardHeightPx, cardGapPx)
        }
        stageHeight.snap(targetStage)
        reveal.snap(if (isStacked) 0f else 1f)
        cards.clear()
        for (i in 0 until count) {
            if (isStacked) {
                val g = stackedDeckSlotGeometry(i, cardHeightPx, cardGapPx)
                cards.add(
                    DeckCardSpringState(
                        y = DeckSpring1D(g.translateY, DECK_COLLAPSE_OMEGA, DECK_COLLAPSE_ZETA),
                        scale = DeckSpring1D(g.scale, DECK_COLLAPSE_OMEGA, DECK_COLLAPSE_ZETA),
                        opacity = DeckSpring1D(g.opacity, DECK_COLLAPSE_OMEGA, 1f),
                        contentOpacity = DeckSpring1D(g.contentOpacity, DECK_COLLAPSE_OMEGA, 1f),
                    ),
                )
            } else {
                cards.add(
                    DeckCardSpringState(
                        y = DeckSpring1D(0f, DECK_EXPAND_OMEGA, DECK_EXPAND_ZETA),
                        scale = DeckSpring1D(1f, DECK_EXPAND_OMEGA, DECK_EXPAND_ZETA),
                        opacity = DeckSpring1D(1f, DECK_EXPAND_OMEGA, 1f),
                        contentOpacity = DeckSpring1D(1f, DECK_EXPAND_OMEGA, 1f),
                    ),
                )
            }
        }
        active = false
        frameRevision++
    }

    private fun resizeCards(count: Int, cardHeightPx: Float, cardGapPx: Float) {
        val isStacked = !expanded && count > 1
        while (cards.size < count) {
            val i = cards.size
            if (isStacked) {
                val g = stackedDeckSlotGeometry(i, cardHeightPx, cardGapPx)
                cards.add(
                    DeckCardSpringState(
                        y = DeckSpring1D(g.translateY, DECK_COLLAPSE_OMEGA, DECK_COLLAPSE_ZETA),
                        scale = DeckSpring1D(g.scale, DECK_COLLAPSE_OMEGA, DECK_COLLAPSE_ZETA),
                        opacity = DeckSpring1D(g.opacity, DECK_COLLAPSE_OMEGA, 1f),
                        contentOpacity = DeckSpring1D(g.contentOpacity, DECK_COLLAPSE_OMEGA, 1f),
                    ),
                )
            } else {
                cards.add(
                    DeckCardSpringState(
                        y = DeckSpring1D(0f, DECK_EXPAND_OMEGA, DECK_EXPAND_ZETA),
                        scale = DeckSpring1D(1f, DECK_EXPAND_OMEGA, DECK_EXPAND_ZETA),
                        opacity = DeckSpring1D(1f, DECK_EXPAND_OMEGA, 1f),
                        contentOpacity = DeckSpring1D(1f, DECK_EXPAND_OMEGA, 1f),
                    ),
                )
            }
        }
        while (cards.size > count) {
            cards.removeAt(cards.lastIndex)
        }
    }

    fun transition(
        targetExpanded: Boolean,
        count: Int,
        cardHeightPx: Float,
        cardGapPx: Float,
        reducedMotion: Boolean = false,
    ) {
        if (cards.size != count) {
            resizeCards(count, cardHeightPx, cardGapPx)
        }
        expanded = targetExpanded
        val isStacked = !targetExpanded && count > 1
        val targetStage = if (isStacked) {
            stackedDeckHeightPx(count, cardHeightPx)
        } else {
            expandedDeckHeightPx(count, cardHeightPx, cardGapPx)
        }
        val stageW = if (reducedMotion) 22f else if (!isStacked) DECK_STAGE_EXPAND_OMEGA else DECK_STAGE_COLLAPSE_OMEGA
        val stageZ = if (reducedMotion) 1f else if (!isStacked) DECK_STAGE_EXPAND_ZETA else DECK_STAGE_COLLAPSE_ZETA
        stageHeight.setTarget(targetStage, stageW, stageZ)
        reveal.setTarget(if (isStacked) 0f else 1f, stageW, 1f)

        val cardW = if (reducedMotion) 21f else if (!isStacked) DECK_EXPAND_OMEGA else DECK_COLLAPSE_OMEGA
        val cardZ = if (reducedMotion) 1f else if (!isStacked) DECK_EXPAND_ZETA else DECK_COLLAPSE_ZETA

        for (i in 0 until count) {
            val c = cards[i]
            c.springOmega = cardW
            c.springZeta = cardZ
            val (sd, cd) = deckWaveDelayMs(i, count, isExpand = !isStacked, reducedMotion = reducedMotion)
            c.slotDelayMs = sd
            c.contentDelayMs = cd
            if (isStacked) {
                val g = stackedDeckSlotGeometry(i, cardHeightPx, cardGapPx)
                c.targetY = g.translateY
                c.targetScale = g.scale
                c.targetOpacity = g.opacity
                c.targetContentOpacity = g.contentOpacity
            } else {
                c.targetY = 0f
                c.targetScale = 1f
                c.targetOpacity = 1f
                c.targetContentOpacity = 1f
            }
            if (c.slotDelayMs <= 0f) {
                c.y.setTarget(c.targetY, cardW, cardZ)
                c.scale.setTarget(c.targetScale, cardW, cardZ)
                c.opacity.setTarget(c.targetOpacity, cardW * 1.15f, 1f)
            }
            if (c.contentDelayMs <= 0f) {
                val contentW = if (c.targetContentOpacity < 0.5f) max(32f, cardW * 1.8f) else cardW * 1.25f
                c.contentOpacity.setTarget(c.targetContentOpacity, contentW, 1f)
            }
        }
        active = true
        frameRevision++
    }

    fun tick(dtSec: Float): Boolean {
        if (!active) return false
        val dt = dtSec.coerceIn(0.0005f, 0.05f)
        val dtMs = dt * 1000f
        val stageBusy = stageHeight.step(dt, 0.12f, 0.4f)
        val revealBusy = reveal.step(dt, 0.002f, 0.01f)
        var cardsBusy = false
        for (i in cards.indices) {
            val c = cards[i]
            if (c.slotDelayMs > 0f) {
                c.slotDelayMs = max(0f, c.slotDelayMs - dtMs)
                cardsBusy = true
                if (c.slotDelayMs <= 0f) {
                    c.y.setTarget(c.targetY, c.springOmega, c.springZeta)
                    c.scale.setTarget(c.targetScale, c.springOmega, c.springZeta)
                    c.opacity.setTarget(c.targetOpacity, c.springOmega * 1.15f, 1f)
                }
            }
            if (c.contentDelayMs > 0f) {
                c.contentDelayMs = max(0f, c.contentDelayMs - dtMs)
                cardsBusy = true
                if (c.contentDelayMs <= 0f) {
                    val contentW = if (c.targetContentOpacity < 0.5f) max(32f, c.springOmega * 1.8f) else c.springOmega * 1.25f
                    c.contentOpacity.setTarget(c.targetContentOpacity, contentW, 1f)
                }
            }
            val by = c.y.step(dt, 0.05f, 0.25f)
            val bs = c.scale.step(dt, 0.0005f, 0.003f)
            val bo = c.opacity.step(dt, 0.002f, 0.01f)
            val bc = c.contentOpacity.step(dt, 0.002f, 0.01f)
            if (by || bs || bo || bc) cardsBusy = true
        }
        active = stageBusy || revealBusy || cardsBusy
        frameRevision++
        return active
    }
}

/** 将主音源（首个启用平台）置顶至槽位 0，同时保留其余音源的相对顺序。 */
internal fun orderDeckSourcesPrimaryFirst(sources: List<InstalledSource>): Pair<List<InstalledSource>, Int> {
    if (sources.isEmpty()) return emptyList<InstalledSource>() to -1
    val primaryIdx = sources.indexOfFirst { it.account?.enabled == true }
    if (primaryIdx <= 0) return sources to primaryIdx
    val reordered = ArrayList<InstalledSource>(sources.size)
    reordered.add(sources[primaryIdx])
    for (i in sources.indices) {
        if (i != primaryIdx) reordered.add(sources[i])
    }
    return reordered to 0
}

/** 将主音源置顶视图中的拖拽目标位映射回底层账号顺序索引，保证禁用项存在时排序仍精确。 */
internal fun mapDeckTargetToSourceIndex(
    originalSources: List<InstalledSource>,
    orderedSources: List<InstalledSource>,
    movedSourceId: String,
    visualTargetIndex: Int,
): Int {
    val origIds = originalSources.mapNotNull { it.account?.sourceId }
    if (origIds.isEmpty()) return 0
    val clamped = visualTargetIndex.coerceIn(0, origIds.lastIndex)
    if (clamped == 0) return 0
    val orderedIds = orderedSources.mapNotNull { it.account?.sourceId }
    if (orderedIds == origIds) return clamped
    val neighborId = orderedIds.getOrNull(clamped) ?: return clamped
    val neighborOrigIdx = origIds.indexOf(neighborId)
    return if (neighborOrigIdx >= 0) neighborOrigIdx else clamped
}

/** 仅按插件通用 brandColor 元数据解析主题色，缺失或畸形时安全回退中性色（零平台硬编码）。 */
internal fun resolveGenericBrandColor(brandColorHex: String?, isLight: Boolean): Color {
    val fallback = if (isLight) Color(0xFF5D7285) else Color(0xFF5B6D7E)
    val raw = brandColorHex?.trim()?.removePrefix("#").orEmpty()
    if (raw.length != 6 && raw.length != 8) return fallback
    val parsed = raw.toLongOrNull(16) ?: return fallback
    val argb = if (raw.length == 6) (0xFF000000L or parsed) else parsed
    return Color(argb)
}

/** 非均匀多点弥散柔光色场色板：仅由通用 brandColor 与实际 enabled 状态推导，零平台硬编码。 */
internal data class SourceDeckFieldPalette(
    val baseTop: Color,
    val baseMid: Color,
    val baseBot: Color,
    val leftGlow: Color,
    val deepPocket: Color,
    val topRightBloom: Color,
    val shadowTint: Color,
)

private fun rgbToHsl(color: Color): FloatArray {
    val r = color.red
    val g = color.green
    val b = color.blue
    val hi = maxOf(r, g, b)
    val lo = minOf(r, g, b)
    val l = (hi + lo) * 0.5f
    if (hi == lo) return floatArrayOf(0f, 0f, l)
    val d = hi - lo
    val s = if (l > 0.5f) d / (2f - hi - lo) else d / (hi + lo)
    val h = when (hi) {
        r -> ((g - b) / d + (if (g < b) 6f else 0f)) * 60f
        g -> ((b - r) / d + 2f) * 60f
        else -> ((r - g) / d + 4f) * 60f
    }
    return floatArrayOf(h, s, l)
}

private fun hslToColor(hDeg: Float, sIn: Float, lIn: Float, alpha: Float = 1f): Color {
    val h = ((hDeg % 360f) + 360f) % 360f
    val s = sIn.coerceIn(0f, 1f)
    val l = lIn.coerceIn(0f, 1f)
    val c = (1f - abs(2f * l - 1f)) * s
    val x = c * (1f - abs((h / 60f) % 2f - 1f))
    val m = l - c * 0.5f
    val (r1, g1, b1) = when {
        h < 60f -> Triple(c, x, 0f)
        h < 120f -> Triple(x, c, 0f)
        h < 180f -> Triple(0f, c, x)
        h < 240f -> Triple(0f, x, c)
        h < 300f -> Triple(x, 0f, c)
        else -> Triple(c, 0f, x)
    }
    return Color((r1 + m).coerceIn(0f, 1f), (g1 + m).coerceIn(0f, 1f), (b1 + m).coerceIn(0f, 1f), alpha)
}

private fun angDiffDeg(target: Float, src: Float): Float = ((target - src + 540f) % 360f) - 180f

/** 按实际 enabled 状态与通用品牌色生成多点弥散色场；停用态仅压低背景饱和度与明度并保留品牌色相。 */
internal fun buildSourceDeckFieldPalette(brand: Color, enabled: Boolean): SourceDeckFieldPalette {
    val hsl = rgbToHsl(brand)
    val h = hsl[0]
    val s = hsl[1]
    val l = hsl[2]
    if (!enabled) {
        val sDis = (s * 0.24f).coerceIn(0.08f, 0.16f)
        val top = hslToColor(h, sDis, 0.49f)
        val mid = hslToColor(h, (sDis * 1.12f).coerceAtMost(0.20f), 0.42f)
        val bot = hslToColor(h, (sDis * 1.25f).coerceAtMost(0.22f), 0.33f)
        return SourceDeckFieldPalette(
            baseTop = top,
            baseMid = mid,
            baseBot = bot,
            leftGlow = hslToColor(h, sDis * 1.05f, 0.54f),
            deepPocket = hslToColor(h, sDis * 0.85f, 0.31f),
            topRightBloom = hslToColor(h, sDis * 1.05f, 0.53f),
            shadowTint = Color(0xFF000000),
        )
    }
    val sBase = s.coerceIn(0.32f, 0.68f)
    val lBase = l.coerceIn(0.35f, 0.64f)
    val gWarm = exp(-((angDiffDeg(h, 114f) / 24f).let { it * it }).toDouble()).toFloat()
    val gCool = exp(-((angDiffDeg(h, 148f) / 24f).let { it * it }).toDouble()).toFloat()
    val rWarm = exp(-((angDiffDeg(h, 4f) / 35f).let { it * it }).toDouble()).toFloat()
    val bCool = exp(-((angDiffDeg(h, 222f) / 38f).let { it * it }).toDouble()).toFloat()

    val hLeft = h - 34f * gWarm + 18f * gCool + 6f * rWarm - 3f * bCool
    val sLeft = min(0.90f, sBase + 0.24f * gWarm - 0.04f * gCool + 0.12f * rWarm + 0.24f * bCool + 0.04f)
    val lLeft = min(0.80f, lBase + 0.185f - 0.135f * gWarm + 0.02f * gCool)

    val hPocket = h + 20f * gWarm - 14f * gCool + 1f * bCool
    val sPocket = (sBase * 0.84f + 0.097f * bCool).coerceIn(0.26f, 0.67f)
    val lPocket = max(0.24f, lBase - 0.125f + 0.02f * gWarm)

    val hTr = h + angDiffDeg(58f, h) * (0.90f * gWarm + 0.56f * gCool + 0.15f * rWarm) +
        angDiffDeg(214f, h) * (0.85f * bCool)
    val sTr = min(0.88f, sBase + 0.30f * gWarm + 0.16f * gCool + 0.16f * rWarm + 0.24f * bCool + 0.06f)
    val lTr = min(0.74f, lBase + 0.18f * gCool - 0.015f * gWarm + 0.105f * rWarm + 0.13f * bCool + 0.04f)

    val baseTop = hslToColor(h, sBase, min(0.68f, lBase + 0.02f))
    val baseMid = hslToColor(h, sBase, lBase)
    val baseBot = hslToColor(h + 6f * gCool + 12f * gWarm, (sBase * 0.90f + 0.08f * bCool).coerceIn(0.28f, 0.64f), max(0.29f, lBase - 0.052f + 0.045f * bCool))
    return SourceDeckFieldPalette(
        baseTop = baseTop,
        baseMid = baseMid,
        baseBot = baseBot,
        leftGlow = hslToColor(hLeft, sLeft, lLeft),
        deepPocket = hslToColor(hPocket, sPocket, lPocket),
        topRightBloom = hslToColor(hTr, sTr, lTr),
        shadowTint = baseMid,
    )
}
