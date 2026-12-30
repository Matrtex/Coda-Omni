// 全屏歌词行的原文、逐字染色、译文与和声排版。

package dev.codaomni.android.ui.nowplaying

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.LyricCursorModel
import dev.codaomni.shared.LyricLineModel
import kotlin.math.roundToInt
import androidx.compose.ui.layout.layout

internal const val LYRIC_BACKING_FONT_RATIO = 0.85f
internal const val LYRIC_BACKING_BRIGHTNESS = 0.84f

// 按字符簇分色，避免样式边界切开代理对、组合字与连字表情。
internal fun lyricBoundaries(text: String): List<Pair<Int, Int>> {
    val iterator = java.text.BreakIterator.getCharacterInstance()
    iterator.setText(text)
    return buildList {
        var start = iterator.first()
        var end = iterator.next()
        while (end != java.text.BreakIterator.DONE) {
            if (end == text.length || (text[end - 1] != '\u200D' && text[end] != '\u200D')) {
                add(start to end)
                start = end
            }
            end = iterator.next()
        }
    }
}

/** 严格单调递增的逐字软边亮度函数：与 Windows 端 1:1 对齐，彻底消除切字边界闪暗。 */
internal fun computeMonotonicCharAlpha(charIndex: Int, cursorPos: Float, totalChars: Int): Float {
    if (totalChars <= 0 || cursorPos <= 0.005f) return 0.36f
    if (cursorPos >= totalChars.toFloat()) return 1.0f
    val t = if (charIndex <= 0) {
        cursorPos.coerceIn(0f, 1f)
    } else {
        ((cursorPos - (charIndex - 0.35f)) / 1.35f).coerceIn(0f, 1f)
    }
    return 0.36f + 0.64f * t
}

/** 计算给定播放时刻在歌词行内的浮点字符游标（支持逐字 YRC/TTML 与智能时长限幅纯 LRC）。 */
internal fun computeLineCharCursor(
    line: LyricLineModel,
    cursor: LyricCursorModel,
    livePosMs: Long,
    lyricOffsetMs: Long,
): Float {
    val totalChars = line.text.length
    if (totalChars <= 0) return 0f
    if (livePosMs >= 0L) {
        val target = livePosMs + lyricOffsetMs
        if (target <= line.startMs) return 0f
        if (line.words.isNotEmpty()) {
            var acc = 0f
            for (w in line.words) {
                val wLen = w.text.length
                if (wLen <= 0) continue
                when {
                    target >= w.endMs -> acc += wLen
                    target > w.startMs -> {
                        val span = maxOf(1L, w.endMs - w.startMs).toFloat()
                        acc += wLen * ((target - w.startMs) / span).coerceIn(0f, 1f)
                        break
                    }
                    else -> break
                }
            }
            return acc.coerceIn(0f, totalChars.toFloat())
        }
        val rawSpan = maxOf(300L, line.endMs - line.startMs)
        val estVocalSpan = (totalChars * 340L).coerceIn(1200L, 6200L)
        val effSpan = minOf(rawSpan, estVocalSpan).toFloat()
        return (((target - line.startMs) / effSpan).coerceIn(0f, 1f) * totalChars).coerceIn(0f, totalChars.toFloat())
    }
    if (line.words.isNotEmpty()) {
        var acc = 0f
        for ((wIdx, w) in line.words.withIndex()) {
            if (wIdx < cursor.wordIndex) {
                acc += w.text.length
            } else if (wIdx == cursor.wordIndex) {
                acc += w.text.length * cursor.wordProgress.coerceIn(0f, 1f)
                break
            } else {
                break
            }
        }
        return acc.coerceIn(0f, totalChars.toFloat())
    }
    return (cursor.wordProgress.coerceIn(0f, 1f) * totalChars).coerceIn(0f, totalChars.toFloat())
}

