// 艺术字模板确定性评分匹配与克制点缀色联动决策器（同一对象稳定一致，不同对象千人千面）。

package dev.codaomni.android.ui.screens

import androidx.compose.runtime.Immutable

@Immutable
internal data class ResolvedWordmarkPlan(
    val template: WordmarkTemplateSpec,
    val textProfile: TitleTextProfile,
    val accentLinked: Boolean,
    val seedHash: Long,
)

/** 结合封面视觉情绪、名称语种长度与实体唯一键，确定性匹配海报级艺术字模板与点缀色联动策略。 */
internal fun resolveArtisticWordmark(
    title: String,
    entityKey: String,
    kind: DetailEntityKind,
    moodAnalysis: CoverMoodAnalysis,
): ResolvedWordmarkPlan {
    val profile = analyzeTitleText(title)
    val canonicalSeed = "${kind.name}:${entityKey.trim().lowercase()}:${profile.normalized.lowercase()}"
    val seedHash = fnv1a64(canonicalSeed)

    val scored = ARTISTIC_WORDMARK_CATALOG.map { spec ->
        spec to scoreTemplate(spec, profile, kind, moodAnalysis)
    }.filter { it.second > 0 }

    val maxScore = scored.maxOfOrNull { it.second } ?: 1
    // 保留接近最高分的候选池（分差 <= 22），确保情绪与语种高度契合的同时实现不同对象千人千面。
    val pool = scored
        .filter { it.second >= maxScore - 22 }
        .sortedBy { it.first.id.ordinal }
        .map { it.first }
        .ifEmpty { listOf(wordmarkSpecOf(ArtisticWordmarkId.REGAL_WIDE_SERIF)) }

    val chosen = pool[positiveIndex(seedHash, pool.size)]
    val accentLinked = shouldTriggerAccentLinkage(chosen.linkage, moodAnalysis.mood)

    return ResolvedWordmarkPlan(
        template = chosen,
        textProfile = profile,
        accentLinked = accentLinked,
        seedHash = seedHash,
    )
}

/** 克制的点缀色联动判定：仅黑白高反差或赛博/暗黑精选模板触发，其余一律保持纯净反色大圆播键。 */
internal fun shouldTriggerAccentLinkage(
    policy: AccentLinkagePolicy,
    mood: CoverVisualMood,
): Boolean = when (policy) {
    AccentLinkagePolicy.RESTRAINED_NEUTRAL -> false
    AccentLinkagePolicy.MONOCHROME_LINK ->
        mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST || mood == CoverVisualMood.MONOCHROME_SOFT
    AccentLinkagePolicy.CYBER_OR_DARK_LINK ->
        mood == CoverVisualMood.NEON_CYBER ||
            mood == CoverVisualMood.DARK_DRAMATIC ||
            mood == CoverVisualMood.MONOCHROME_HIGH_CONTRAST
}

