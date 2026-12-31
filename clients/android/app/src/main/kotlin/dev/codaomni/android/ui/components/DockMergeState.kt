// iOS 27 底部导航与播放胶囊融合状态机与黏性液颈绘制：顶部展开分离、下滑连贯融入、右滑收球锁定不融合。

package dev.codaomni.android.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import kotlin.math.abs
import kotlin.math.acos
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.sin

/** 底部导航胶囊对比方案（默认启用方案 A，可在设置页顶部一键即时切换对比）。 */
enum class DockVisualStyle(
    val id: String,
    val shortLabel: String,
    val label: String,
    val summary: String,
) {
    PLAN_A(
        id = "plan_a",
        shortLabel = "方案 A · 深色随景",
        label = "方案 A · 随色深内胶囊",
        summary = "清透随色玻璃 + 随底色自然加深的半透内凹胶囊；轻按 0.95× 微缩、干脆稳重弹簧滑移。",
    ),
    PLAN_C(
        id = "plan_c",
        shortLabel = "方案 C · 柔和渐变",
        label = "方案 C · 柔和渐变悬浮块",
        summary = "丝绒通透玻璃 + 珊瑚微晕双色渐变悬浮选垫；轻按 0.96× 缓压柔光、零过冲丝滑平推。",
    ),
    ;

    companion object {
        fun fromId(id: String?): DockVisualStyle =
            entries.firstOrNull { it.id == id } ?: PLAN_A
    }
}

/** 当前启用的底栏胶囊视觉与动效方案（默认方案 A）。 */
val LocalDockVisualStyle = compositionLocalOf { DockVisualStyle.PLAN_A }

/** 共享底栏融合进度提供器（0f = 顶部两行分离态，1f = 下滑单行融合态）。 */
internal val LocalDockMergeProgress = compositionLocalOf<() -> Float> { { 0f } }

/** 页面纵向滚动采样事件（单位已归一化为 dp，彻底消除不同 DPI 与 LazyColumn 项边界跳变带来的灵敏度漂移）。 */
internal data class DockScrollEvent(
    val distanceFromTopDp: Float,
    val deltaDp: Float,
    val isScrolling: Boolean = true,
    val atBottomEdge: Boolean = false,
)

/**
 * 参考 iOS 26 `tabBarMinimizeBehavior(.onScrollDown)` 与 UIScrollView 滞回防抖原则的底栏折叠策略参数：
 * - 非对称滞回：下滑收起需离开顶部安全区（48dp）且持续下滚 64dp；收起后保持稳定，需持续上滚 104dp、回到顶部区（<=24dp）或点击左侧导航球才展开；
 * - 死区与反向容忍：过滤 <=1.5dp 抬手微抖，容忍 <=12dp 的反向小幅蹭动/回弹而不误触；
 * - 状态驻留冷却：每次折叠/展开切换后至少稳定驻留 320ms，杜绝快速往返滑动或惯性减速导致的“鬼畜”抖动。
 */
internal object DockMergePolicy {
    const val TOP_HARD_RESTORE_DP: Float = 8f
    const val TOP_RESTORE_ZONE_DP: Float = 24f
    const val TOP_SAFE_ZONE_DP: Float = 48f
    const val COLLAPSE_THRESHOLD_DP: Float = 64f
    const val EXPAND_THRESHOLD_DP: Float = 104f
    const val NOISE_DEAD_ZONE_DP: Float = 1.5f
    const val REVERSE_GRACE_DP: Float = 12f
    const val BOTTOM_BOUNCE_GUARD_DP: Float = 16f
    const val MIN_STATE_DWELL_MS: Long = 320L
}

