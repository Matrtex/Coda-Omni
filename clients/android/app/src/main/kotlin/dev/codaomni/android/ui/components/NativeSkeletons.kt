// Android 原生呼吸骨架屏占位组件：在插件异步拉取期间提供即刻视觉反馈，彻底消除白屏等待与突兀闪现感。

package dev.codaomni.android.ui.components

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

@Composable
private fun rememberSkeletonBrushColor(isLight: Boolean): Color {
    if (!LocalMotion.current) return LiquidGlassSpec.of(isLight).surfaceCardBg
    val transition = rememberInfiniteTransition(label = "skeletonPulse")
    val alpha by transition.animateFloat(
        initialValue = if (isLight) 0.08f else 0.09f,
        targetValue = if (isLight) 0.18f else 0.20f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 820, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "skeletonAlpha",
    )
    return if (isLight) Color.Black.copy(alpha = alpha) else Color.White.copy(alpha = alpha)
}

@Composable
fun TrackListSkeleton(
    count: Int = 6,
    isLight: Boolean,
    modifier: Modifier = Modifier,
) {
    val tint = rememberSkeletonBrushColor(isLight)
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        repeat(count) { idx ->
            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(48.dp)
                        .clip(IosSquircleShape(10.dp))
                        .background(tint),
                )
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(if (idx % 2 == 0) 0.62f else 0.50f)
                            .height(14.dp)
                            .clip(IosSquircleShape(6.dp))
                            .background(tint),
                    )
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(if (idx % 2 == 0) 0.38f else 0.44f)
                            .height(11.dp)
                            .clip(IosSquircleShape(5.dp))
                            .background(tint),
                    )
                }
                Box(
                    modifier = Modifier
                        .width(34.dp)
                        .height(11.dp)
                        .clip(IosSquircleShape(5.dp))
                        .background(tint),
                )
            }
        }
    }
}

@Composable
fun HomeFeedSkeleton(
    isLight: Boolean,
    modifier: Modifier = Modifier,
) {
    val tint = rememberSkeletonBrushColor(isLight)
    Column(
        modifier = modifier.fillMaxWidth().padding(top = 6.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Box(
            modifier = Modifier
                .width(108.dp)
                .height(20.dp)
                .clip(IosSquircleShape(7.dp))
                .background(tint),
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            repeat(2) {
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(152.dp)
                            .clip(IosSquircleShape(16.dp))
                            .background(tint),
                    )
                    Box(
                        modifier = Modifier
                            .fillMaxWidth(0.78f)
                            .height(13.dp)
                            .clip(IosSquircleShape(6.dp))
                            .background(tint),
                    )
                }
            }
        }
        Spacer(modifier = Modifier.height(2.dp))
        Box(
            modifier = Modifier
                .width(96.dp)
                .height(20.dp)
                .clip(IosSquircleShape(7.dp))
                .background(tint),
        )
        TrackListSkeleton(count = 4, isLight = isLight)
    }
}

/** 仅放在末项内，末项离开视口或请求结束时动画随组合销毁。 */
@Composable
internal fun LoadingTail(spec: LiquidGlassSpec) {
    Box(Modifier.fillMaxWidth().padding(vertical = 8.dp), contentAlignment = Alignment.Center) {
        val transition = if (LocalMotion.current) rememberInfiniteTransition(label = "page") else null
        val angle = transition?.animateFloat(
            0f, 360f, infiniteRepeatable(tween(850, easing = androidx.compose.animation.core.LinearEasing)),
            label = "pageAngle",
        )
        androidx.compose.foundation.Canvas(Modifier.size(16.dp)) {
            drawArc(spec.secondaryInk, angle?.value ?: 0f, 270f, false,
                style = androidx.compose.ui.graphics.drawscope.Stroke(1.5.dp.toPx(), cap = androidx.compose.ui.graphics.StrokeCap.Round))
        }
    }
}
