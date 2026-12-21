// Android 顶部悬浮操作栏与滚动溶解渐变雾幕组件：集成真实登录用户圆形头像、设置、深浅主题切换、本机导入与刷新按钮。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel

@Composable
fun MainHeaderBar(
    activeTab: String,
    isDarkTheme: Boolean,
    isLight: Boolean,
    bridgeOnline: Boolean,
    loggedInAccount: PlatformAccountModel?,
    headerAvatarBmp: ImageBitmap?,
    onOpenPlatforms: () -> Unit,
    onToggleSettings: () -> Unit,
    onThemeButtonPositioned: (Offset) -> Unit,
    onToggleTheme: () -> Unit,
    onImportLocalAudio: () -> Unit,
    onRefreshBridge: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val spec = LiquidGlassSpec.of(isLight)
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(spec.pageCanvas)
                .padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = when (activeTab) {
                    "search" -> "搜索"
                    "library" -> "音乐库"
                    "plugins" -> "平台与账号"
                    "settings" -> "设置与关于"
                    else -> "主页"
                },
                color = spec.foregroundInk,
                fontSize = 28.sp,
                fontWeight = FontWeight.Bold,
            )
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                LiquidGlassOrbButton(
                    size = 38.dp,
                    isLight = isLight,
                    onClick = onOpenPlatforms,
                ) {
                    if (headerAvatarBmp != null) {
                        Image(
                            bitmap = headerAvatarBmp,
                            contentDescription = loggedInAccount?.nickname ?: "账号",
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .size(34.dp)
                                .clip(CircleShape),
                        )
                    } else if (loggedInAccount != null) {
                        Text(
                            text = loggedInAccount.nickname.take(1).uppercase().ifEmpty { "友" },
                            color = spec.foregroundInk,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    } else {
                        CodaIcon(
                            kind = CodaIconKind.Platforms,
                            tint = spec.foregroundInk,
                            size = 18.dp,
                            active = activeTab == "plugins",
                        )
                    }
                }

                LiquidGlassOrbButton(
                    size = 38.dp,
                    isLight = isLight,
                    onClick = onToggleSettings,
                ) {
                    CodaIcon(
                        kind = CodaIconKind.Settings,
                        tint = if (activeTab == "settings") spec.activeAccent else spec.secondaryInk,
                        size = 18.dp,
                        active = activeTab == "settings",
                    )
                }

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

                LiquidGlassOrbButton(
                    size = 38.dp,
                    isLight = isLight,
                    onClick = onImportLocalAudio,
                ) {
                    CodaIcon(kind = CodaIconKind.LocalMusic, tint = spec.foregroundInk, size = 18.dp)
                }

                LiquidGlassOrbButton(
                    size = 38.dp,
                    isLight = isLight,
                    onClick = onRefreshBridge,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = "刷新",
                        tint = if (bridgeOnline) {
                            if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80)
                        } else {
                            spec.foregroundInk
                        },
                        modifier = Modifier.size(18.dp),
                    )
                }
            }
        }

        // 顶部柔和溶解渐变雾幕，让滚动上滑内容自然淡出而不与操作球冲突
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(22.dp)
                .background(
                    Brush.verticalGradient(
                        colors = listOf(
                            spec.pageCanvas,
                            spec.pageCanvas.copy(alpha = 0.62f),
                            Color.Transparent,
                        ),
                    ),
                ),
        )
    }
}
