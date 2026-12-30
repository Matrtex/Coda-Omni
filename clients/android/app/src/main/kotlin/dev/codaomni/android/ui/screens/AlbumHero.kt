// 专辑的小封面独立排版，标题、歌手和操作区不参与图片取景。
package dev.codaomni.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.LiquidGlassOrbButton
import dev.codaomni.android.ui.components.iosTactileClickable

@Composable
internal fun AlbumHero(
    title: String,
    image: ImageBitmap?,
    tone: ArtistTonePalette,
    canPlay: Boolean,
    infoExpanded: Boolean,
    subtitle: String,
    subtitleClickable: (() -> Unit)?,
    metaLine: String,
    onBack: () -> Unit,
    onToggleInfo: () -> Unit,
    onPlayAll: () -> Unit,
    onRightOrbClick: () -> Unit,
) {
    val split = LocalSplitHero.current
    val ink = tone.contrast.inkPrimary
    val light = tone.contrast.isBrightBackdrop
    val frame = if (split) Modifier.verticalScroll(rememberScrollState()) else Modifier.statusBarsPadding()
    Column(
        modifier = Modifier.fillMaxWidth().then(frame).padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val side = minOf(176.dp, maxWidth * 0.48f, (maxWidth - 96.dp).coerceAtLeast(48.dp))
            LiquidGlassOrbButton(38.dp, onBack, isLight = light) {
                CodaSfIcon(CodaSfGlyph.ChevronLeft, tint = ink, size = 15.dp, contentDescription = "返回")
            }
            LiquidGlassOrbButton(38.dp, onToggleInfo, Modifier.align(Alignment.TopEnd), light) {
                CodaSfIcon(CodaSfGlyph.More, tint = ink, size = 16.dp, contentDescription = "专辑更多信息")
            }
            Box(Modifier.align(Alignment.Center).size(side), contentAlignment = Alignment.Center) {
                if (image != null) {
                    val ratio = image.width.toFloat() / image.height
                    // 渐变挂在实际图片上，非方图的留白不进入高度计算。
                    Image(
                        image, "专辑封面", contentScale = ContentScale.Fit,
                        modifier = Modifier.aspectRatio(ratio).drawWithContent {
                            drawContent()
                            drawRect(Brush.verticalGradient(0.85f to Color.Transparent, 1f to tone.canvasTop))
                        },
                    )
                } else {
                    Box(Modifier.fillMaxSize().background(tone.contrast.surface), contentAlignment = Alignment.Center) {
                        CodaSfIcon(CodaSfGlyph.MusicNote, tint = tone.contrast.inkMuted, size = 44.dp)
                    }
                }
            }
        }
        Text(
            title, color = ink, fontSize = 23.sp, fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis,
        )
        if (subtitle.isNotBlank()) {
            Row(
                modifier = if (subtitleClickable == null) Modifier else
                    Modifier.iosTactileClickable(role = Role.Button, onClick = subtitleClickable),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(subtitle, Modifier.weight(1f, fill = false), color = ink, fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (subtitleClickable != null) CodaSfIcon(CodaSfGlyph.ChevronRight, tint = ink, size = 11.dp)
            }
        }
        if (metaLine.isNotBlank()) {
            Text(metaLine, color = tone.contrast.inkSecondary, fontSize = 12.sp, textAlign = TextAlign.Center,
                lineHeight = 16.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        HeroActionOrbsRow(
            tone, light, canPlay, infoExpanded, "专辑介绍", "播放专辑", CodaSfGlyph.PlaylistAdd,
            "加入播放队列", canPlay, onToggleInfo, onPlayAll, onRightOrbClick,
        )
    }
}
