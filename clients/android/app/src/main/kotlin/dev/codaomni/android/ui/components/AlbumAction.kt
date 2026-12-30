// 专辑页与曲目行共用无底色操作图标，独立保留热区和语义。
package dev.codaomni.android.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

@Composable
internal fun AlbumAction(
    glyph: CodaSfGlyph,
    label: String,
    ink: Color,
    onClick: () -> Unit,
    compact: Boolean = false,
    enabled: Boolean = true,
    active: Boolean? = null,
) {
    Box(
        Modifier.size(if (compact) 40.dp else 48.dp)
            .semantics {
                contentDescription = label
                if (active != null) selected = active
            }
            .iosTactileClickable(enabled = enabled, pressedScale = .89f, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        val tint = if (enabled) ink else ink.copy(alpha = .42f)
        val side = if (compact) 22.dp else 27.dp
        when (glyph) {
            CodaSfGlyph.PlaylistAdd, CodaSfGlyph.Info -> Canvas(Modifier.size(side)) {
                val unit = size.width / 24f
                fun stroke(x: Float, y: Float, endX: Float, endY: Float, weight: Float) {
                    drawLine(tint, Offset(x * unit, y * unit), Offset(endX * unit, endY * unit),
                        weight * unit, StrokeCap.Round)
                }
                if (glyph == CodaSfGlyph.Info) {
                    val weight = if (active == true) 3.8f else 3f
                    drawCircle(tint, 1.85f * unit, Offset(12f * unit, 4.6f * unit))
                    stroke(9.8f, 10f, 12.1f, 10f, weight)
                    stroke(12.1f, 10f, 12.1f, 19.6f, weight)
                    stroke(9.2f, 19.6f, 15f, 19.6f, weight)
                } else {
                    stroke(2.8f, 5f, 20.4f, 5f, 2.35f)
                    stroke(2.8f, 11f, 11.4f, 11f, 2.35f)
                    stroke(2.8f, 17f, 9.2f, 17f, 2.35f)
                    stroke(13.4f, 15.9f, 21.6f, 15.9f, 2.25f)
                    stroke(17.5f, 11.8f, 17.5f, 20f, 2.25f)
                }
            }
            else -> CodaSfIcon(glyph, tint, side)
        }
    }
}
