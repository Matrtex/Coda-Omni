// 统一直连、桥接和本机的歌词选择与状态，只有真实的字级时间轴才提升优先级。
package dev.codaomni.shared

import org.json.JSONObject

enum class LyricStatus(val message: String) {
    LOADING("正在加载歌词…"), READY(""), INSTRUMENTAL("纯音乐"), EMPTY("暂无同步歌词"), ERROR("歌词加载失败"),
}

data class LyricPayload(
    val main: String? = null,
    val translation: String? = null,
    val romanization: String? = null,
    val instrumental: Boolean = false,
    val plain: String? = null,
) {
    fun parse(): List<LyricLineModel> {
        if (main != null) return LyricParser.parseLrc(main, translation, romanization)
        return if (plain.isNullOrBlank()) emptyList() else listOf(LyricLineModel(0, Long.MAX_VALUE, plain, synced = false))
    }

    fun status(lines: List<LyricLineModel>): LyricStatus = when {
        lines.isNotEmpty() -> LyricStatus.READY
        instrumental -> LyricStatus.INSTRUMENTAL
        else -> LyricStatus.EMPTY
    }

    companion object {
        fun extract(value: Any?): LyricPayload {
            val root = value as? JSONObject
            val data = root?.opt("lyrics")?.takeUnless { it == JSONObject.NULL } ?: value
            val obj = data as? JSONObject
            fun text(raw: Any?): String? = when (raw) {
                is String -> raw
                is JSONObject -> (raw.opt("text") as? String)?.takeIf { it.isNotBlank() } ?: raw.opt("lyric") as? String
                else -> null
            }?.trim()?.takeIf { it.isNotEmpty() && it.length <= 2_097_152 }
            fun pick(vararg keys: String) = keys.firstNotNullOfOrNull { text(obj?.opt(it)) }
            val main = pick("main") ?: text(data)
            val lrc = pick("lrc", "syncedLyrics")
            val candidates = sequence {
                yield(main)
                for (key in listOf("yrc", "qrc", "krc", "ttml", "lrcx", "verbatim")) yield(pick(key))
            }
            var validMain = false
            val timed = candidates.filterNotNull().firstOrNull { raw ->
                val parsed = LyricParser.parseAutoDetect(raw)
                if (raw == main) validMain = parsed.isNotEmpty()
                parsed.any { it.words.isNotEmpty() }
            }
            val instrumental = listOfNotNull(root, obj, obj?.optJSONObject("main")).any {
                it.optBoolean("instrumental") || it.optBoolean("isInstrumental") ||
                    it.optBoolean("pureMusic") || it.optBoolean("isPureMusic") || it.optString("type").equals("instrumental", true)
            }
            return LyricPayload(
                timed ?: main?.takeIf { validMain } ?: lrc, pick("translation", "tlyric", "trans"),
                pick("romanization", "romalrc", "roma"), instrumental,
            )
        }
    }
}
