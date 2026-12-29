// Android Apple Music 风格单行 GPU 零重排歌词组件：统一左对齐、和声 85% 字号与柔和亮度且保留独立逐字高亮、单行清晰聚焦无双行同亮。

package dev.codaomni.android.ui.nowplaying

import android.graphics.RenderEffect as AndroidRenderEffect
import android.graphics.Shader as AndroidShader
import android.os.Build
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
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

/** 计算单行歌词聚焦透明度：严格区分主句单行高光、活跃伴唱柔和亮度与渐进可读的非聚焦层次，避免相邻两行同时全亮。 */
internal fun computeLyricRowTargetAlpha(
    isFocused: Boolean,
    isBackingActive: Boolean,
    isBackingLine: Boolean,
    isBrowsingClear: Boolean,
    dist: Int,
): Float {
    val base = when {
        isFocused -> 1.0f
        isBackingActive -> 1.0f
        isBrowsingClear -> when (dist) {
            1 -> 0.62f
            2 -> 0.46f
            else -> 0.34f
        }
        else -> when (dist) {
            1 -> 0.42f
            2 -> 0.28f
            3 -> 0.19f
            else -> 0.12f
        }
    }
    return if (isBackingLine) base * LYRIC_BACKING_BRIGHTNESS else base
}

/** 渐进失焦模糊梯度：紧邻当前句的上下 1~2 行柔和可读，远行平滑雾化，对齐 iOS Apple Music 景深层次。 */
internal fun computeLyricRowTargetBlurDp(
    motion: Boolean,
    isActiveRow: Boolean,
    isBrowsingClear: Boolean,
    dist: Int,
): Float = when {
    !motion || isActiveRow || isBrowsingClear || dist <= 0 -> 0f
    dist == 1 -> 0.7f
    dist == 2 -> 1.55f
    dist == 3 -> 2.45f
    else -> (2.45f + (dist - 3) * 0.65f).coerceAtMost(3.8f)
}

/** 单行 Apple Music 级 GPU 零重排歌词行：所有声部与和声严格共用同一左缘，和声采用 85% 字号并降低亮度、保留逐字扫光。 */
@Composable
internal fun AppleMusicLyricRow(
    idx: Int,
    line: LyricLineModel,
    focusIndex: Int,
    isSingingActive: Boolean,
    isBackingActive: Boolean = false,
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
    val isFocused = focusIndex >= 0 && idx == focusIndex
    val isActiveRow = isFocused || isBackingActive
    val dist = if (focusIndex >= 0) abs(idx - focusIndex) else (idx + 1)

    val targetScale = when {
        isActiveRow -> 1f
        dist == 1 -> 0.97f
        else -> 0.945f
    }
    val targetAlpha = computeLyricRowTargetAlpha(
        isFocused = isFocused,
        isBackingActive = isBackingActive,
        isBackingLine = line.isBacking,
        isBrowsingClear = isBrowsingClear,
        dist = dist,
    )
    val motion = dev.codaomni.android.ui.components.LocalMotion.current
    val targetBlurDp = computeLyricRowTargetBlurDp(
        motion = motion,
        isActiveRow = isActiveRow,
        isBrowsingClear = isBrowsingClear,
        dist = dist,
    )

    val scaleState = animateFloatAsState(
        targetValue = targetScale,
        animationSpec = spring(dampingRatio = 0.86f, stiffness = 300f),
        visibilityThreshold = 0.0005f,
        label = "lyricScale",
    )
    // 离焦收暗采用干脆短时过渡，避免快速片头署名/短句切行时上一行滞留全亮导致两行同时高亮
    val alphaState = animateFloatAsState(
        targetValue = targetAlpha,
        animationSpec = tween(durationMillis = if (isActiveRow) 170 else 130),
        visibilityThreshold = 0.002f,
        label = "lyricAlpha",
    )
    val blurDpState = animateFloatAsState(
        targetValue = targetBlurDp,
        animationSpec = tween(durationMillis = if (isActiveRow) 170 else 150),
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
            val lagDp = (if (rel == 0) 4f else (10f + rel * 5.0f)).coerceAtMost(34f) * waveStepDelta.coerceIn(1, 2)
            val lagPx = with(density) { lagDp.dp.toPx() }
            waveOffsetY.snapTo(lagPx)
            if (rel > 0) delay((rel * 26L).coerceAtMost(155L))
            waveOffsetY.animateTo(0f, spring(dampingRatio = 0.82f, stiffness = 220f))
        }
    }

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
    val pivot = if (centerAligned) TransformOrigin(0.5f, 0.5f) else TransformOrigin(0f, 0.5f)

    // 和声严格使用主唱歌词 85% 字号并紧凑依附；不同歌词句之间拉开约 26dp 呼吸间距（与紧凑句内折行 1.2x 行高形成鲜明节奏）
    val effectiveFontSp = if (line.isBacking) (baseFontSp.value * LYRIC_BACKING_FONT_RATIO).sp else baseFontSp
    val effectiveLineHeightSp = if (line.isBacking) (baseLineHeightSp.value * LYRIC_BACKING_FONT_RATIO).sp else baseLineHeightSp
    val topPad = if (line.isBacking) 2.dp else 13.dp
    val bottomPad = if (line.isBacking) 10.dp else 13.dp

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
            .padding(top = topPad, bottom = bottomPad),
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
                color = Color.White.copy(alpha = if (isFocused) 0.84f else 0.62f),
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                lineHeight = 21.sp,
                textAlign = align,
                modifier = Modifier.fillMaxWidth().padding(top = 5.dp),
            )
        }
    }
}
