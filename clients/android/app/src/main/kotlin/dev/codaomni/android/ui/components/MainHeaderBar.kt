// Android 移动端极简顶部标题栏与无缝溶解雾幕：右侧仅保留深浅主题切换液态玻璃球，滚动内容在标题下方柔和淡出不撞字。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun MainHeaderBar(
    activeTab: String,
    isDarkTheme: Boolean,
    isLight: Boolean,
    onThemeButtonPositioned: (Offset) -> Unit,
    onToggleTheme: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val spec = LiquidGlassSpec.of(isLight)
    // 单一连续多段渐变：状态栏与标题区全实防撞字，下方 22dp 丝滑无断层渐隐至透明
    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(
                Brush.verticalGradient(
                    0.00f to spec.pageCanvas,
                    0.64f to spec.pageCanvas,
                    0.76f to spec.pageCanvas.copy(alpha = 0.86f),
                    0.87f to spec.pageCanvas.copy(alpha = 0.44f),
                    0.95f to spec.pageCanvas.copy(alpha = 0.12f),
                    1.00f to Color.Transparent,
                ),
            )
            .statusBarsPadding()
            .padding(bottom = 18.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = when (activeTab) {
                    "discover" -> "新发现"
                    "search" -> "搜索"
                    "plugins" -> "我的"
                    else -> "主页"
                },
                color = spec.foregroundInk,
                fontSize = 28.sp,
                fontWeight = FontWeight.Bold,
            )

            LiquidGlassOrbButton(
                size = 38.dp,
                isLight = isLight,
                modifier = Modifier.onGloballyPositioned { coords ->
                    val pos = coords.positionInRoot()
                    onThemeButtonPositioned(
                        Offset(
                            pos.x + coords.size.width / 2f,
                            pos.y + coords.size.height / 2f,
                        ),
                    )
                },
                onClick = onToggleTheme,
            ) {
                CodaIcon(
                    kind = if (isDarkTheme) CodaIconKind.ThemeLight else CodaIconKind.ThemeDark,
                    tint = spec.foregroundInk,
                    size = 18.dp,
                )
            }
        }
    }
}