/** 管理页面纵向滚动与播放胶囊展开态的融合决策：遵循 iOS `.onScrollDown` 非对称滞回、驻留冷却及右滑收球锁定不融合约束。 */
@Stable
internal class DockMergeController(
    private val clockMs: () -> Long = { System.nanoTime() / 1_000_000L },
) {
    var merged by mutableStateOf(false)
        private set

    private var downwardAccumDp by mutableFloatStateOf(0f)
    private var upwardAccumDp by mutableFloatStateOf(0f)
    private var reverseNoiseDp by mutableFloatStateOf(0f)
    private var lastTransitionMs: Long = Long.MIN_VALUE / 4

    fun onScroll(event: DockScrollEvent, playerExpanded: Boolean) {
        if (!playerExpanded) {
            // 硬约束：用户主动右滑收起播放胶囊为小球后，后续上下滑动均锁定保持原样，绝不触发合并动画。
            if (merged) transitionTo(false, clockMs())
            clearAccumulators()
            return
        }

        val nowMs = clockMs()
        val distanceFromTop = event.distanceFromTopDp.coerceAtLeast(0f)

        // 新页面的初始测量、触摸起始帧和正向首滑都不表示用户主动回到了顶部。
        val deltaDp = event.deltaDp
        if (!event.isScrolling || abs(deltaDp) < DockMergePolicy.NOISE_DEAD_ZONE_DP) return
        val cooldownElapsed = (nowMs - lastTransitionMs) >= DockMergePolicy.MIN_STATE_DWELL_MS
        if (distanceFromTop <= DockMergePolicy.TOP_RESTORE_ZONE_DP) {
            if (!merged || deltaDp > 0f) {
                clearAccumulators()
                return
            }
            upwardAccumDp -= deltaDp
            reverseNoiseDp = 0f
            if (upwardAccumDp >= DockMergePolicy.REVERSE_GRACE_DP &&
                (cooldownElapsed || distanceFromTop <= DockMergePolicy.TOP_HARD_RESTORE_DP)
            ) {
                transitionTo(false, nowMs)
                clearAccumulators()
            }
            return
        }

        if (!cooldownElapsed) {
            clearAccumulators()
            return
        }

        if (!merged) {
            if (deltaDp > 0f) {
                downwardAccumDp += deltaDp
                reverseNoiseDp = 0f
                if (
                    distanceFromTop >= DockMergePolicy.TOP_SAFE_ZONE_DP &&
                    downwardAccumDp >= DockMergePolicy.COLLAPSE_THRESHOLD_DP
                ) {
                    transitionTo(true, nowMs)
                    clearAccumulators()
                }
            } else {
                // 小幅反向蹭动仅缓和当前累积；超过反向容忍阈值才清空下滚进度。
                val reverse = -deltaDp
                reverseNoiseDp += reverse
                downwardAccumDp = if (reverseNoiseDp >= DockMergePolicy.REVERSE_GRACE_DP) {
                    0f
                } else {
                    (downwardAccumDp - reverse).coerceAtLeast(0f)
                }
            }
        } else {
            if (deltaDp < 0f) {
                val upStep = -deltaDp
                // 列表触底瞬间的轻微弹性回弹忽略，避免到底部微弹就把导航栏顶出来。
                if (event.atBottomEdge && upStep < DockMergePolicy.BOTTOM_BOUNCE_GUARD_DP && upwardAccumDp == 0f) {
                    return
                }
                upwardAccumDp += upStep
                reverseNoiseDp = 0f
                if (upwardAccumDp >= DockMergePolicy.EXPAND_THRESHOLD_DP) {
                    transitionTo(false, nowMs)
                    clearAccumulators()
                }
            } else {
                // 保持收起态时，小幅向下抖动容忍吸收，连续明显下滚才清空上滑展开累积。
                reverseNoiseDp += deltaDp
                upwardAccumDp = if (reverseNoiseDp >= DockMergePolicy.REVERSE_GRACE_DP) {
                    0f
                } else {
                    (upwardAccumDp - deltaDp).coerceAtLeast(0f)
                }
            }
        }
    }

    fun onPlayerExpandedChanged(expanded: Boolean) {
        if (!expanded) {
            if (merged) transitionTo(false, clockMs())
            clearAccumulators()
        }
    }

    fun expandNav() {
        transitionTo(false, clockMs())
        clearAccumulators()
    }

    fun reset() {
        merged = false
        onTabChanged()
    }

    // 页签间只继承合并状态，位移、方向和驻留时间各自重新起算。
    fun onTabChanged() {
        lastTransitionMs = Long.MIN_VALUE / 4
        clearAccumulators()
    }

    private fun transitionTo(nextMerged: Boolean, nowMs: Long) {
        merged = nextMerged
        lastTransitionMs = nowMs
    }

    private fun clearAccumulators() {
        downwardAccumDp = 0f
        upwardAccumDp = 0f
        reverseNoiseDp = 0f
    }
}

