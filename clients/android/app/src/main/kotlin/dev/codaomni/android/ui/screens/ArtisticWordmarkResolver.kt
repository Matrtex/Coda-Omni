// 以页面语义、封面色彩、年代、构图与内容规模评分，对相近候选使用稳定哈希决胜。
package dev.codaomni.android.ui.screens

import androidx.compose.runtime.Immutable
import kotlin.math.abs

@Immutable
internal data class ResolvedWordmarkPlan(
    val template: WordmarkTemplateSpec,
    val textProfile: TitleTextProfile,
    val accentLinked: Boolean,
    val seedHash: Long,
)

internal data class ThemeScore(
    val template: WordmarkTemplateSpec,
    val semantic: Float,
    val visual: Float,
    val era: Float,
    val composition: Float,
    val page: Float,
    val accentLinked: Boolean,
) {
    val total = semantic + visual + era + composition + page + if (accentLinked) 1f else 0f
}

internal fun resolveArtisticWordmark(
    title: String,
    entityKey: String,
    kind: DetailEntityKind,
    moodAnalysis: CoverMoodAnalysis,
): ResolvedWordmarkPlan = resolveArtisticWordmark(ArtisticThemeContext(title, entityKey, kind, moodAnalysis))

internal fun resolveArtisticWordmark(context: ArtisticThemeContext): ResolvedWordmarkPlan {
    return chooseWordmark(context, scoreArtisticThemes(context))
}

private fun chooseWordmark(context: ArtisticThemeContext, scores: List<ThemeScore>): ResolvedWordmarkPlan {
    val seed = "${context.kind.name}:${context.entityKey.trim().lowercase()}:${context.text.normalized.lowercase()}"
    val best = scores.maxBy { it.total }
    // 语义越明确，允许的分差越小。逐模板哈希避免候选顺序或新增无关模板造成大范围重排。
    val tolerance = when {
        best.semantic >= 38f -> 3.5f
        best.semantic > 0f -> 6f
        else -> 8.5f
    }
    val chosen = scores.asSequence().filter { it.total >= best.total - tolerance }
        .maxBy { fnv1a64("${it.template.id.name}:$seed") }
    return ResolvedWordmarkPlan(chosen.template, context.text, chosen.accentLinked, fnv1a64(seed))
}

internal fun shouldTriggerAccentLinkage(policy: AccentLinkagePolicy, mood: CoverVisualMood): Boolean =
    when (policy) {
        AccentLinkagePolicy.RESTRAINED_NEUTRAL -> false
        AccentLinkagePolicy.MONOCHROME_LINK -> mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST
        AccentLinkagePolicy.CYBER_OR_DARK_LINK ->
            mood == CoverVisualMood.NEON_CYBER || mood == CoverVisualMood.DARK_DRAMATIC ||
                mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST
    }

// 缺图时的占位配色不作为真实视觉证据，低反差灰图也不触发黑白联动。
internal fun scoreArtisticThemes(context: ArtisticThemeContext): List<ThemeScore> =
    ARTISTIC_WORDMARK_CATALOG.mapNotNull { spec ->
        val text = context.text
        if (!spec.canCompose(text)) return@mapNotNull null
        val profile = THEME_PROFILES.getValue(spec.id)
        val cover = context.cover
        val linked = cover.fromArtwork && shouldTriggerAccentLinkage(spec.linkage, cover.mood) &&
            (cover.mood != CoverVisualMood.MONOCHROME_HIGH_CONTRAST || cover.contrastSpread >= .34f)
        val era = context.eraDistribution.entries.fold(0f) { sum, (era, weight) ->
            sum + weight * profile.era.weights[era.ordinal]
        }
        ThemeScore(
            template = spec,
            semantic = profile.semanticScore(context.semantics),
            visual = if (cover.fromArtwork) profile.color.score(cover, cover.mood in spec.preferredMoods) else 0f,
            era = 10f * era,
            composition = spec.compositionScore(text, profile),
            page = profile.pageScore(context),
            accentLinked = linked,
        )
    }

// 最可信的风格控制方向，其余意象只加有限佐证，关键词堆叠无法无限抬分。
private fun ThemeProfile.semanticScore(vector: Map<ThemeSignal, Float>): Float {
    val a = vector.getOrDefault(primary, 0f)
    val b = vector.getOrDefault(secondary, 0f) * .67f
    val c = vector.getOrDefault(tertiary, 0f) * .4f
    val strongest = maxOf(a, b, c)
    return 55f * strongest + 19f * (a + b + c - strongest)
}

