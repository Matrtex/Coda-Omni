// Android 正在播放页底部常驻播控台：晶透进度条、音质胶囊、播放控制行与 Apple Music 风格功能底栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.MusicFormatters

/** 自适应底部播控区域：封面态与手动展开态展示完整播控台，歌词模式下点击按钮显式收起为 44dp 微光底条，绝不自动收起。 */
@Composable
internal fun NowPlayingAdaptiveBottomArea(
    showFullDeck: Boolean,
    isLyricsMode: Boolean,
    lyricsProgress: Float,
    shownFraction: Float,
    displayedPos: Long,
    remainMs: Long,
    qualityLabel: String,
    qualityMenuOpen: Boolean,
    isPlaying: Boolean,
    loopMode: LoopMode,
    sleepMinutesLeft: Int,
    audioOutputLabel: String,
    audioOutputMenuOpen: Boolean,
    commentBadge: String,
    lyricsActive: Boolean,
    commentsActive: Boolean,
    queueActive: Boolean,
    actionDockExpanded: Boolean,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
    onToggleQualityMenu: () -> Unit,
    onToggleAudioOutput: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onPrev: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onToggleLyrics: () -> Unit,
    onToggleActionDock: () -> Unit,
    onToggleComments: () -> Unit,
    onToggleQueue: () -> Unit,
    onExitLyrics: () -> Unit,
    onExpandLyricsControls: () -> Unit,
    onCollapseLyricsControls: () -> Unit,
) {
    AnimatedVisibility(
        visible = showFullDeck,
        enter = expandVertically(spring(dampingRatio = 0.86f, stiffness = 340f)) + fadeIn(tween(180)),
        exit = shrinkVertically(spring(dampingRatio = 0.88f, stiffness = 340f)) + fadeOut(tween(140)),
    ) {
        NowPlayingBottomDeck(
            isLyricsMode = isLyricsMode,
            lyricsProgress = lyricsProgress,
            shownFraction = shownFraction,
            displayedPos = displayedPos,
            remainMs = remainMs,
            qualityLabel = qualityLabel,
            qualityMenuOpen = qualityMenuOpen,
            isPlaying = isPlaying,
            loopMode = loopMode,
            sleepMinutesLeft = sleepMinutesLeft,
            audioOutputLabel = audioOutputLabel,
            audioOutputMenuOpen = audioOutputMenuOpen,
            commentBadge = commentBadge,
            lyricsActive = lyricsActive,
            commentsActive = commentsActive,
            queueActive = queueActive,
            actionDockExpanded = actionDockExpanded,
            onScrubStartOrMove = onScrubStartOrMove,
            onScrubEnd = onScrubEnd,
            onToggleQualityMenu = onToggleQualityMenu,
            onToggleAudioOutput = onToggleAudioOutput,
            onCycleLoopMode = onCycleLoopMode,
            onPrev = onPrev,
            onTogglePlay = onTogglePlay,
            onNext = onNext,
            onCycleSleepTimer = onCycleSleepTimer,
            onToggleLyrics = onToggleLyrics,
            onToggleActionDock = onToggleActionDock,
            onToggleComments = onToggleComments,
            onToggleQueue = onToggleQueue,
            onCollapseLyricsControls = onCollapseLyricsControls,
        )
    }

    AnimatedVisibility(
        visible = !showFullDeck,
        enter = expandVertically(spring(dampingRatio = 0.86f, stiffness = 340f)) + fadeIn(tween(180)),
        exit = shrinkVertically(tween(140)) + fadeOut(tween(110)),
    ) {
        PureLyricsWhisperBar(
            fraction = shownFraction,
            isPlaying = isPlaying,
            onTogglePlay = onTogglePlay,
            onExitLyrics = onExitLyrics,
            onExpandControls = onExpandLyricsControls,
        )
    }
}

/** 纯净专注歌词模式极简底条：仅占 ~44dp，呈现微光细丝进度线 + 返回封面 / 播放暂停 / 展开完整播控，把 80%+ 屏幕让给歌词。 */
@Composable
internal fun PureLyricsWhisperBar(
    fraction: Float,
    isPlaying: Boolean,
    onTogglePlay: () -> Unit,
    onExitLyrics: () -> Unit,
    onExpandControls: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .pointerInput(Unit) {
                var totalDy = 0f
                detectVerticalDragGestures(
                    onDragStart = { totalDy = 0f },
                    onVerticalDrag = { _, dy -> totalDy += dy },
                    onDragEnd = { if (totalDy < -36f) onExpandControls() },
                )
            }
            .padding(top = 4.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(2.5.dp)
                .clip(IosSquircleShape(99.dp))
                .background(Color.White.copy(alpha = 0.16f))
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onExpandControls,
                ),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(fraction.coerceIn(0.01f, 1f))
                    .fillMaxHeight()
                    .clip(IosSquircleShape(99.dp))
                    .background(Color.White.copy(alpha = 0.64f)),
            )
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(34.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.14f))
                    .semantics { contentDescription = "返回封面视图" }
                    .clickable(onClick = onExitLyrics),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Lyrics,
                    tint = Color.White.copy(alpha = 0.84f),
                    size = 15.dp,
                )
            }

            IconButton(
                onClick = onTogglePlay,
                modifier = Modifier.size(38.dp),
            ) {
                CodaSfIcon(
                    glyph = if (isPlaying) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                    contentDescription = "播放暂停",
                    tint = Color.White.copy(alpha = 0.90f),
                    size = 22.dp,
                    modifier = Modifier.offset(x = if (isPlaying) 0.dp else 1.5.dp),
                )
            }

            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.14f))
                    .semantics { contentDescription = "展开完整播控栏" }
                    .clickable(onClick = onExpandControls),
                contentAlignment = Alignment.Center,
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronDown,
                    tint = Color.White.copy(alpha = 0.84f),
                    size = 14.dp,
                    modifier = Modifier.graphicsLayer { rotationZ = 180f },
                )
            }
        }
    }
}

