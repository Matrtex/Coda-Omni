// 音乐大屏无胶囊裸控播控台（底栏 4 颗统一液态玻璃功能球：音质切换 / 评论 / 队列 / 更多）与 iOS Apple Music 风格清透液态玻璃「更多」上下文菜单。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.FluidColors
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassOpticalParams
import dev.codaomni.android.ui.components.drawSoftCapsuleAmbientShadow
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.MusicFormatters

@Composable
internal fun NowPlayingDeck(
    fraction: Float,
    elapsed: Long,
    remaining: Long,
    quality: String,
    playing: Boolean,
    compact: Boolean,
    onQuality: (() -> Unit)?,
    onPreview: (Float) -> Unit,
    onCommit: (Float) -> Unit,
    onCancel: () -> Unit,
    onPrev: () -> Unit,
    onPlay: () -> Unit,
    onNext: () -> Unit,
    onMore: () -> Unit,
    accentPalette: NowPlayingAccentPalette = deriveNowPlayingPalette(FluidColors.seeded("default")),
    onOpenQuality: (() -> Unit)? = null,
    qualityMenuOpen: Boolean = false,
    onOpenQueue: (() -> Unit)? = null,
    onOpenComments: (() -> Unit)? = null,
    commentBadge: String = "",
) {
    Column(
        modifier = if (compact) {
            Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(horizontal = 4.dp, vertical = 2.dp)
        } else {
            Modifier.fillMaxWidth()
        },
    ) {
        // 1. 极细晶透水滴进度条（封面主色柔光填充）
        FluidThinScrubber(
            fraction = fraction,
            trackBgColor = Color.White.copy(alpha = 0.22f),
            trackFillColor = accentPalette.scrubberFill,
            onScrubStartOrMove = onPreview,
            onScrubEnd = onCommit,
            onCancel = onCancel,
        )

        // 2. 时间轴与居中封面点缀色音质标
        Row(
            modifier = Modifier.fillMaxWidth().padding(top = 1.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = MusicFormatters.formatDuration(elapsed),
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
            Row(
                modifier = Modifier.weight(1f, fill = false)
                    .clip(IosSquircleShape(99.dp))
                    .then(
                        if (onQuality == null) Modifier else Modifier.clickable(onClickLabel = "切换播放音质", onClick = onQuality),
                    )
                    .padding(horizontal = 10.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.AudioQuality,
                    tint = accentPalette.textAccent,
                    size = 12.dp,
                )
                Text(
                    text = quality.ifBlank { "无损原声" },
                    color = accentPalette.textAccent,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Text(
                text = "-${MusicFormatters.formatDuration(remaining)}",
                color = Color.White.copy(alpha = 0.68f),
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
                maxLines = 1,
            )
        }

        Spacer(Modifier.height(if (compact) 4.dp else 14.dp))

        // 3. 主三键播控（零胶囊底板，通透纯色/微染液态光泽）
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = if (compact) Arrangement.SpaceBetween else Arrangement.SpaceEvenly,
        ) {
            val pane = dev.codaomni.android.LocalPane.current
            if (compact && (!pane.landscapePlayer || pane.width >= 540.dp)) {
                Spacer(Modifier.size(40.dp))
            }
            IconButton(onClick = onPrev, modifier = Modifier.size(if (compact) 44.dp else 56.dp)) {
                CodaSfIcon(CodaSfGlyph.Backward, contentDescription = "上一首", tint = accentPalette.iconTint, size = if (compact) 25.dp else 30.dp)
            }
            IconButton(onClick = onPlay, modifier = Modifier.size(if (compact) 52.dp else 68.dp)) {
                CodaSfIcon(
                    if (playing) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                    contentDescription = if (playing) "暂停" else "播放",
                    tint = Color.White,
                    size = if (compact) 32.dp else 40.dp,
                )
            }
            IconButton(onClick = onNext, modifier = Modifier.size(if (compact) 44.dp else 56.dp)) {
                CodaSfIcon(CodaSfGlyph.Forward, contentDescription = "下一首", tint = accentPalette.iconTint, size = if (compact) 25.dp else 30.dp)
            }
            if (compact) {
                IconButton(onClick = onMore, modifier = Modifier.size(40.dp)) {
                    CodaSfIcon(CodaSfGlyph.More, contentDescription = "更多", tint = accentPalette.iconTint, size = 18.dp)
                }
            }
        }

        // 4. 竖屏底栏功能区：4 颗均匀排布的统一液态玻璃功能球（音质切换 · 评论 · 队列 · 更多）
        if (!compact && (onOpenQuality != null || onOpenComments != null || onOpenQueue != null)) {
            Spacer(Modifier.height(18.dp))
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                if (onOpenQuality != null) {
                    NowPlayingGlassIconOrb(
                        glyph = CodaSfGlyph.AudioQuality,
                        contentDescription = "音质切换",
                        palette = accentPalette,
                        active = qualityMenuOpen,
                        onClick = onOpenQuality,
                        size = 44.dp,
                        iconSize = 19.dp,
                    )
                }
                if (onOpenComments != null) {
                    Box(contentAlignment = Alignment.Center) {
                        NowPlayingGlassIconOrb(
                            glyph = CodaSfGlyph.Comments,
                            contentDescription = "评论",
                            palette = accentPalette,
                            onClick = onOpenComments,
                            size = 44.dp,
                            iconSize = 18.5.dp,
                        )
                        if (commentBadge.isNotEmpty()) {
                            Box(
                                modifier = Modifier
                                    .align(Alignment.TopEnd)
                                    .offset(x = 12.dp, y = (-6).dp)
                                    .iosLiquidGlass(
                                        cornerRadius = 99.dp,
                                        tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                                        elevation = 6.dp,
                                        isLight = false,
                                        blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                                    )
                                    .padding(horizontal = 5.dp, vertical = 1.5.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = commentBadge,
                                    color = Color.White.copy(alpha = 0.96f),
                                    fontSize = 8.sp,
                                    lineHeight = 9.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                }
                if (onOpenQueue != null) {
                    NowPlayingGlassIconOrb(
                        glyph = CodaSfGlyph.Queue,
                        contentDescription = "播放队列",
                        palette = accentPalette,
                        onClick = onOpenQueue,
                        size = 44.dp,
                        iconSize = 18.5.dp,
                    )
                }
                NowPlayingGlassIconOrb(
                    glyph = CodaSfGlyph.More,
                    contentDescription = "更多",
                    palette = accentPalette,
                    onClick = onMore,
                    size = 44.dp,
                    iconSize = 18.5.dp,
                )
            }
        } else if (!compact) {
            // 独立单测直接调用 NowPlayingDeck 时仍保留“更多”入口可达
            Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                IconButton(onClick = onMore) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.More,
                        tint = accentPalette.iconTint,
                        size = 18.dp,
                        contentDescription = "更多",
                        modifier = Modifier.semantics { contentDescription = "更多" },
                    )
                }
            }
        }
    }
}

private fun loopModeGlyph(mode: String): CodaSfGlyph = when {
    mode.contains("随机") -> CodaSfGlyph.Shuffle
    mode.contains("单曲") -> CodaSfGlyph.RepeatOne
    mode.contains("顺序") -> CodaSfGlyph.Sequence
    else -> CodaSfGlyph.RepeatAll
}

/** iOS Apple Music 风格清透液态玻璃「更多」紧凑上下文菜单：无全屏发黑遮罩、复用播放胶囊同套液态玻璃材质、分组清晰带纤细线性图标。 */
@Composable
internal fun BoxScope.PlaybackToolsOverlay(
    visible: Boolean,
    anchorTop: Boolean,
    mode: String,
    minutes: Int,
    qualityLabel: String,
    lyrics: Boolean,
    badge: String,
    queueSize: Int,
    onMode: () -> Unit,
    onTimer: () -> Unit,
    onQuality: () -> Unit,
    onLyrics: () -> Unit,
    onComments: () -> Unit,
    onQueue: () -> Unit,
    onClose: () -> Unit,
) {
    if (visible) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onClose,
                ),
        )
    }

    val alignment = if (anchorTop) Alignment.CenterEnd else Alignment.BottomEnd
    val pivot = if (anchorTop) TransformOrigin(0.92f, 0.15f) else TransformOrigin(0.92f, 1f)
    val outerPad = if (anchorTop) {
        Modifier.safeDrawingPadding().padding(end = 24.dp, top = 76.dp)
    } else {
        Modifier.safeDrawingPadding().padding(end = 24.dp, bottom = 78.dp)
    }

    AnimatedVisibility(
        visible = visible,
        modifier = Modifier.align(alignment).then(outerPad),
        enter = scaleIn(
            initialScale = 0.86f,
            transformOrigin = pivot,
            animationSpec = spring(dampingRatio = 0.78f, stiffness = 400f),
        ) + fadeIn(tween(150)),
        exit = scaleOut(
            targetScale = 0.90f,
            transformOrigin = pivot,
            animationSpec = tween(130),
        ) + fadeOut(tween(115)),
    ) {
        Column(
            modifier = Modifier
                .width(232.dp)
                .drawBehind {
                    drawSoftCapsuleAmbientShadow(
                        left = 0f,
                        top = 0f,
                        width = size.width,
                        height = size.height,
                        cornerRadius = 22.dp.toPx(),
                        isLight = false,
                    )
                }
                .iosLiquidGlass(
                    cornerRadius = 22.dp,
                    tintAlpha = LiquidGlassOpticalParams.unifiedRequestedTint(isLight = false),
                    elevation = 16.dp,
                    isLight = false,
                    blurRadius = LiquidGlassOpticalParams.unifiedBlurRadiusDp(isLight = false),
                )
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {})
                .verticalScroll(rememberScrollState())
                .padding(vertical = 6.dp),
        ) {
            ContextMenuRow(
                glyph = loopModeGlyph(mode),
                title = "播放模式",
                value = mode,
                onClick = onMode,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.Timer,
                title = "睡眠定时",
                value = if (minutes > 0) "${minutes} 分钟" else "关闭",
                onClick = onTimer,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.AudioQuality,
                title = "播放音质",
                value = qualityLabel.substringBefore(" · ").ifBlank { "默认" },
                onClick = onQuality,
            )

            // 精致分组隔带
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 4.dp)
                    .height(4.dp)
                    .background(Color.White.copy(alpha = 0.06f)),
            )

            ContextMenuRow(
                glyph = if (lyrics) CodaSfGlyph.AlbumCover else CodaSfGlyph.Lyrics,
                title = if (lyrics) "返回封面" else "歌词",
                value = "",
                onClick = onLyrics,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.Comments,
                title = "评论",
                value = badge,
                onClick = onComments,
            )
            MenuHairline()
            ContextMenuRow(
                glyph = CodaSfGlyph.Queue,
                title = "播放队列",
                value = if (queueSize > 0) "$queueSize 首" else "",
                onClick = onQueue,
            )
        }
    }
}

@Composable
private fun MenuHairline() {
    HorizontalDivider(
        modifier = Modifier.padding(start = 44.dp, end = 14.dp),
        color = Color.White.copy(alpha = 0.10f),
        thickness = 0.5.dp,
    )
}

@Composable
private fun ContextMenuRow(
    glyph: CodaSfGlyph,
    title: String,
    value: String,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(44.dp)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        CodaSfIcon(
            glyph = glyph,
            tint = Color.White.copy(alpha = 0.88f),
            size = 16.5.dp,
        )
        Text(
            text = title,
            color = Color.White.copy(alpha = 0.96f),
            fontSize = 14.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (value.isNotBlank()) {
            Text(
                text = value,
                color = Color.White.copy(alpha = 0.62f),
                fontSize = 12.sp,
                fontWeight = FontWeight.Normal,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
