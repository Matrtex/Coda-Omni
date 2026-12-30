// 全应用二级详情页与子页统一 iOS 风格转场规范：平滑右进左出与视差回退，零闪白零闪黑零布局抽动。
package dev.codaomni.android.ui.components

import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutLinearInEasing
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.ui.unit.IntOffset

/** 全应用统一的二级页面跳转动效曲线与时长标尺（大屏播放页仍保留独立的底栏上拉展开与下拉收起）。 */
internal object AppPageMotion {
    const val PushDurationMs = 260
    const val PopDurationMs = 230
    const val FadeInDurationMs = 190
    const val FadeOutDurationMs = 180
    const val ReducedDurationMs = 120
    val Ease = CubicBezierEasing(0.22f, 1.0f, 0.36f, 1.0f)
}

/**
 * 为浮层型或栈型二级页面构建统一 iOS 风格转场：
 * - Push（进入/压栈）：新页从右侧平滑滑入并淡入；若存在前一二级页则柔和左移视差淡出，若底层为主页根视图则保持静止不闪动。
 * - Pop（返回/出栈）：当前页向右平滑滑出并淡出；若回到前一二级页则柔和从左侧视差回位，若回到主页根视图则直接显露保活父页零闪抽。
 */
internal fun <S> AnimatedContentTransitionScope<S>.appPageTransition(
    motion: Boolean,
    isPush: Boolean,
    hasInitialContent: Boolean,
    hasTargetContent: Boolean,
): ContentTransform {
    if (!motion) {
        val enter = if (hasTargetContent) fadeIn(tween(AppPageMotion.ReducedDurationMs)) else EnterTransition.None
        val exit = if (hasInitialContent) fadeOut(tween(AppPageMotion.ReducedDurationMs)) else ExitTransition.None
        return enter togetherWith exit
    }
    return if (isPush) {
        val slideSpec = tween<IntOffset>(AppPageMotion.PushDurationMs, easing = AppPageMotion.Ease)
        val enter = if (hasTargetContent) {
            slideInHorizontally(slideSpec) { fullWidth -> (fullWidth * 0.28f).toInt() } +
                fadeIn(tween(AppPageMotion.FadeInDurationMs, easing = LinearOutSlowInEasing))
        } else {
            EnterTransition.None
        }
        val exit = if (hasInitialContent) {
            slideOutHorizontally(slideSpec) { fullWidth -> -(fullWidth * 0.12f).toInt() } +
                fadeOut(tween(AppPageMotion.FadeOutDurationMs, easing = FastOutLinearInEasing))
        } else {
            ExitTransition.None
        }
        (enter togetherWith exit).apply {
            // 新页始终位于旧页上方，避免透明交替期露底。
            targetContentZIndex = if (hasTargetContent) 1f else 0f
        }
    } else {
        val slideSpec = tween<IntOffset>(AppPageMotion.PopDurationMs, easing = AppPageMotion.Ease)
        val enter = if (hasTargetContent) {
            slideInHorizontally(slideSpec) { fullWidth -> -(fullWidth * 0.10f).toInt() } +
                fadeIn(tween(AppPageMotion.FadeInDurationMs, easing = LinearOutSlowInEasing))
        } else {
            EnterTransition.None
        }
        val exit = if (hasInitialContent) {
            slideOutHorizontally(slideSpec) { fullWidth -> (fullWidth * 0.32f).toInt() } +
                fadeOut(tween(AppPageMotion.FadeOutDurationMs, easing = FastOutLinearInEasing))
        } else {
            ExitTransition.None
        }
        (enter togetherWith exit).apply {
            // 退出页盖在被显露页之上向右滑走，彻底杜绝闪白/闪黑。
            targetContentZIndex = if (hasTargetContent) 0f else -1f
        }
    }
}
