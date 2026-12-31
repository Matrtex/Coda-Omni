// 全屏歌词视口、播放焦点与对齐、偏移工具。

package dev.codaomni.android.ui.nowplaying

import dev.codaomni.android.ui.components.iosTactileClickable
import dev.codaomni.android.ui.components.compactGlass
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricStatus

// 规范定稿：歌词默认严格采用统一左对齐（Apple Music 风格），仅在用户手动切换时才切居中。
internal const val DEFAULT_LYRICS_CENTER_ALIGNED = false

// 横竖舞台切换会更换组合位置，手动浏览进度和行对齐选择随歌曲保留。
internal class LyricViewport {
    var motion: LyricMotion? = null
    val translation = mutableStateOf(true)
    val alignment = mutableStateOf<Boolean?>(null)
}

internal val LocalLyricViewport = compositionLocalOf<LyricViewport?> { null }

@Composable
internal fun NowPlayingLyricsPanel(
    lyrics: List<LyricLineModel>,
    status: LyricStatus,
    cursor: LyricCursorModel,
    isPlaying: Boolean,
    lyricOffsetMs: Long,
    positionMs: Long = -1L,
    onAdjustLyricOffset: (Long) -> Unit,
    onSeek: (Long) -> Unit,
    showInlineTools: Boolean = true,
    onExitLyrics: (() -> Unit)? = null,
) {
    val viewport = LocalLyricViewport.current ?: remember(lyrics) { LyricViewport() }
    var showTranslation by viewport.translation
    var offsetControlsOpen by remember { mutableStateOf(false) }

    var alignOverride by viewport.alignment
    val centerAligned = alignOverride ?: DEFAULT_LYRICS_CENTER_ALIGNED
    val hasAnyTranslation = remember(lyrics) { lyrics.any { !it.translation.isNullOrBlank() } }
    val resolvedPlaybackFocus = remember(lyrics, cursor.lineIndex, positionMs, lyricOffsetMs) {
        LyricParser.resolveFocusIndex(lyrics, cursor.lineIndex, positionMs, lyricOffsetMs)
    }

    val target = resolvedPlaybackFocus.coerceAtLeast(0)
    val follow = remember(viewport) {
        viewport.motion ?: LyricMotion(target, lyrics.lastIndex).also { viewport.motion = it }
    }
    val baseFontSp = if (dev.codaomni.android.LocalPane.current.landscapePlayer) 22.sp else 25.sp
    val baseLineHeightSp = (baseFontSp.value * 37f / 26.5f).sp
    val reserveTools = showInlineTools && lyrics.firstOrNull()?.synced == true &&
        dev.codaomni.android.LocalPane.current.landscapePlayer
    val exitLyrics by rememberUpdatedState(onExitLyrics)
    Box(
        modifier = Modifier
            .fillMaxSize()
            .then(
                if (onExitLyrics != null) {
                    Modifier.pointerInput(Unit) {
                        detectTapGestures(onTap = { exitLyrics?.invoke() })
                    }
                } else {
                    Modifier
                },
            ),
    ) {
        val area = Modifier.fillMaxSize()
                .padding(bottom = if (reserveTools) 44.dp else 0.dp)
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen)
                .drawWithContent {
                    drawContent()
                    drawRect(
                        brush = Brush.verticalGradient(
                            0.0f to Color.Transparent,
                            0.14f to Color.Black,
                            0.82f to Color.Black,
                            1.0f to Color.Transparent,
                        ),
                        blendMode = BlendMode.DstIn,
                    )
                }
        if (lyrics.isEmpty()) {
            Box(area, contentAlignment = Alignment.Center) {
                Text(status.message, color = Color.White.copy(alpha = 0.60f), fontSize = 22.sp)
            }
        } else {
            val synced = lyrics.first().synced
            fun activeBacking(index: Int) = LyricParser.isBackingActive(lyrics[index], positionMs, lyricOffsetMs)
            LyricFlow(
                area, follow, lyrics.size, target, isPlaying && synced, baseFontSp, centerAligned,
                active = { it == resolvedPlaybackFocus || activeBacking(it) },
                backing = { lyrics[it].isBacking },
            ) { idx ->
                val line = lyrics[idx]
                AppleMusicLyricRow(
                    line = line,
                    isSingingActive = idx == resolvedPlaybackFocus && !follow.manual,
                    isBackingActive = activeBacking(idx) && !follow.manual,
                    isPlaying = isPlaying,
                    cursor = cursor,
                    positionMs = positionMs,
                    lyricOffsetMs = lyricOffsetMs,
                    centerAligned = centerAligned,
                    showTranslation = showTranslation,
                    baseFontSp = baseFontSp,
                    baseLineHeightSp = baseLineHeightSp,
                    trackingSp = 0.sp,
                    onTap = {
                        if (line.synced) {
                            follow.seek(idx)
                            onSeek((line.startMs - lyricOffsetMs).coerceAtLeast(0L))
                        } else {
                            exitLyrics?.invoke()
                        }
                    },
                )
            }
        }

        // 歌词视口底部悬浮角标：沉浸纯歌词态由右上角环形黏球菜单接管，独立预览/测试模式保留内联入口
        AnimatedVisibility(
            visible = showInlineTools && lyrics.firstOrNull()?.synced == true,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .padding(bottom = 6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (hasAnyTranslation) {
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .compactGlass(showTranslation)
                            .iosTactileClickable { showTranslation = !showTranslation },
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Translate,
                            contentDescription = "切换歌词翻译",
                            tint = if (showTranslation) Color(0xFF14151B) else Color.White,
                            size = 16.dp,
                        )
                    }
                } else if (!reserveTools) {
                    Spacer(modifier = Modifier.size(34.dp))
                }

                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    AnimatedVisibility(visible = offsetControlsOpen, enter = fadeIn(), exit = fadeOut()) {
                        Row(
                            modifier = Modifier
                                .compactGlass(false)
                                .padding(horizontal = 8.dp, vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                text = "-0.5s",
                                color = Color.White,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                                modifier = Modifier
                                    .clip(IosSquircleShape(99.dp))
                                    .iosTactileClickable { onAdjustLyricOffset(-500L) }
                                    .padding(horizontal = 5.dp, vertical = 2.dp),
                            )
                            Text(
                                text = "%.1fs".format(lyricOffsetMs / 1000.0),
                                color = Color.White.copy(alpha = 0.78f),
                                fontSize = 10.5.sp,
                                maxLines = 1,
                                softWrap = false,
                            )
                            Text(
                                text = "+0.5s",
                                color = Color.White,
                                fontSize = 11.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                softWrap = false,
                                modifier = Modifier
                                    .clip(IosSquircleShape(99.dp))
                                    .iosTactileClickable { onAdjustLyricOffset(500L) }
                                    .padding(horizontal = 5.dp, vertical = 2.dp),
                            )
                        }
                    }

                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .compactGlass(false)
                            .iosTactileClickable { alignOverride = !centerAligned },
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(
                            glyph = if (centerAligned) CodaSfGlyph.AlignCenter else CodaSfGlyph.AlignLeft,
                            contentDescription = "切换歌词对齐",
                            tint = Color.White,
                            size = 15.dp,
                        )
                    }

                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .compactGlass(offsetControlsOpen || lyricOffsetMs != 0L)
                            .iosTactileClickable { offsetControlsOpen = !offsetControlsOpen },
                        contentAlignment = Alignment.Center,
                    ) {
                        CodaSfIcon(
                            glyph = CodaSfGlyph.Sliders,
                            contentDescription = "调整歌词偏移",
                            tint = if (offsetControlsOpen || lyricOffsetMs != 0L) Color(0xFF14151B) else Color.White,
                            size = 15.dp,
                        )
                    }
                }
            }
        }
    }
}
