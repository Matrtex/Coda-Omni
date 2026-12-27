// Android Apple Music 风格单行 GPU 零重排歌词组件：等字号弹性缩放、水波级联弹簧、触控即清光学景深与 60fps 严格单调逐字光效。

package dev.codaomni.android.ui.nowplaying

import android.graphics.RenderEffect as AndroidRenderEffect
import android.graphics.Shader as AndroidShader
import android.os.Build
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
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
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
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
import kotlinx.coroutines.delay
import kotlin.math.abs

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
    if (totalChars <= 0 || cursorPos <= 0.005f) return 0.38f
    if (cursorPos >= totalChars.toFloat()) return 1.0f
    val t = if (charIndex <= 0) {
        cursorPos.coerceIn(0f, 1f)
    } else {
        ((cursorPos - (charIndex - 0.35f)) / 1.35f).coerceIn(0f, 1f)
    }
    return 0.38f + 0.62f * t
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

/** 单行 Apple Music 级 GPU 零重排歌词行：所有缩放/透明度/景深虚化与水波级联偏移均只读于 graphicsLayer，绝不触发布局重测。 */
@Composable
internal fun AppleMusicLyricRow(
    idx: Int,
    line: LyricLineModel,
    focusIndex: Int,
    isSingingActive: Boolean,
    isBrowsingClear: Boolean,
    isPlaying: Boolean,
    cursor: LyricCursorModel,
    positionMs: Long,
    lyricOffsetMs: Long,
    centerAligned: Boolean,
    showTranslation: Boolean,
    baseFontSp: TextUnit,
    baseLineHeightSp: TextUnit,
    trackingSp: TextUnit,
    waveNonce: Int,
    waveTargetIndex: Int,
    waveStepDelta: Int,
    onTap: () -> Unit,
) {
    val density = LocalDensity.current
    val isFocused = idx == focusIndex
    val dist = if (focusIndex >= 0) abs(idx - focusIndex) else idx

    val targetScale = when {
        isFocused -> 1f
        dist == 1 -> 0.96f
        else -> 0.93f
    }
    val targetAlpha = when {
        isFocused -> 1.0f
        isBrowsingClear -> when (dist) {
            1 -> 0.68f
            2 -> 0.54f
            else -> 0.44f
        }
        else -> when (dist) {
            1 -> 0.50f
            2 -> 0.30f
            3 -> 0.18f
            else -> 0.10f
        }
    }
    val motion = dev.codaomni.android.ui.components.LocalMotion.current
    val targetBlurDp = when {
        !motion -> 0f
        isFocused || isBrowsingClear -> 0f
        else -> (dist * 1.35f).coerceAtMost(5.0f)
    }

    val scaleState = animateFloatAsState(
        targetValue = targetScale,
        animationSpec = spring(dampingRatio = 0.82f, stiffness = 230f),
        visibilityThreshold = 0.0005f,
        label = "lyricScale",
    )
    val alphaState = animateFloatAsState(
        targetValue = targetAlpha,
        animationSpec = spring(dampingRatio = 0.88f, stiffness = 210f),
        visibilityThreshold = 0.002f,
        label = "lyricAlpha",
    )
    val blurDpState = animateFloatAsState(
        targetValue = targetBlurDp,
        animationSpec = spring(dampingRatio = 0.90f, stiffness = 220f),
        visibilityThreshold = 0.05f,
        label = "lyricBlur",
    )

    // Apple Music 标志性水波递进弹簧：切句向上滚动时下方行按距聚焦行的阶梯延迟逐行轻盈追随落位
    val waveOffsetY = remember { Animatable(0f) }
    LaunchedEffect(waveNonce, motion) {
        if (!motion) { waveOffsetY.snapTo(0f); return@LaunchedEffect }
        if (waveNonce == 0 || waveTargetIndex < 0 || isBrowsingClear) return@LaunchedEffect
        val rel = idx - waveTargetIndex
        if (rel in 0..6) {
            val lagDp = (if (rel == 0) 4f else (10f + rel * 5.5f)).coerceAtMost(36f) * waveStepDelta.coerceIn(1, 2)
            val lagPx = with(density) { lagDp.dp.toPx() }
            waveOffsetY.snapTo(lagPx)
            if (rel > 0) delay((rel * 28L).coerceAtMost(165L))
            waveOffsetY.animateTo(0f, spring(dampingRatio = 0.80f, stiffness = 200f))
        }
    }

    // 仅当前演唱行内部启用 60fps 本地时钟平滑插值，零影响父页面重组频率
    var smoothCharCursor by remember(line.startMs, line.text) { mutableFloatStateOf(0f) }
    val timed = isSingingActive && line.words.isNotEmpty()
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

    val align = when {
        line.isSecondaryAgent -> TextAlign.End
        centerAligned -> TextAlign.Center
        else -> TextAlign.Start
    }
    val pivot = when {
        line.isSecondaryAgent -> TransformOrigin(1f, 0.5f)
        centerAligned -> TransformOrigin(0.5f, 0.5f)
        else -> TransformOrigin(0f, 0.5f)
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .graphicsLayer {
                val s = scaleState.value
                scaleX = s
                scaleY = s
                transformOrigin = pivot
                alpha = alphaState.value
                translationY = waveOffsetY.value
                val blurPx = blurDpState.value * density.density
                renderEffect = if (motion && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && blurPx > 0.35f) {
                    AndroidRenderEffect.createBlurEffect(blurPx, blurPx, AndroidShader.TileMode.DECAL).asComposeRenderEffect()
                } else {
                    null
                }
            }
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onTap,
            )
            .padding(vertical = 3.dp),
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
                fontSize = baseFontSp,
                lineHeight = baseLineHeightSp,
                letterSpacing = trackingSp,
                fontWeight = FontWeight.Bold,
                textAlign = align,
                modifier = Modifier.fillMaxWidth(),
            )
        } else {
            Text(
                text = line.text,
                color = Color.White,
                fontSize = baseFontSp,
                lineHeight = baseLineHeightSp,
                letterSpacing = trackingSp,
                fontWeight = FontWeight.Bold,
                textAlign = align,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (!line.romanization.isNullOrBlank()) {
            Text(
                text = line.romanization!!,
                color = Color.White.copy(alpha = 0.72f),
                fontSize = 12.sp,
                textAlign = align,
                modifier = Modifier.fillMaxWidth().padding(top = 2.dp),
            )
        }
        if (showTranslation && !line.translation.isNullOrBlank()) {
            Text(
                text = line.translation!!,
                color = Color.White.copy(alpha = if (isFocused) 0.86f else 0.64f),
                fontSize = 15.sp,
                fontWeight = FontWeight.Medium,
                lineHeight = 21.sp,
                textAlign = align,
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
            )
        }
    }
}
