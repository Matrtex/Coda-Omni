// 固定胶囊形液态玻璃容器：统一复用 kyant0/backdrop + capsule 的 iOS 27 亮白光学折射与平滑降级。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

@Composable
internal fun CapsuleLiquidGlassBox(
    isLight: Boolean,
    modifier: Modifier = Modifier,
    cornerRadius: Dp? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    Box(
        modifier = modifier
            .fillMaxSize()
            .kyantLiquidGlass(
                cornerRadius = cornerRadius ?: 99.dp,
                isLight = isLight,
                elevation = if (isLight) 10.dp else 13.dp,
                surfaceAlpha = if (isLight) 0.72f else 0.56f,
            ),
        contentAlignment = Alignment.Center,
        content = content,
    )
}
