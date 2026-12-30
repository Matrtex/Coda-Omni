// 唱片目录浮层沿用播放胶囊同源光学参数，统一内页文字层级。
package dev.codaomni.android.ui.components

import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*

internal object PanelTypography {
    val title = TextStyle(fontSize = 18.sp, lineHeight = 24.sp, letterSpacing = (-0.3).sp, fontWeight = FontWeight.Bold)
    val section = TextStyle(fontSize = 13.sp, lineHeight = 17.sp, letterSpacing = 0.1.sp, fontWeight = FontWeight.SemiBold)
    val item = TextStyle(fontSize = 15.5.sp, lineHeight = 21.sp, letterSpacing = (-0.2).sp, fontWeight = FontWeight.SemiBold)
    val value = TextStyle(fontSize = 13.5.sp, lineHeight = 18.sp, fontWeight = FontWeight.Normal, fontFeatureSettings = "tnum")
}

internal fun Modifier.menuGlass(spec: LiquidGlassSpec, radius: Dp) = iosLiquidGlass(
    cornerRadius = radius,
    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(spec.isLight),
    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(spec.isLight),
    elevation = 8.dp,
    isLight = spec.isLight,
)
