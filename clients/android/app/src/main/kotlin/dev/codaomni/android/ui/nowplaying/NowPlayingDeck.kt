// Android 正在播放页底部常驻播控台：晶透进度条、音质胶囊、播放控制行与 Apple Music 风格功能底栏。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.shared.LoopMode
import dev.codaomni.shared.MusicFormatters

@Composable
internal fun NowPlayingBottomDeck(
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
    commentBadge: String,
    lyricsActive: Boolean,
    commentsActive: Boolean,
    queueActive: Boolean,
    actionDockExpanded: Boolean,
    onScrubStartOrMove: (Float) -> Unit,
    onScrubEnd: (Float) -> Unit,
    onToggleQualityMenu: () -> Unit,
    onCycleLoopMode: () -> Unit,
    onPrev: () -> Unit,
    onTogglePlay: () -> Unit,
    onNext: () -> Unit,
    onCycleSleepTimer: () -> Unit,
    onToggleLyrics: () -> Unit,
    onToggleActionDock: () -> Unit,
    onToggleComments: () -> Unit,
    onToggleQueue: () -> Unit,
) {
    val pillFade by animateFloatAsState(
        targetValue = if (actionDockExpanded) 0f else 1f,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 360f),
        label = "audioPillYield",
    )
    Column(modifier = Modifier.fillMaxWidth()) {
        Spacer(modifier = Modifier.height(lerp(10.dp, 6.dp, lyricsProgress)))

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

            if (pillFade > 0.02f) {
                Row(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .graphicsLayer {
                            alpha = pillFade
                            val s = 0.86f + 0.14f * pillFade
                            scaleX = s
                            scaleY = s
                        }
                        .iosLiquidGlass(
                            cornerRadius = 99.dp,
                            tintAlpha = 0.22f,
                            elevation = 5.dp,
                            isLight = false,
                        )
                        .padding(horizontal = 13.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    CodaSfIcon(
                        glyph = CodaSfGlyph.Headphones,
                        tint = Color.White.copy(alpha = 0.86f),
                        size = 13.5.dp,
                    )
                    Text(
                        text = audioOutputLabel,
                        color = Color.White.copy(alpha = 0.86f),
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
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
