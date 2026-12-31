// 歌手标题两阶段选择，只有经过实际排版、颜色与墨迹验收的候选才能参加层间比较。
package dev.codaomni.android.ui.screens

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import kotlin.math.abs
import kotlin.math.roundToInt

internal sealed interface TitleDecision {
    data class Plain(val reason: Reject) : TitleDecision
    data class Poster(val plan: RenderPlan) : TitleDecision
}

internal data class WordmarkSlot(val width: Int, val height: Int, val density: Float, val fontScale: Float) {
    fun accepts(plan: RenderPlan) = width >= plan.bitmap.width && height >= plan.bitmap.height &&
        density == plan.slot.density && fontScale == plan.slot.fontScale
}

internal data class RenderPlan(
    val id: ArtisticWordmarkId,
    val bitmap: ImageBitmap,
    val colors: PosterColors,
    val slot: WordmarkSlot,
    val geometry: Double,
    val seed: Long,
    val retention: Float,
    val bottomExtension: Int,
)

internal data class Ranked(val id: ArtisticWordmarkId, val score: Int)

internal fun winner(rows: List<Ranked>): ArtisticWordmarkId? {
    val eligible = rows.filter { it.score >= it.id.tier.threshold }
        .sortedWith(compareByDescending<Ranked> { it.score }.thenBy { it.id.number })
    val c = eligible.firstOrNull { it.id.tier == Tier.C }
    if (c != null && eligible.all { it == c || c.score >= it.score + 500 }) return c.id
    val a = eligible.firstOrNull { it.id.tier == Tier.A }
    val b = eligible.firstOrNull { it.id.tier == Tier.B }
    return if (b != null && (a == null || b.score >= a.score + 300)) b.id else a?.id
}

internal fun score(semantic: Double, visual: Double, geometry: Double, quality: Float) =
    (5000 * semantic + 2000 * visual + 2000 * geometry + 1000 * quality).roundToInt()

internal fun visualFit(id: ArtisticWordmarkId, cover: CoverMoodAnalysis): Double {
    val target = id.target
    val luma = .4 * cover.overallLuminance + .2 * cover.topLuminance + .4 * cover.lowerLuminance
    val hue = if (cover.accentHue == null || target.hue == null) .5 else
        (1 - circularHueDistance(cover.accentHue, target.hue) / 90.0).coerceAtLeast(0.0)
    return (if (cover.mood in id.moods) .4 else 0.0) + .30 * (1 - abs(luma - target.light)) +
        .15 * (1 - abs(cover.contrastSpread - target.contrast)) + .15 * hue
}

internal data class Proposal(
    val id: ArtisticWordmarkId,
    val display: String,
    val semantic: Double,
    val visual: Double,
    val quality: Float,
) {
    fun points(geometry: Double) = score(semantic, visual, geometry, quality)
}

internal fun resolveArtisticWordmark(
    input: ArtisticThemeContext,
    slot: WordmarkSlot,
    backdrop: Color,
    render: (ArtisticWordmarkId, String, PosterColors, WordmarkSlot, Long) -> TitleDecision,
): TitleDecision {
    fun plain(reason: Reject) = TitleDecision.Plain(reason)
    if (input.kind != DetailEntityKind.ARTIST) return plain(Reject.PAGE_DISABLED)
    if (!input.enabled) return plain(Reject.USER_OFF)
    val name = analyzeTitleText(input.title)
    name.error?.let { return plain(it) }
    val cover = input.cover
    if (input.origin != CoverOrigin.ARTIST || !cover.fromArtwork) return plain(Reject.COVER_ABSENT)
    if (!cover.usable || cover.quality < .65f || cover.shortEdge < 160) return plain(Reject.COVER_LOW_QUALITY)
    if (slot.height < 22 * slot.density * slot.fontScale || slot.width <= 0) return plain(Reject.NO_SPACE)
    val evidence = ArtistEvidence(input)
    val proposals = ArtisticWordmarkId.entries.mapNotNull { id ->
        if (!input.complete && id.tier != Tier.A) return@mapNotNull null
        val display = name.display(id) ?: return@mapNotNull null
        val strength = evidence.strength(id) ?: return@mapNotNull null
        val visual = visualFit(id, cover)
        if (id.tier == Tier.C && (cover.quality < .80f || cover.shortEdge < 256 || visual < .65)) return@mapNotNull null
        if (id.tier == Tier.B && visual < .45) return@mapNotNull null
        Proposal(id, display, strength, visual, cover.quality).takeIf { it.points(1.0) >= id.tier.threshold }
    }.sortedByDescending { it.points(1.0) }
    if (proposals.isEmpty()) return plain(if (evidence.veto) Reject.VETO else Reject.WEAK_EVIDENCE)

    val seed = fnv1a64(input.entityKey)
    val results = mutableMapOf<ArtisticWordmarkId, RenderPlan>()
    val ranks = mutableListOf<Ranked>()
    var failure: Reject? = null
    for (candidate in proposals.take(3)) {
        val id = candidate.id
        val colors = posterColors(id.ink, backdrop, cover.accentHue)
        when (val check = render(id, candidate.display, colors, slot, seed)) {
            is TitleDecision.Plain -> if (failure == null) failure = check.reason
            is TitleDecision.Poster -> {
                results[id] = check.plan
                ranks += Ranked(id, candidate.points(check.plan.geometry))
            }
        }
    }
    // 未测量的候选若仍有竞争力，就不能证明高风险领先。
    val allowed = if (proposals.size > 3) {
        val unmeasuredA = proposals.drop(3).filter { it.id.tier == Tier.A }.maxOfOrNull { it.points(1.0) } ?: 0
        ranks.filter { it.id.tier == Tier.A && it.score > unmeasuredA }
    } else ranks
    val best = winner(allowed) ?: return plain(if (ranks.isEmpty()) failure ?: Reject.UNREADABLE else Reject.LOW_MARGIN)
    return TitleDecision.Poster(results.getValue(best))
}
