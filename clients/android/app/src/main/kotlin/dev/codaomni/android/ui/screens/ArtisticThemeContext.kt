// 仅接受由展示字体逐字验证的拉丁艺名，原名用于常规排版和读屏。
package dev.codaomni.android.ui.screens

import dev.codaomni.shared.DetailMusicInfo
import java.text.Normalizer

internal enum class Reject {
    PAGE_DISABLED, USER_OFF, UNSUPPORTED_SCRIPT, NAME_NOISE, COVER_ABSENT, COVER_LOW_QUALITY,
    FONT_UNAVAILABLE, GLYPH_MISSING, VETO, WEAK_EVIDENCE, UNREADABLE, COLOR_CONFLICT, NO_SPACE, LOW_MARGIN, TIMEOUT,
}

internal enum class CoverOrigin { ARTIST, TRACK, PLACEHOLDER, UNKNOWN }

internal data class ArtisticThemeContext(
    val title: String,
    val entityKey: String,
    val kind: DetailEntityKind,
    val cover: CoverMoodAnalysis,
    val origin: CoverOrigin,
    val music: DetailMusicInfo = DetailMusicInfo(),
    val description: String = "",
    val titles: List<String> = emptyList(),
    val complete: Boolean = true,
    val enabled: Boolean = true,
)

internal data class TitleName(val text: String, val error: Reject?) {
    val count = text.count { it != ' ' }
    val words = text.split(' ')

    fun display(id: ArtisticWordmarkId): String? {
        if (error != null || count !in id.length) return null
        if ('(' in text && id != ArtisticWordmarkId.NIRVANA_TALL_SERIF) return null
        if (id.tier == Tier.C && (words.size > 2 || !strongName.matches(text))) return null
        if (id == ArtisticWordmarkId.BOWIE_GEOMETRIC_STACK && words.size < 2) return null
        if (id == ArtisticWordmarkId.PUNK_CUTOUT_RANSOM && words.size != 2) return null
        val result = when (id) {
            ArtisticWordmarkId.VOGUE_HAIRLINE_SERIF, ArtisticWordmarkId.VINTAGE_FILM_35MM -> text
            else -> text.uppercase()
        }
        // 拒绝扩张、组合附标与未认证的变体，防止任何字符被拆成多个字形。
        return result.takeIf { it.length == text.length && supported.matches(it) }
    }
}

private val strongName = Regex("[\\p{IsLatin}0-9]+(?:[-/’'][\\p{IsLatin}0-9]+)?(?: [\\p{IsLatin}0-9]+)?")
private val suffix = Regex("(?i)(?<![a-z0-9])(remix|live|feat|ft|featuring|cover|version|instrumental|edit|demo|karaoke)(?![a-z0-9])")
private val spaces = Regex("[\\s\\p{Z}]+")
private val supported = Regex("[\\p{IsLatin}0-9 '/’().&+-]+")

internal fun analyzeTitleText(raw: String): TitleName {
    val text = Normalizer.normalize(raw.trim(), Normalizer.Form.NFC).replace(spaces, " ")
    val compact = text.replace(" ", "")
    val n = compact.length
    fun fail(reason: Reject) = TitleName(text, reason)
    if (!supported.matches(text) || text.none(Char::isLetter) || text.any(Char::isSurrogate)) {
        return fail(Reject.UNSUPPORTED_SCRIPT)
    }
    if (n !in 2..18 || text.count { it == ' ' } >= 4 || suffix.containsMatchIn(text) ||
        compact.count { !it.isLetterOrDigit() } * 5 > n || text.lowercase() in
        setOf("unknown", "unknown artist", "various artists", "null", "artist", "n/a")) return fail(Reject.NAME_NOISE)
    val start = compact.indexOf('(')
    val end = compact.indexOf(')')
    if (start >= 0 || end >= 0) {
        if (start < 0 || end <= start + 1 || compact.lastIndexOf('(') != start ||
            compact.lastIndexOf(')') != end || (end - start + 1) * 5 > n) return fail(Reject.NAME_NOISE)
    }
    return TitleName(text, null)
}