@Composable
internal fun rememberDockMergeController(): DockMergeController = remember { DockMergeController() }

/** 绘制两枚圆形液滴之间的真实凹面黏性水桥（Metaball 切线贝塞尔液颈），用于胶囊融合与环形菜单分裂。 */
internal fun DrawScope.drawMetaballBridge(
    center1: Offset,
    radius1: Float,
    center2: Offset,
    radius2: Float,
    color: Color,
    maxDistanceFactor: Float = 2.65f,
    handleLenRate: Float = 2.35f,
    spreadV: Float = 0.52f,
) {
    val d = hypot(center2.x - center1.x, center2.y - center1.y)
    val maxDist = (radius1 + radius2) * maxDistanceFactor
    if (d <= abs(radius1 - radius2) + 1f || d >= maxDist || radius1 <= 1f || radius2 <= 1f) return

    val u1: Float
    val u2: Float
    if (d < radius1 + radius2) {
        u1 = acos(((radius1 * radius1 + d * d - radius2 * radius2) / (2f * radius1 * d)).coerceIn(-1f, 1f))
        u2 = acos(((radius2 * radius2 + d * d - radius1 * radius1) / (2f * radius2 * d)).coerceIn(-1f, 1f))
    } else {
        u1 = 0f
        u2 = 0f
    }

    val angleBetween = atan2(center2.y - center1.y, center2.x - center1.x)
    val maxSpread = acos(((radius1 - radius2) / d).coerceIn(-1f, 1f))
    val angle1a = angleBetween + u1 + (maxSpread - u1) * spreadV
    val angle1b = angleBetween - u1 - (maxSpread - u1) * spreadV
    val angle2a = angleBetween + Math.PI.toFloat() - u2 - (Math.PI.toFloat() - u2 - maxSpread) * spreadV
    val angle2b = angleBetween - Math.PI.toFloat() + u2 + (Math.PI.toFloat() - u2 - maxSpread) * spreadV

    val p1a = Offset(center1.x + cos(angle1a) * radius1, center1.y + sin(angle1a) * radius1)
    val p1b = Offset(center1.x + cos(angle1b) * radius1, center1.y + sin(angle1b) * radius1)
    val p2a = Offset(center2.x + cos(angle2a) * radius2, center2.y + sin(angle2a) * radius2)
    val p2b = Offset(center2.x + cos(angle2b) * radius2, center2.y + sin(angle2b) * radius2)

    val totalRadius = radius1 + radius2
    val d2Base = minOf(spreadV * handleLenRate, hypot(p1a.x - p2a.x, p1a.y - p2a.y) / totalRadius)
    val d2 = d2Base * minOf(1f, (d * 2f) / totalRadius)
    val r1h = radius1 * d2
    val r2h = radius2 * d2

    val h1a = Offset(p1a.x + cos(angle1a - Math.PI.toFloat() / 2f) * r1h, p1a.y + sin(angle1a - Math.PI.toFloat() / 2f) * r1h)
    val h2a = Offset(p2a.x + cos(angle2a + Math.PI.toFloat() / 2f) * r2h, p2a.y + sin(angle2a + Math.PI.toFloat() / 2f) * r2h)
    val h2b = Offset(p2b.x + cos(angle2b - Math.PI.toFloat() / 2f) * r2h, p2b.y + sin(angle2b - Math.PI.toFloat() / 2f) * r2h)
    val h1b = Offset(p1b.x + cos(angle1b + Math.PI.toFloat() / 2f) * r1h, p1b.y + sin(angle1b + Math.PI.toFloat() / 2f) * r1h)

    val fade = (1f - ((d - (radius1 + radius2) * 0.85f) / (maxDist - (radius1 + radius2) * 0.85f)).coerceIn(0f, 1f))
    val path = Path().apply {
        moveTo(p1a.x, p1a.y)
        cubicTo(h1a.x, h1a.y, h2a.x, h2a.y, p2a.x, p2a.y)
        lineTo(p2b.x, p2b.y)
        cubicTo(h2b.x, h2b.y, h1b.x, h1b.y, p1b.x, p1b.y)
        close()
    }
    drawPath(path = path, color = color.copy(alpha = color.alpha * fade))
}