@Composable
internal fun NowPlayingBottomDeck(
    isLyricsMode: Boolean,
    lyricsProgress: Float,
    shownFraction: Float,
    displayedPos: Long,
    remainMs: Long,
    qualityLabel: String,
    qualityMenuOpen: Boolean,
    isPlaying: Boolean,
    loopMode: LoopMode,
    sleepMinutesLeft: Int,
    audioOutputLabel: String,
    audioOutputMenuOpen: Boolean,
    commentBadge: String,
    lyricsActive: Boolean,
    commentsActive: Boolean,
    queueActive: Boolean,
    actionDockExpanded: Boolean,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
    onToggleQualityMenu: () -> Unit,
    onToggleAudioOutput: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onPrev: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onToggleLyrics: () -> Unit,
    onToggleActionDock: () -> Unit,
    onToggleComments: () -> Unit,
    onToggleQueue: () -> Unit,
    onCollapseLyricsControls: () -> Unit,
) {
    val pillFadeState = animateFloatAsState(
        targetValue = if (actionDockExpanded) 0f else 1f,
        animationSpec = spring(dampingRatio = 0.84f, stiffness = 360f),
        visibilityThreshold = 0.001f,
        label = "audioPillYield",
    )
    Column(modifier = Modifier.fillMaxWidth()) {
        // 歌词模式下提供独立「收起播控」按钮，由用户主动控制功能区收起与展开
        AnimatedVisibility(
            visible = isLyricsMode,
            enter = expandVertically(spring(dampingRatio = 0.86f, stiffness = 340f)) + fadeIn(tween(160)),
            exit = shrinkVertically(tween(140)) + fadeOut(tween(120)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 2.dp, bottom = 4.dp),
                contentAlignment = Alignment.Center,
            ) {
                Row(
                    modifier = Modifier
                        .iosLiquidGlass(cornerRadius = 99.dp, tintAlpha = 0.20f, elevation = 3.dp, isLight = false)
                        .semantics { contentDescription = "收起播控栏" }
                        .clickable(onClick = onCollapseLyricsControls)
                        .padding(horizontal = 12.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.ChevronDown,
                        tint = Color.White.copy(alpha = 0.84f),
                        size = 11.dp,
                    )
                    Text(
                        text = "收起播控",
                        color = Color.White.copy(alpha = 0.82f),
                        fontSize = 10.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
        Spacer(modifier = Modifier.height(lerp(10.dp, 4.dp, lyricsProgress)))

        FluidThinScrubber(
            fraction = shownFraction,
            trackBgColor = Color.White.copy(alpha = 0.24f),
            trackFillColor = Color.White.copy(alpha = 0.95f),
            onScrubStartOrMove = onScrubStartOrMove,
            onScrubEnd = onScrubEnd,
        )

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = MusicFormatters.formatDuration(displayedPos),
                color = Color.White.copy(alpha = 0.66f),
                fontSize = 11.5.sp,
            )
            QualityPillTrigger(
                qualityLabel = qualityLabel,
                expanded = qualityMenuOpen,
                onClick = onToggleQualityMenu,
            )
            Text(
                text = "-${MusicFormatters.formatDuration(remainMs)}",
                color = Color.White.copy(alpha = 0.66f),
                fontSize = 11.5.sp,
            )
        }

        Spacer(modifier = Modifier.height(lerp(18.dp, 10.dp, lyricsProgress)))

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onCycleLoopMode) {
                val glyph = when (loopMode) {
                    LoopMode.SHUFFLE -> CodaSfGlyph.Shuffle
                    LoopMode.REPEAT_ONE -> CodaSfGlyph.RepeatOne
                    LoopMode.SEQUENCE -> CodaSfGlyph.Sequence
                    LoopMode.REPEAT_ALL -> CodaSfGlyph.RepeatAll
                }
                CodaSfIcon(
                    glyph = glyph,
                    contentDescription = "切换播放模式",
                    tint = Color.White.copy(alpha = if (loopMode == LoopMode.SEQUENCE) 0.68f else 0.92f),
                    size = 20.dp,
                )
            }
            IconButton(onClick = onPrev) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Backward,
                    contentDescription = "上一首",
                    tint = Color.White,
                    size = 30.dp,
                )
            }
            IconButton(onClick = onTogglePlay, modifier = Modifier.size(62.dp)) {
                CodaSfIcon(
                    glyph = if (isPlaying) CodaSfGlyph.Pause else CodaSfGlyph.Play,
                    contentDescription = "播放暂停",
                    tint = Color.White,
                    size = 38.dp,
                    modifier = Modifier.offset(x = if (isPlaying) 0.dp else 2.dp),
                )
            }
            IconButton(onClick = onNext) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Forward,
                    contentDescription = "下一首",
                    tint = Color.White,
                    size = 30.dp,
                )
            }
            IconButton(onClick = onCycleSleepTimer) {
                if (sleepMinutesLeft > 0) {
                    Text(
                        text = "${sleepMinutesLeft}m",
                        color = Color.White,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                } else {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Timer,
                        contentDescription = "睡眠定时",
                        tint = Color.White.copy(alpha = 0.80f),
                        size = 20.dp,
                    )
                }
            }
        }

        Spacer(modifier = Modifier.height(lerp(14.dp, 8.dp, lyricsProgress)))

        // 绝对几何对称底栏：左歌词圆钮、正中 100% 居中对齐输出胶囊、右侧水状黏性展开功能球
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(54.dp),
        ) {
            Box(modifier = Modifier.align(Alignment.CenterStart).padding(start = 4.dp)) {
                PanelIconButton(
                    glyph = CodaSfGlyph.Lyrics,
                    active = lyricsActive,
                    onClick = onToggleLyrics,
                )
            }

            val outputInteraction = remember { MutableInteractionSource() }
            val outputPressed by outputInteraction.collectIsPressedAsState()
            val outputPressGlowState = animateFloatAsState(
                targetValue = if (outputPressed) 1f else 0f,
                animationSpec = spring(dampingRatio = 0.80f, stiffness = 420f),
                visibilityThreshold = 0.001f,
                label = "audioOutputGlow",
            )
            val outputPressScaleState = animateFloatAsState(
                targetValue = if (outputPressed) 0.96f else 1f,
                animationSpec = spring(dampingRatio = 0.76f, stiffness = 460f),
                visibilityThreshold = 0.001f,
                label = "audioOutputScale",
            )
            val outputChevronState = animateFloatAsState(
                targetValue = if (audioOutputMenuOpen) 180f else 0f,
                animationSpec = spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium),
                visibilityThreshold = 0.2f,
                label = "audioOutputChevron",
            )
            Row(
                modifier = Modifier
                    .align(Alignment.Center)
                    .widthIn(max = 186.dp)
                    .graphicsLayer {
                        val fade = pillFadeState.value.coerceIn(0f, 1f)
                        alpha = fade
                        val s = (0.86f + 0.14f * fade) * outputPressScaleState.value
                        scaleX = s
                        scaleY = s
                    }
                    .iosLiquidGlass(
                        cornerRadius = 99.dp,
                        tintAlpha = if (audioOutputMenuOpen) 0.42f else 0.22f,
                        elevation = 5.dp,
                        isLight = false,
                        pressGlowProvider = { outputPressGlowState.value },
                    )
                    .clickable(
                        interactionSource = outputInteraction,
                        indication = null,
                        enabled = !actionDockExpanded,
                        onClick = onToggleAudioOutput,
                    )
                    .padding(start = 12.dp, end = 9.dp, top = 7.dp, bottom = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                CodaSfIcon(
                    glyph = CodaSfGlyph.Headphones,
                    tint = Color.White.copy(alpha = if (audioOutputMenuOpen) 0.98f else 0.88f),
                    size = 13.5.dp,
                )
                Text(
                    text = audioOutputLabel,
                    color = Color.White.copy(alpha = if (audioOutputMenuOpen) 0.98f else 0.88f),
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                CodaSfIcon(
                    glyph = CodaSfGlyph.ChevronDown,
                    contentDescription = "切换音频输出与音量",
                    tint = Color.White.copy(alpha = 0.78f),
                    size = 10.5.dp,
                    modifier = Modifier.graphicsLayer { rotationZ = outputChevronState.value },
                )
            }

            LiquidViscousActionDock(
                expanded = actionDockExpanded,
                commentBadge = commentBadge,
                commentsActive = commentsActive,
                queueActive = queueActive,
                onToggleExpanded = onToggleActionDock,
                onOpenComments = onToggleComments,
                onOpenQueue = onToggleQueue,
                modifier = Modifier.align(Alignment.CenterEnd),
            )
        }
    }
}