private fun scoreTemplate(
    spec: WordmarkTemplateSpec,
    profile: TitleTextProfile,
    kind: DetailEntityKind,
    moodAnalysis: CoverMoodAnalysis,
): Int {
    if (spec.layout == WordmarkLayout.VERTICAL_CJK_SEAL && !profile.verticalCjkFriendly) return 0
    if (spec.layout == WordmarkLayout.CJK_STAMP_BLOCK && (!profile.verticalCjkFriendly || profile.normalized.length > 4)) return 0
    if (spec.layout == WordmarkLayout.CJK_GOLD_ARCH && !profile.verticalCjkFriendly) return 0
    if (spec.layout == WordmarkLayout.CJK_INK_ENSO && !profile.verticalCjkFriendly) return 0
    if (spec.layout == WordmarkLayout.CIRCULAR_EMBLEM && !profile.badgeFriendly) return 0
    if (spec.layout == WordmarkLayout.DUAL_LINE_STACK && !profile.dualLineFriendly) return 0
    if (spec.layout == WordmarkLayout.ASYMMETRIC_GRID && !profile.dualLineFriendly) return 0
    if (spec.cjkFocused && profile.script == TitleScript.LATIN) return 0
    if (spec.latinFocused && profile.script == TitleScript.CJK) return 0

    var score = 40
    when (profile.script) {
        TitleScript.CJK -> {
            if (spec.cjkFocused) score += 34
            if (spec.layout == WordmarkLayout.VERTICAL_CJK_SEAL && profile.verticalCjkFriendly) score += 12
        }
        TitleScript.LATIN -> {
            if (spec.latinFocused) score += 14
            if (profile.hasSlashOrSymbol && spec.id == ArtisticWordmarkId.ACDC_WARM_BEVEL_3D) score += 26
            if (profile.wordCount == 1 && profile.normalized.length in 4..8 && spec.id == ArtisticWordmarkId.NIRVANA_TALL_SERIF) {
                score += 12
            }
            if (profile.wordCount == 1 && profile.normalized.length in 3..6 && spec.id == ArtisticWordmarkId.KORN_SCRATCH_DARK) {
                score += 12
            }
        }
        TitleScript.MIXED -> {
            if (spec.cjkFocused && spec.layout != WordmarkLayout.VERTICAL_CJK_SEAL) score += 16
            if (!spec.latinFocused) score += 10
        }
        TitleScript.OTHER -> score += 6
    }

    if (moodAnalysis.mood in spec.preferredMoods) score += 36
    if (spec.layout == WordmarkLayout.CIRCULAR_EMBLEM && profile.badgeFriendly) score += 14
    if (spec.layout == WordmarkLayout.DUAL_LINE_STACK && profile.dualLineFriendly) score += 12
    if (spec.layout == WordmarkLayout.ART_DECO_RIBBON && profile.visualLength in 5f..20f) score += 10
    if (spec.layout == WordmarkLayout.ARCH_CREST && profile.visualLength in 6f..22f) score += 8
    if (spec.layout == WordmarkLayout.FRAMED_CINEMA && profile.visualLength in 4f..22f) score += 8

    when (kind) {
        DetailEntityKind.ARTIST -> {
            if (spec.layout == WordmarkLayout.SINGLE_LINE ||
                spec.layout == WordmarkLayout.DUAL_LINE_STACK ||
                spec.layout == WordmarkLayout.CIRCULAR_EMBLEM ||
                spec.layout == WordmarkLayout.VERTICAL_CJK_SEAL ||
                spec.layout == WordmarkLayout.CJK_INK_ENSO
            ) {
                score += 6
            }
        }
        DetailEntityKind.ALBUM -> {
            if (spec.layout == WordmarkLayout.FRAMED_CINEMA ||
                spec.layout == WordmarkLayout.ARCH_CREST ||
                spec.layout == WordmarkLayout.ART_DECO_RIBBON ||
                spec.surface == WordmarkSurface.BEVEL_3D_WARM ||
                spec.surface == WordmarkSurface.LIQUID_CHROME ||
                spec.surface == WordmarkSurface.HOLOGRAPHIC_PRISM_FOIL ||
                spec.surface == WordmarkSurface.BOTANICAL_LEAF_VINE
            ) {
                score += 6
            }
        }
        DetailEntityKind.PLAYLIST -> {
            if (spec.layout == WordmarkLayout.ASYMMETRIC_GRID ||
                spec.layout == WordmarkLayout.DUAL_LINE_STACK ||
                spec.layout == WordmarkLayout.FRAMED_CINEMA ||
                spec.layout == WordmarkLayout.CUTOUT_BLOCKS ||
                spec.surface == WordmarkSurface.NEON_TUBE_GLOW ||
                spec.surface == WordmarkSurface.COMIC_POP_ACTION ||
                spec.surface == WordmarkSurface.GRAFFITI_BUBBLE_STICKER ||
                spec.surface == WordmarkSurface.RETRO_8BIT_ARCADE
            ) {
                score += 6
            }
        }
    }
    return score
}
