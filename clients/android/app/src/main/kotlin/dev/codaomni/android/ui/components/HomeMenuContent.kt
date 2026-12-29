// 唱片目录浮层沿用播放胶囊同源光学参数，统一内页文字层级。
package dev.codaomni.android.ui.components

import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*

internal object PanelTypography {
    val title = TextStyle(fontSize = 17.sp, lineHeight = 23.sp, letterSpacing = (-0.25).sp, fontWeight = FontWeight.SemiBold)
    val section = TextStyle(fontSize = 12.sp, lineHeight = 16.sp, letterSpacing = 0.2.sp, fontWeight = FontWeight.SemiBold)
    val item = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, letterSpacing = (-0.15).sp, fontWeight = FontWeight.Medium)
    val value = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum")
}

internal fun Modifier.menuGlass(spec: LiquidGlassSpec, radius: Dp) = iosLiquidGlass(
    cornerRadius = radius,
    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
    elevation = 8.dp,
    isLight = spec.isLight,
)
