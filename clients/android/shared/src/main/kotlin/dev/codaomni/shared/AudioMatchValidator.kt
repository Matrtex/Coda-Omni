// Android 共享原唱严格匹配评分与音频流物理体积校验器：剔除翻唱、乐器演奏、错误歌手及版权语音提示短音频。

package dev.codaomni.shared

import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlin.math.abs

private val COVER_MARKERS = listOf(
    "原唱", "翻唱", "翻自", "翻弹", "翻奏", "翻录", "cover", "伴奏", "伴唱", "消音",
    "纯音乐", "纯人声", "阿卡贝拉", "acapella", "钢琴", "吉他", "古筝", "二胡", "笛子",
    "唢呐", "小提琴", "大提琴", "萨克斯", "口琴", "架子鼓", "尤克里里", "八音盒", "独奏",
    "指弹", "女声", "男声", "女生版", "男生版", "改词", "填词", "dj", "remix", "mashup",
    "bootleg", "电音", "鬼畜", "加速", "降调", "慢放", "变速", "0.8x", "0.85x", "1.2x",
    "nightcore", "sped up", "slowed", "reverb", "3d", "8d", "环绕", "教学", "弹唱", "铃声",
    "片段", "试听", "高潮", "副歌", "合集", "串烧", "reaction", "卡拉ok", "karaoke", "demo",
    "bgm", "inst", "instrumental", "acoustic", "piano", "guitar", "violin", "ai翻", "ai唱", "ai版",
)
private val LIVE_MARKERS = listOf("live", "现场", "演唱会", "音乐会", "巡演", "unplugged")
private val ARTIST_DERIVATIVE_MARKERS = listOf("翻唱", "伴奏", "钢琴", "吉他", "纯音乐", "dj", "ai翻", "ai唱")

private fun normalizeMatchToken(raw: String): String =
    buildString(raw.length) {
        for (ch in raw) if (ch.isLetterOrDigit()) append(ch.lowercaseChar())
    }

private fun stripTitleBracket(raw: String): String {
    val trimmed = raw.trim()
    for (sep in charArrayOf('(', '（', '[', '【', '|', '｜')) {
        val idx = trimmed.indexOf(sep)
        if (idx > 0) {
            val head = trimmed.substring(0, idx).trim()
            if (head.isNotEmpty()) return head
        }
    }
    return trimmed
}

private fun parseArtistTokens(artistText: String): List<String> =
    artistText.split('/', '、', ',', '&')
        .map(::normalizeMatchToken)
        .filter { it.isNotEmpty() && it != "未知歌手" }

