// Android 1:1 复刻 Windows PC 端双缓冲零闪屏 GPU 液态玻璃主题折射波（API 33+ AGSL 着色器 + API 26-32 有机波前无缝回退）。

package dev.codaomni.android.ui.components

import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

// 沿用 Windows 的液态波纹，靠近底栏和侧栏时收敛位移与色散，保护小图标和文字。
// 2+3 阶切比雪夫 5 瓣不规则液态前沿 + 厚透镜折射 + RGB 色散 + 双层弯月高光。
private const val THEME_WAVE_AGSL = """
uniform shader oldTex;
uniform shader newTex;
uniform float4 params0;
uniform float4 params1;
uniform float4 params2;
uniform float4 params3;
uniform float4 params4;
uniform float revealSlope;

half4 main(float2 fragCoord) {
    float2 raw = fragCoord - params0.zw;
    float invDist = inversesqrt(dot(raw, raw) + 0.001);
    float dist = 1.0 / invDist;
    float2 dir = raw * invDist;
    float2 tang = float2(-dir.y, dir.x);

    float c = dir.x;
    float s = dir.y;
    float cc = c * c;
    float ss = s * s;
    float2 h2v = float2(cc - ss, 2.0 * c * s);
    float2 h3v = float2(c * (4.0 * cc - 3.0), s * (3.0 - 4.0 * ss));
    float organicPx = dot(h2v, params3.xy) + dot(h3v, params3.zw);

    float d = dist - params1.z + organicPx;
    float u = d * params2.x;
    float uu = u * u;

    float edge = params0.y - fragCoord.y;
    if (params0.x > params0.y) edge = min(edge, fragCoord.x);
    float optics = mix(0.055, 1.0, smoothstep(1.6, 2.45, edge * params2.x));
    float env = exp2(-uu * 2.55) * optics;
    float slope = -u * env;
    float2 refractPx = dir * (slope * params2.y) + tang * (organicPx * env * params2.w);
    float2 basePx = fragCoord + refractPx;
    float2 caPx = dir * (params2.z * env);

    float2 maxPx = params0.xy - float2(1.0, 1.0);
    float2 pR = clamp(basePx + caPx, float2(0.0, 0.0), maxPx);
    float2 pG = clamp(basePx, float2(0.0, 0.0), maxPx);
    float2 pB = clamp(basePx - caPx, float2(0.0, 0.0), maxPx);

    half3 oldRgb = half3(oldTex.eval(pR).r, oldTex.eval(pG).g, oldTex.eval(pB).b);
    half3 newRgb = half3(newTex.eval(pR).r, newTex.eval(pG).g, newTex.eval(pB).b);

    float reveal = clamp(0.5 - d * revealSlope * mix(3.0, 1.0, optics), 0.0, 1.0) * params4.w;
    half3 sceneRgb = mix(oldRgb, newRgb, half(reveal));

    float crest = exp2(-uu * 42.0) * params1.w * optics;
    float uEcho = u + 0.38;
    float echo = exp2(-uEcho * uEcho * 22.0) * optics;

    half3 outRgb = sceneRgb + half3(params4.xyz) * half(env * 0.36 + echo * 0.48) + half3(half(crest));
    return half4(clamp(outRgb, half3(0.0), half3(1.0)), 1.0);
}
"""

sealed interface ThemeWaveStage {
    data object Idle : ThemeWaveStage
    data class FrozenOld(val oldBitmap: Bitmap) : ThemeWaveStage
    data class InstantFade(val id: Int, val fromColor: Color) : ThemeWaveStage
    data class Animating(
        val id: Int,
        val origin: Offset,
        val oldBitmap: Bitmap,
        val newBitmap: Bitmap,
        val toLight: Boolean,
    ) : ThemeWaveStage
}

@Stable
class ThemeWaveController {
    var stage by mutableStateOf<ThemeWaveStage>(ThemeWaveStage.Idle)
        private set
    private var nextWaveId = 0

    val isRunning: Boolean
        get() = stage is ThemeWaveStage.FrozenOld || stage is ThemeWaveStage.Animating

    /** 零延迟主题过渡：跳过 GPU 回读与锁帧，在内存主题即时更新后叠加 160ms 轻量柔和渐变薄纱，不阻塞连续点击。 */
    fun transitionInstant(fromColor: Color, reducedEffects: Boolean = false) {
        if (reducedEffects) {
            stage = ThemeWaveStage.Idle
            return
        }
        nextWaveId += 1
        stage = ThemeWaveStage.InstantFade(id = nextWaveId, fromColor = fromColor)
    }

    fun cancel() {
        stage = ThemeWaveStage.Idle
    }