@Composable
internal fun AppleMusicLyricRow(
    line: LyricLineModel,
    isSingingActive: Boolean,
    isBackingActive: Boolean = false,
    isPlaying: Boolean,
    cursor: LyricCursorModel,
    positionMs: Long,
    lyricOffsetMs: Long,
    centerAligned: Boolean,
    showTranslation: Boolean,
    baseFontSp: TextUnit,
    baseLineHeightSp: TextUnit,
    trackingSp: TextUnit,
    onTap: () -> Unit,
) {
    val motion = dev.codaomni.android.ui.components.LocalMotion.current
    // 当前演唱行与叠唱伴唱行均支持 60fps 本地时钟平滑逐字扫光
    var smoothCharCursor by remember(line.startMs, line.text) { mutableFloatStateOf(0f) }
    val timed = (isSingingActive || isBackingActive) && line.words.isNotEmpty()
    if (timed) LaunchedEffect(line, motion, isPlaying, positionMs, lyricOffsetMs, cursor) {
        val basePos = positionMs
        smoothCharCursor = computeLineCharCursor(line, cursor, basePos, lyricOffsetMs)
        if (!motion || !isPlaying || basePos < 0L) return@LaunchedEffect
        val anchorFrameMs = withFrameMillis { it }
        while (true) {
            val nowMs = withFrameMillis { it }
            val elapsed = (nowMs - anchorFrameMs).coerceIn(0L, 90L)
            smoothCharCursor = computeLineCharCursor(line, cursor, basePos + elapsed, lyricOffsetMs)
            if (elapsed >= 90L) break
        }
    }

    // 统一对齐基准（默认统一左对齐，绝不对第二声部或和声做右对齐偏置）
    val align = if (centerAligned) TextAlign.Center else TextAlign.Start
    val effectiveFontSp = if (line.isBacking) (baseFontSp.value * LYRIC_BACKING_FONT_RATIO).sp else baseFontSp
    val effectiveLineHeightSp = if (line.isBacking) (baseLineHeightSp.value * LYRIC_BACKING_FONT_RATIO).sp else baseLineHeightSp
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onTap,
            )
            .layout { measurable, constraints ->
                val text = measurable.measure(constraints)
                val ratio = if (line.isBacking) LYRIC_BACKING_FONT_RATIO else 1f
                val unit = baseFontSp.toPx() / 26.5f * ratio
                val height = maxOf(text.height + 32 * unit, text.height * 1.14f + 16 * unit).roundToInt()
                layout(text.width, height) { text.place(0, (height - text.height) / 2) }
            },
    ) {
        if (timed) {
            val fullText = line.text
            val totalChars = fullText.length
            val boundaries = remember(fullText) { lyricBoundaries(fullText) }
            val annotated = buildAnnotatedString {
                for ((i, end) in boundaries) {
                    val chAlpha = computeMonotonicCharAlpha(i, smoothCharCursor, totalChars)
                    withStyle(SpanStyle(color = Color.White.copy(alpha = chAlpha))) {
                        append(fullText, i, end)
                    }
                }
            }
            Text(
                text = annotated,
                fontSize = effectiveFontSp,
                lineHeight = effectiveLineHeightSp,
                letterSpacing = trackingSp,
                fontWeight = if (line.isBacking) FontWeight.Bold else FontWeight.ExtraBold,
                textAlign = align,
                modifier = Modifier.fillMaxWidth(),
            )
        } else {
            val cleanText = remember(line.text) {
                line.text.trimStart { ch ->
                    ch.isWhitespace() ||
                        ch == '\u200B' || ch == '\uFEFF' || ch == '\u3000' || ch == '\u00A0' ||
                        ch == '\u180E' || ch == '\u3164' ||
                        Character.getType(ch) == Character.FORMAT.toInt()
                }
            }
            Text(
                text = cleanText,
                color = Color.White,
                fontSize = effectiveFontSp,
                lineHeight = effectiveLineHeightSp,
                letterSpacing = trackingSp,
                fontWeight = if (line.isBacking) FontWeight.Bold else FontWeight.ExtraBold,
                textAlign = align,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (!line.romanization.isNullOrBlank()) {
            Text(
                text = line.romanization!!,
                color = Color.White.copy(alpha = 0.72f),
                fontSize = 13.sp,
                lineHeight = 17.sp,
                textAlign = align,
                modifier = Modifier.fillMaxWidth().padding(top = 3.dp),
            )
        }
        if (showTranslation && !line.translation.isNullOrBlank()) {
            Text(
                text = line.translation!!,
                color = Color.White.copy(alpha = 0.72f),
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                lineHeight = 21.sp,
                textAlign = align,
                modifier = Modifier.fillMaxWidth().padding(top = 5.dp),
            )
        }
    }
}