private fun ThemeColor.score(cover: CoverMoodAnalysis, matchingMood: Boolean): Float {
    // 标题在下半区，亮度和局部对比应更多参考该区域；低饱和封面不强行推断色相。
    val luma = .4f * cover.overallLuminance + .2f * cover.topLuminance + .4f * cover.lowerLuminance
    val chroma = .45f * cover.meanSaturation + .3f * cover.p85Saturation + .25f * cover.highSatRatio
    val temperature = cover.warmRatio - cover.coolRatio
    val hueFit = if (hue == null || chroma < .14f) {
        0f
    } else {
        val dominant = (1f - circularHueDistance(hue, cover.dominantHue) / 92f).coerceAtLeast(0f)
        val accent = (1f - circularHueDistance(hue, cover.accentHue) / 75f).coerceAtLeast(0f)
        .74f * dominant * cover.dominantSat + .26f * accent * cover.accentSat * chroma
    }
    val warmthGap = if (chroma < .14f) 0f else abs(temperature - warmth)
    return (if (matchingMood) 12f else 0f) + hueFit * 9f +
        5f * (1f - abs(luma - light)) + 4f * (1f - abs(chroma - saturation)) +
        4f * (1f - abs(cover.contrastSpread - contrast)) + 2f * (1f - warmthGap)
}

private fun WordmarkTemplateSpec.canCompose(text: TitleTextProfile): Boolean {
    if (latinFocused && text.script != TitleScript.LATIN) return false
    if (cjkFocused && text.script != TitleScript.CJK && text.script != TitleScript.MIXED) return false
    return when (layout) {
        WordmarkLayout.VERTICAL_CJK_SEAL, WordmarkLayout.CJK_GOLD_ARCH, WordmarkLayout.CJK_INK_ENSO ->
            text.verticalCjkFriendly && text.normalized.all { it.isCjkGlyph() }
        WordmarkLayout.CJK_STAMP_BLOCK -> text.verticalCjkFriendly &&
            text.normalized.length <= 4 && text.normalized.all { it.isCjkGlyph() }
        WordmarkLayout.CIRCULAR_EMBLEM -> text.badgeFriendly
        WordmarkLayout.DUAL_LINE_STACK, WordmarkLayout.ASYMMETRIC_GRID -> text.dualLineFriendly
        WordmarkLayout.CUTOUT_BLOCKS -> text.wordCount <= 4 && text.visualLength <= 17f
        else -> true
    }
}

private fun WordmarkTemplateSpec.compositionScore(text: TitleTextProfile, profile: ThemeProfile): Float {
    val width = text.visualLength
    val range = profile.idealWidth
    val distance = maxOf(0f, range.first - width, width - range.last)
    val language = when (text.language) {
        TitleLanguage.CHINESE -> if (cjkFocused) 8f else 0f
        TitleLanguage.JAPANESE -> if (id == ArtisticWordmarkId.CJK_NEON_TOKYOPOP) 7f else if (cjkFocused) 3f else 0f
        TitleLanguage.KOREAN -> if (profile.primary == ThemeSignal.POP) 3f else if (cjkFocused) -4f else 0f
        TitleLanguage.LATIN -> if (latinFocused) 2f else 0f
        TitleLanguage.MIXED -> if (layout == WordmarkLayout.SINGLE_LINE || text.wordCount > 1) 2f else 0f
        TitleLanguage.OTHER -> 0f
    }
    val layoutFit = when {
        text.hasSlashOrSymbol && surface == WordmarkSurface.BEVEL_3D_WARM -> 5f
        layout == WordmarkLayout.DUAL_LINE_STACK || layout == WordmarkLayout.ASYMMETRIC_GRID ->
            if (text.wordCount == 2 || width > 14f) 4f else 2f
        text.wordCount == 1 && layout == WordmarkLayout.SINGLE_LINE -> 2f
        text.wordCount >= 3 && layout == WordmarkLayout.CIRCULAR_EMBLEM -> 4f
        else -> 0f
    }
    return language + layoutFit + 5f - distance.coerceAtMost(10f)
}

private fun ThemeProfile.pageScore(context: ArtisticThemeContext): Float {
    val page = context.page
    val scope = when {
        page.albumCount >= 8 || page.trackCount >= 40 -> DetailEntityKind.PLAYLIST
        page.albumCount == 1 || page.trackCount in 2..16 -> DetailEntityKind.ALBUM
        page.trackCount == 1 -> DetailEntityKind.ARTIST
        else -> null
    }
    return (if (context.kind == kind) 3f else 0f) + (if (scope == kind) 1.5f else 0f)
}

// 通用评分保留用于模板对比与样张。线上仅通过此入口选用通过语种、语义和置信度校验的歌手海报。
internal fun eligibleArtistPlan(context: ArtisticThemeContext): ResolvedWordmarkPlan? {
    if (context.kind != DetailEntityKind.ARTIST || !context.cover.fromArtwork ||
        !shouldEnableArtisticTitle(context.title)
    ) return null
    val threshold = if (context.text.visualLength <= 12f || context.page.trackCount >= 40) 16f else 27f
    val candidates = scoreArtisticThemes(context).filter {
        it.total >= threshold && it.template.id.accepts(context)
    }
    if (candidates.isEmpty()) return null
    val plan = chooseWordmark(context, candidates)
    return plan.copy(accentLinked = plan.template.id.signatureColor() != null || plan.accentLinked)
}