    /** 按 Windows 端三阶段协议执行：锁旧帧 -> 静默切主题并等新帧合成 -> 780ms GPU 折射波扩散。 */
    suspend fun toggleWithWave(
        captureLayer: GraphicsLayer,
        origin: Offset,
        toLight: Boolean,
        reducedEffects: Boolean = false,
        applyTheme: () -> Unit,
    ) {
        if (isRunning) return
        if (reducedEffects) {
            applyTheme()
            return
        }
        val rawOld = runCatching { captureLayer.toImageBitmap().asAndroidBitmap() }.getOrNull()
        val oldBmp = rawOld?.let { withContext(Dispatchers.Default) { runCatching { it.ensureSoftwareArgb() }.getOrNull() } }
        if (oldBmp == null || oldBmp.width <= 1 || oldBmp.height <= 1) {
            applyTheme()
            return
        }
        stage = ThemeWaveStage.FrozenOld(oldBmp)
        withFrameNanos { }
        applyTheme()
        withFrameNanos { }
        val rawNew = runCatching { captureLayer.toImageBitmap().asAndroidBitmap() }.getOrNull()
        val newBmp = rawNew?.let { withContext(Dispatchers.Default) { runCatching { it.ensureSoftwareArgb() }.getOrNull() } }
        if (newBmp == null || newBmp.width <= 1 || newBmp.height <= 1) {
            stage = ThemeWaveStage.Idle
            return
        }
        nextWaveId += 1
        stage = ThemeWaveStage.Animating(
            id = nextWaveId,
            origin = origin,
            oldBitmap = oldBmp,
            newBitmap = newBmp,
            toLight = toLight,
        )
    }

    internal fun finish(waveId: Int? = null) {
        if (waveId == null || currentStageId() == waveId) {
            stage = ThemeWaveStage.Idle
        }
    }

    private fun currentStageId(): Int? = when (val s = stage) {
        is ThemeWaveStage.Animating -> s.id
        is ThemeWaveStage.InstantFade -> s.id
        else -> null
    }
}

@Composable
fun rememberThemeWaveController(): ThemeWaveController = remember { ThemeWaveController() }

