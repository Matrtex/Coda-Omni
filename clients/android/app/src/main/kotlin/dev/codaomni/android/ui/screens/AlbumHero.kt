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
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import dev.codaomni.android.ui.components.Ios27GlassOptics
import dev.codaomni.android.ui.components.LocalKyantBackdrop
import dev.codaomni.android.ui.components.kyantLiquidGlass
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
    val frame = if (split) Modifier.verticalScroll(rememberScrollState()) else Modifier.statusBarsPadding()
    // 页面本身在主取景层内部，单独录制按钮背面的专辑画布，避免递归采样。
    val backdrop = rememberLayerBackdrop()
    Box(Modifier.fillMaxWidth()) {
        Box(Modifier.matchParentSize().layerBackdrop(backdrop).background(tone.canvasTop))
        CompositionLocalProvider(LocalKyantBackdrop provides backdrop) {
            Column(
                modifier = Modifier.fillMaxWidth().then(frame).padding(horizontal = 16.dp, vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val side = minOf(176.dp, maxWidth * 0.48f, (maxWidth - 96.dp).coerceAtLeast(48.dp))
                    AlbumGlassButton(CodaSfGlyph.ChevronLeft, "返回", tone, onBack)
                    AlbumGlassButton(CodaSfGlyph.More, "专辑更多信息", tone, onToggleInfo, Modifier.align(Alignment.TopEnd))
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
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(17.dp)) {
                    AlbumGlassButton(CodaSfGlyph.Info, "专辑介绍", tone, onToggleInfo, side = 42.dp, active = infoExpanded)
                    HeroPlayButton(tone, canPlay, "播放专辑", onPlayAll)
                    AlbumGlassButton(CodaSfGlyph.PlaylistAdd, "加入播放队列", tone, onRightOrbClick, side = 42.dp, enabled = canPlay)
                }
            }
        }
    }
}

@Composable
private fun AlbumGlassButton(
    glyph: CodaSfGlyph,
    label: String,
    tone: ArtistTonePalette,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    side: Dp = 38.dp,
    enabled: Boolean = true,
    active: Boolean? = null,
) {
    val light = tone.contrast.isBrightBackdrop
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val glow = animateFloatAsState(if (pressed) 1f else 0f, spring(.8f, 420f), label = "albumPress")
    Box(
        modifier.size(48.dp)
            .semantics { if (active != null) selected = active }
            .clickable(interaction, null, enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(side)
                .graphicsLayer {
                    scaleX = 1f - .045f * glow.value
                    scaleY = scaleX
                }
                .kyantLiquidGlass(
                    cornerRadius = 99.dp,
                    isLight = light,
                    elevation = if (light) 8.dp else 12.dp,
                    dockSurfaceColor = Ios27GlassOptics.miniPlayerSurfaceColor(light),
                    blurDp = Ios27GlassOptics.MiniPlayerBlurDp,
                    refractionHeight = Ios27GlassOptics.MiniPlayerRefractionHeightDp,
                    refractionAmount = Ios27GlassOptics.MiniPlayerRefractionAmountDp,
                    pressGlowProvider = { glow.value },
                ),
            contentAlignment = Alignment.Center,
        ) {
            CodaSfIcon(
                glyph, tint = tone.contrast.inkPrimary.copy(alpha = if (enabled) 1f else .45f),
                size = if (active == true) 24.dp else 20.dp, contentDescription = label,
            )
        }
    }
}
