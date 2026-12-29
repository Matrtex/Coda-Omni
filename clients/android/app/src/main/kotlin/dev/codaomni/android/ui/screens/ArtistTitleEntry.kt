// 导航条目独占首屏提交权，预览仅作背景，超时与完成使用同一单调时钟。
package dev.codaomni.android.ui.screens

import android.os.SystemClock
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.statusBars
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import dev.codaomni.android.LocalPane
import dev.codaomni.android.ui.components.ArtworkCache
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.DetailMusicInfo
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

internal data class HeroLayout(val height: Float, val compact: Boolean, val image: Float, val width: Float)

internal fun heroLayout(width: Float, height: Float, scale: Float): HeroLayout {
    val compact = height < 420 || (width >= 1.6f * height && height < 560) || width < 320 || scale > 1.5f
    val image = if (compact && width >= 560) minOf(192f, .30f * width, height - 88, width - 340)
        .takeIf { it >= 96f } ?: 0f else 0f
    val hero = when {
        compact -> minOf(height, 306f).coerceAtLeast(214f)
        width >= 840 -> minOf(height * .70f, (.27f * width).coerceIn(380f, 480f))
        else -> minOf(height, (height * .55f).coerceIn(320f, 452f))
    }
    return HeroLayout(hero, compact, image, minOf(760f, width - 40 - if (image > 0) image + 20 else 0f))
}

@Composable
internal fun currentHeroLayout(): HeroLayout {
    val pane = LocalPane.current
    return heroLayout(pane.width.value, (pane.height - rememberPageBottomInset()).value, LocalDensity.current.fontScale)
}

internal data class PortraitSource(val url: String?, val referer: String?)
internal data class LockedTitle(
    val title: String,
    val tone: ArtistTonePalette,
    val decision: TitleDecision,
    val source: PortraitSource? = null,
)

internal class ArtistTitleEntry(start: Long = SystemClock.elapsedRealtime()) {
    val deadline = start + 450L
    var locked by mutableStateOf<LockedTitle?>(null)
        private set
    var automatic by mutableStateOf(true)
    var degraded by mutableStateOf(false)
        private set

    fun commit(now: Long, candidate: LockedTitle) {
        if (locked != null) return
        locked = if (now < deadline) candidate else candidate.copy(decision = TitleDecision.Plain(Reject.TIMEOUT))
    }

    fun checkSlot(slot: WordmarkSlot) {
        val poster = locked?.decision as? TitleDecision.Poster ?: return
        if (!slot.accepts(poster.plan)) degraded = true
    }
}

internal data class ArtistHero(
    val title: String,
    val image: ImageBitmap?,
    val tone: ArtistTonePalette,
    val waiting: Boolean,
    val plan: RenderPlan?,
    val toggle: (() -> Unit)?,
)

private val placeholder = Regex("(?i)(?:^|[/_.-])(placeholder|default[-_]?avatar|no[-_]?image|default)(?:[/_.?-]|$)")
private enum class Stage { LOADING, PREVIEW, ABSENT, ERROR, FINAL }
private data class Portrait(val stage: Stage, val image: ImageBitmap? = null)

@Composable
private fun rememberPortrait(url: String?, referer: String?): Portrait {
    val px = with(LocalDensity.current) { 360.dp.roundToPx() }
    val size = listOf(512, 768, 1024, 1536).firstOrNull { it >= px } ?: 1536
    var portrait by remember(url, referer, size) {
        mutableStateOf(
            if (url.isNullOrBlank()) Portrait(Stage.ABSENT)
            else ArtworkCache.getCachedBitmap(url, referer, size)?.let { Portrait(Stage.FINAL, it.asImageBitmap()) }
                ?: ArtworkCache.preview(url, referer)?.let { Portrait(Stage.PREVIEW, it.asImageBitmap()) }
                ?: Portrait(Stage.LOADING),
        )
    }
    LaunchedEffect(url, referer, size) {
        if (portrait.stage == Stage.LOADING || portrait.stage == Stage.PREVIEW) {
            portrait = ArtworkCache.bitmap(url, referer, size)?.let { Portrait(Stage.FINAL, it.asImageBitmap()) }
                ?: Portrait(Stage.ERROR, portrait.image)
        }
    }
    return portrait
}

