// 精致迷你柱状热度条组件：6 根圆角竖向微柱按热度百分比（0~100）阶梯点亮，替代生硬的「热度 100」纯文字。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** 计算迷你柱状热度条的点亮柱数（0..6）。 */
internal fun computePopularityLitBars(popularity: Int, barCount: Int = 6): Int {
    val clamped = popularity.coerceIn(0, 100)
    if (clamped == 0) return 0
    return ((clamped / 100f) * barCount + 0.5f).toInt().coerceIn(1, barCount)
}

/** 歌曲列表通用迷你柱状热度条（适配深浅主题与歌手/专辑/歌单主色自动反色）。 */
@Composable
internal fun PopularityMicroBars(
    popularity: Int,
    litColor: Color,
    unlitColor: Color,
    modifier: Modifier = Modifier,
) {
    val clamped = popularity.coerceIn(0, 100)
    val barCount = 6
    val litBars = computePopularityLitBars(clamped, barCount)
    val heights = listOf(4.5.dp, 6.dp, 7.5.dp, 9.dp, 10.5.dp, 12.dp)
    Row(
        modifier = modifier.semantics { contentDescription = "热度 $clamped" },
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        for (i in 0 until barCount) {
            val active = i < litBars
            Box(
                modifier = Modifier
                    .width(2.2.dp)
                    .height(heights[i])
                    .clip(IosSquircleShape(99.dp))
                    .background(if (active) litColor.copy(alpha = 0.88f) else unlitColor),
            )
        }
    }
}