@Composable
fun ThemeWaveTransitionOverlay(controller: ThemeWaveController) {
    when (val s = controller.stage) {
        is ThemeWaveStage.Idle -> Unit
        is ThemeWaveStage.FrozenOld -> {
            val img = remember(s.oldBitmap) { s.oldBitmap.asImageBitmap() }
            Image(
                bitmap = img,
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                modifier = Modifier.fillMaxSize(),
            )
        }
        is ThemeWaveStage.InstantFade -> {
            val alpha = remember(s.id) { Animatable(0.32f) }
            LaunchedEffect(s.id) {
                alpha.snapTo(0.32f)
                alpha.animateTo(0f, animationSpec = tween(durationMillis = 160, easing = indexEase))
                controller.finish(s.id)
            }
            Box(modifier = Modifier.fillMaxSize().background(s.fromColor.copy(alpha = alpha.value)))
        }
        is ThemeWaveStage.Animating -> {
            val progress = remember(s.id) { Animatable(0f) }
            LaunchedEffect(s.id) {
                progress.snapTo(0f)
                progress.animateTo(1f, animationSpec = tween(durationMillis = 780, easing = LinearEasing))
                controller.finish(s.id)
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                AgslThemeWaveCanvas(stage = s, progress = progress.value)
            } else {
                FallbackOrganicWaveCanvas(stage = s, progress = progress.value)
            }
        }
    }
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
@Composable
private fun AgslThemeWaveCanvas(
    stage: ThemeWaveStage.Animating,
    progress: Float,
) {
    val density = LocalDensity.current.density
    val shader = remember(stage.id) {
        runCatching {
            RuntimeShader(THEME_WAVE_AGSL).apply {
                setInputShader("oldTex", BitmapShader(stage.oldBitmap, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP))
                setInputShader("newTex", BitmapShader(stage.newBitmap, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP))
            }
        }.getOrNull()
    }
    if (shader == null) {
        FallbackOrganicWaveCanvas(stage, progress)
        return
    }
    val brush = remember(shader) { ShaderBrush(shader) }

    Canvas(modifier = Modifier.fillMaxSize()) {
        val w = max(1f, size.width)
        val h = max(1f, size.height)
        val origin = if (stage.origin == Offset.Unspecified) Offset(w * 0.78f, 64f * density) else stage.origin
        val scale = (density * 0.82f).coerceAtLeast(1f)
        val lensWidthPx = 108f * scale
        val bendStrengthPx = 64f * scale
        val aberrationPx = 13f * scale
        val swellPx = 56f * scale

        val maxR = max(
            max(hypot(origin.x, origin.y), hypot(w - origin.x, origin.y)),
            max(hypot(origin.x, h - origin.y), hypot(w - origin.x, h - origin.y)),
        ) + 160f * scale

        val k = progress.coerceIn(0f, 1f)
        val ease = 1.0 - (1.0 - k.toDouble()).pow(2.45)
        val radius = max(2f, (ease * maxR).toFloat())
        val fade = ((1.0 - k.toDouble()).pow(0.62) * min(1.0, k.toDouble() * 14.0 + 0.35)).toFloat()
        val tSec = k * 0.78
        val a2 = tSec * 2.8 + 0.55
        val a3 = tSec * 3.6 + 1.65

        shader.setFloatUniform("params0", w, h, origin.x, origin.y)
        shader.setFloatUniform("params1", 1f / w, 1f / h, radius, fade * 0.72f)
        shader.setFloatUniform("params2", 1f / lensWidthPx, bendStrengthPx * 2.85f * fade, aberrationPx * fade, 0.58f * fade)
        shader.setFloatUniform(
            "params3",
            (0.56 * swellPx * cos(a2)).toFloat(),
            (0.56 * swellPx * sin(a2)).toFloat(),
            (0.44 * swellPx * cos(a3)).toFloat(),
            (-0.44 * swellPx * sin(a3)).toFloat(),
        )
        if (stage.toLight) {
            shader.setFloatUniform("params4", 0.42f * fade, 0.80f * fade, 1.00f * fade, 1f)
        } else {
            shader.setFloatUniform("params4", 0.92f * fade, 0.42f * fade, 0.78f * fade, 1f)
        }
        shader.setFloatUniform("revealSlope", 0.048f / scale)

        drawRect(brush = brush)
    }
}

@Composable
private fun FallbackOrganicWaveCanvas(
    stage: ThemeWaveStage.Animating,
    progress: Float,
) {
    val density = LocalDensity.current.density
    val oldImg = remember(stage.oldBitmap) { stage.oldBitmap.asImageBitmap() }

    Canvas(modifier = Modifier.fillMaxSize()) {
        val w = max(1f, size.width)
        val h = max(1f, size.height)
        val origin = if (stage.origin == Offset.Unspecified) Offset(w * 0.78f, 64f * density) else stage.origin
        val scale = (density * 0.82f).coerceAtLeast(1f)
        val swellPx = 56f * scale
        val maxR = max(
            max(hypot(origin.x, origin.y), hypot(w - origin.x, origin.y)),
            max(hypot(origin.x, h - origin.y), hypot(w - origin.x, h - origin.y)),
        ) + 140f * scale

        val k = progress.coerceIn(0f, 1f)
        val ease = 1.0 - (1.0 - k.toDouble()).pow(2.45)
        val radius = max(2f, (ease * maxR).toFloat())
        val fade = ((1.0 - k.toDouble()).pow(0.62) * min(1.0, k.toDouble() * 14.0 + 0.35)).toFloat()
        val tSec = k * 0.78
        val a2 = tSec * 2.8 + 0.55
        val a3 = tSec * 3.6 + 1.65

        fun buildChebyshevWave(baseR: Float): Path {
            val p = Path()
            val steps = 96
            for (i in 0..steps) {
                val theta = (i.toDouble() / steps.toDouble()) * PI * 2.0
                val c = cos(theta)
                val s = sin(theta)
                val cc = c * c
                val ss = s * s
                val org = (cc - ss) * (0.56 * swellPx * cos(a2)) +
                    (2.0 * c * s) * (0.56 * swellPx * sin(a2)) +
                    (c * (4.0 * cc - 3.0)) * (0.44 * swellPx * cos(a3)) +
                    (s * (3.0 - 4.0 * ss)) * (-0.44 * swellPx * sin(a3))
                val rr = max(2f, baseR - org.toFloat())
                val px = origin.x + (c * rr).toFloat()
                val py = origin.y + (s * rr).toFloat()
                if (i == 0) p.moveTo(px, py) else p.lineTo(px, py)
            }
            p.close()
            return p
        }

        val wavePath = buildChebyshevWave(radius)
        val outsideMask = Path().apply {
            fillType = PathFillType.EvenOdd
            moveTo(0f, 0f)
            lineTo(w, 0f)
            lineTo(w, h)
            lineTo(0f, h)
            close()
            addPath(wavePath)
        }
        clipPath(outsideMask) {
            drawImage(image = oldImg)
        }

        val tint = if (stage.toLight) Color(0xFF6BCCFF) else Color(0xFFEB6BC7)
        val outerR = radius + 72f * scale
        drawRect(
            brush = Brush.radialGradient(
                colorStops = arrayOf(
                    max(0f, (radius - 92f * scale) / outerR) to Color.Transparent,
                    max(0f, (radius - 34f * scale) / outerR) to tint.copy(alpha = 0.42f * fade),
                    min(0.99f, radius / outerR) to Color.White.copy(alpha = 0.72f * fade),
                    1f to Color.Transparent,
                ),
                center = origin,
                radius = outerR,
            ),
        )
        drawPath(wavePath, color = Color.White.copy(alpha = 0.80f * fade), style = Stroke(width = 2.4.dp.toPx()))
    }
}

private fun Bitmap.ensureSoftwareArgb(): Bitmap =
    if (config == Bitmap.Config.ARGB_8888) this else copy(Bitmap.Config.ARGB_8888, false)