@Composable
internal fun rememberArtistHero(
    entry: ArtistTitleEntry,
    name: String,
    key: String,
    detail: ArtistDetailModel?,
    referer: String?,
    ready: Boolean,
    complete: Boolean,
    titles: List<String>,
    description: String,
    isLight: Boolean,
): ArtistHero {
    val density = LocalDensity.current
    val layout = currentHeroLayout()
    val top = WindowInsets.statusBars.getTop(density)
    val slot = with(density) {
        WordmarkSlot(
            layout.width.dp.roundToPx(),
            if (layout.compact) 0 else minOf(120.dp.roundToPx(), (layout.height - 158).dp.roundToPx() - top),
            this.density, fontScale,
        )
    }
    val locked = entry.locked
    val source = locked?.source ?: PortraitSource(detail?.avatarUrl, referer)
    val url = source.url
    val portrait = rememberPortrait(url, source.referer)
    val analysis = remember(portrait, isLight) {
        analyzeCoverMood(portrait.image.takeIf { portrait.stage == Stage.FINAL }, isLight)
    }
    val base = remember(analysis, isLight) { baseTone(analysis, isLight) }
    val assets = LocalContext.current.assets
    val renderer = remember(assets) { WordmarkRenderer(ArtisticWordmarkFonts(assets)) }
    val neutral = remember(isLight) { baseTone(analyzeCoverMood(null, isLight), isLight) }
    val current by rememberUpdatedState(LockedTitle(name, base, TitleDecision.Plain(Reject.TIMEOUT)))
    if (locked == null) {
        LaunchedEffect(entry) {
            delay((entry.deadline - SystemClock.elapsedRealtime()).coerceAtLeast(0L))
            entry.commit(SystemClock.elapsedRealtime(), current)
        }
        LaunchedEffect(entry, name, url, referer, portrait, ready, slot, complete, isLight) {
            if (!ready || portrait.stage in listOf(Stage.LOADING, Stage.PREVIEW)) return@LaunchedEffect
            val origin = when {
                portrait.stage != Stage.FINAL || url.isNullOrBlank() -> CoverOrigin.UNKNOWN
                placeholder.containsMatchIn(url) -> CoverOrigin.PLACEHOLDER
                detail?.hotSongs?.take(50)?.any { it.coverUrl == url } == true ||
                    detail?.albums?.take(30)?.any { it.coverUrl == url } == true -> CoverOrigin.TRACK
                else -> CoverOrigin.ARTIST
            }
            if (origin != CoverOrigin.ARTIST) {
                entry.commit(SystemClock.elapsedRealtime(), LockedTitle(name, base, TitleDecision.Plain(Reject.COVER_ABSENT)))
                return@LaunchedEffect
            }
            val input = ArtisticThemeContext(
                name, key, DetailEntityKind.ARTIST, analysis, origin, detail?.music ?: DetailMusicInfo(),
                description, titles, complete,
            )
            val decision = withContext(Dispatchers.Default) {
                try {
                    resolveArtisticWordmark(input, slot, base.canvasTop, renderer::render)
                } catch (_: RuntimeException) {
                    TitleDecision.Plain(Reject.UNREADABLE)
                }
            }
            val finalSource = source.takeIf { portrait.stage == Stage.FINAL }
            entry.commit(SystemClock.elapsedRealtime(), LockedTitle(name, base, decision, finalSource))
        }
    }
    LaunchedEffect(entry, locked, slot) { entry.checkSlot(slot) }
    val candidate = (locked?.decision as? TitleDecision.Poster)?.plan?.takeIf { !entry.degraded && slot.accepts(it) }
    val plan = candidate?.takeIf { entry.automatic }
    return ArtistHero(
        locked?.title ?: name, portrait.image.takeIf { locked != null },
        (locked?.tone ?: neutral).withPoster(plan), locked == null,
        plan, if (candidate == null) null else ({ entry.automatic = !entry.automatic }),
    )
}
