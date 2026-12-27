// Android 主页面顶栏提供左侧抽屉入口和右侧主题切换。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.windowInsetsPadding
import dev.codaomni.android.LocalPane
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.material3.Icon
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Menu
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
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
    onOpenPlatformManager: (() -> Unit)? = null,
    onOpenDrawer: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val spec = LiquidGlassSpec.of(isLight)
    val narrow = LocalPane.current.width < 360.dp
    // 单一连续多段渐变：状态栏与标题区全实防撞字，下方 22dp 丝滑无断层渐隐至透明
    Column(
        modifier = modifier
            .fillMaxWidth()
            .pageBackground(spec) {
                verticalMask(
                    0f, size.height,
                    0f to 1f, 0.64f to 1f, 0.76f to 0.86f, 0.87f to 0.44f, 0.95f to 0.12f, 1f to 0f,
                )
            }
            .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
            .padding(bottom = 18.dp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = if (narrow) 10.dp else 20.dp).padding(top = 12.dp, bottom = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            LiquidGlassOrbButton(
                size = 40.dp,
                isLight = isLight,
                onClick = onOpenDrawer,
            ) {
                Icon(Icons.Default.Menu, "打开导航菜单", tint = spec.foregroundInk)
            }
            Text(
                modifier = Modifier.weight(1f).padding(horizontal = 12.dp),
                text = when (activeTab) {
                    "discover" -> "新发现"
                    "search" -> "搜索"
                    "plugins" -> "我的"
                    else -> "主页"
                },
                color = spec.foregroundInk,
                fontSize = minOf(28f, 32f / LocalDensity.current.fontScale).sp,
                overflow = TextOverflow.Ellipsis,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                softWrap = false,
            )

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (activeTab == "plugins" && onOpenPlatformManager != null) {
                    LiquidGlassOrbButton(
                        size = 38.dp,
                        isLight = isLight,
                        modifier = Modifier.semantics { contentDescription = "音乐平台与账号管理" },
                        onClick = onOpenPlatformManager,
                    ) {
                        CodaIcon(
                            kind = CodaIconKind.AllPlatforms,
                            tint = spec.foregroundInk,
                            size = 17.dp,
                        )
                    }
                }

                LiquidGlassOrbButton(
                    size = 38.dp,
                    isLight = isLight,
                    modifier = Modifier
                        .semantics { contentDescription = "切换深浅主题" }
                        .onGloballyPositioned { coords ->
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
}