/** 与桌面端 Bridge 对齐的原唱严格打分器：剔除翻唱/乐器/变速/Live/错误歌手与异常时长，返回可信度分值。 */
internal fun scoreCrossMatchCandidate(target: SongModel, candSourceId: String, hit: SongModel): Int? {
    val tTitle = target.title.trim()
    val hTitle = hit.title.trim()
    if (tTitle.isEmpty() || hTitle.isEmpty()) return null
    val tLower = tTitle.lowercase()
    val hLower = hTitle.lowercase()
    if (COVER_MARKERS.any { hLower.contains(it) && !tLower.contains(it) }) return null
    if (LIVE_MARKERS.any { hLower.contains(it) && !tLower.contains(it) }) return null
    if (hLower.contains('+') && !tLower.contains('+')) return null

    val tArtistLower = target.artistText.lowercase()
    val hArtistLower = hit.artistText.lowercase()
    if (ARTIST_DERIVATIVE_MARKERS.any { hArtistLower.contains(it) && !tArtistLower.contains(it) }) return null

    val tDur = target.durationMs
    val hDur = hit.durationMs
    if (hDur > 0L && (hDur < 60_000L || hDur > 600_000L)) return null
    if (tDur > 30_000L && hDur > 0L && abs(hDur - tDur) > 25_000L) return null

    val tBase = normalizeMatchToken(stripTitleBracket(tTitle))
    val hBase = normalizeMatchToken(stripTitleBracket(hTitle))
    val hFull = normalizeMatchToken(hTitle)
    if (tBase.isEmpty() || hFull.isEmpty()) return null

    val tArtists = parseArtistTokens(target.artistText)
    val hArtists = parseArtistTokens(hit.artistText)
    val isUgc = candSourceId.equals("bilibili", true)

    var score = if (isUgc) {
        if (tArtists.isEmpty() || !hFull.contains(tBase)) return null
        if (!hFull.contains(tArtists.first())) return null
        if (tDur > 30_000L && hDur > 0L && abs(hDur - tDur) > 15_000L) return null
        if (tDur == 0L && hDur > 0L && (hDur < 90_000L || hDur > 420_000L)) return null
        var s = 80
        if (hLower.contains("无损") || hLower.contains("hi-res") || hLower.contains("flac")) s += 20
        if (hLower.contains("mv")) s -= 25
        s
    } else {
        val exact = hBase.isNotEmpty() && tBase == hBase
        val near = tBase.length >= 2 && hBase.length >= 2 &&
            (hBase.contains(tBase) || tBase.contains(hBase)) &&
            abs(hBase.length - tBase.length) <= 8
        if (!exact && !near) return null
        if (tArtists.isNotEmpty()) {
            val matched = tArtists.any { ta ->
                hArtists.any { ha -> ha == ta || (ta.length >= 2 && ha.length >= 2 && (ha.contains(ta) || ta.contains(ha))) }
            }
            if (!matched) return null
        }
        200 + if (exact) 40 else 0
    }
    if (tDur > 30_000L && hDur > 0L) {
        val diff = abs(hDur - tDur)
        if (diff <= 6_000L) score += 30 else if (diff <= 14_000L) score += 15
    }
    return score
}

/** 音频物理体积校验：拦截「当前音乐仅在某平台播放」等 5~15 秒版权语音提示（如 181KB MP3）及未标注试听的短片段。 */
internal fun isSuspiciouslyShortAudioBytes(contentLength: Long, targetDurationMs: Long): Boolean {
    if (contentLength <= 0L) return false
    if (targetDurationMs in 1L..59_999L) return false
    if (contentLength < 280_000L) return true
    if (targetDurationMs >= 90_000L) {
        val minFullBytes = (targetDurationMs / 1000L) * 3_500L
        if (contentLength < minFullBytes) return true
    }
    return false
}

/** 轻量 HEAD 校验远端音频流，剔除版权语音提示短音频并准确标记未申报的试听片段。 */
internal suspend fun validateResolvedAudioStream(audio: ResolvedAudioModel, targetDurationMs: Long): ResolvedAudioModel? {
    if (audio.isTrial) return audio
    val lower = audio.url.lowercase()
    if (!lower.startsWith("http://") && !lower.startsWith("https://")) return audio
    if (lower.contains("://127.0.0.1") || lower.contains("://localhost") ||
        lower.contains(".example.") || lower.contains(".invalid") ||
        lower.contains(".m3u8") || lower.contains(".mpd")
    ) {
        return audio
    }
    val (code, ct, len) = DirectHttp.awaitPluginRequest(currentCoroutineContext()[Job]) { onOpen ->
        DirectHttp.headAudioMeta(audio.url, audio.headers, onOpen = onOpen)
    } ?: return audio
    if (code == 403 || code == 404 || code == 410) return null
    if (code >= 400) return audio
    val ctLow = ct.lowercase()
    if (ctLow.contains("mpegurl") || ctLow.contains("dash+xml")) return audio
    if (ctLow.contains("text/html") || ctLow.contains("application/json") || ctLow.startsWith("text/")) return null
    if (len > 0L && isSuspiciouslyShortAudioBytes(len, targetDurationMs)) {
        return if (len < 280_000L) null else audio.copy(isTrial = true, qualityLabel = "试听片段 · 30s")
    }
    return audio
}
