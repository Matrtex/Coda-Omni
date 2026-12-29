// 正在播放底栏的玻璃面板按钮与角标。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape

@Composable
internal fun PanelIconButton(
    glyph: CodaSfGlyph,
    active: Boolean,
    badge: String = "",
    onClick: () -> Unit,
) {
    Box(contentAlignment = Alignment.Center) {
        LiquidGlassOrbButton(42.dp, onClick, isLight = active) {
            CodaSfIcon(glyph = glyph, tint = if (active) Color(0xFF14151B) else Color.White.copy(alpha = 0.90f), size = 18.dp)
        }
        if (badge.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .offset(x = 5.dp, y = (-3).dp)
                    .clip(IosSquircleShape(99.dp))
                    .background(Color(0xE0181A22))
                    .padding(horizontal = 4.5.dp, vertical = 1.dp),
            ) {
                Text(text = badge, color = Color.White, fontSize = 8.5.sp, fontWeight = FontWeight.Bold, lineHeight = 10.sp, maxLines = 1, softWrap = false)
            }
        }
    }
}
