// 按来源分开计算同一主题的证据，保护与否定优先于正向票。
package dev.codaomni.android.ui.screens

import java.text.Normalizer

internal enum class Anchor(vararg val terms: String) {
    GLITCH("glitch", "glitch electronic", "cyberpunk", "故障电子", "赛博朋克"),
    ELECTRONIC("electronic", "electronica", "电子", "电子音乐", "故障电子", "实验电子"),
    NEON("neon synth", "霓虹电子"), TECH("科幻机能", "赛博工业", "cyber industrial"),
    SYNTH("合成波", "synthwave", "retrowave"), CLASSICAL("古典", "古典音乐", "classical"),
    FOLK("folk", "民谣", "民謠", "singer-songwriter"), JAZZ("jazz", "爵士", "爵士乐"),
    INDIE("indie", "独立", "独立音乐"), ROCK("rock", "摇滚", "摇滚乐"), POP("pop", "流行", "流行音乐"),
    AMBIENT("ambient", "氛围"), DREAM("dream pop", "梦幻流行"), DECO("art deco", "装饰艺术"),
    ORIGAMI("origami", "折纸"), GEOMETRY("几何实验", "experimental geometry"),
    ZINE("punk collage", "朋克拼贴", "diy zine"), PUNK("punk", "朋克", "硬核朋克"),
    HARDCORE("hardcore punk", "硬核朋克"), PRINT("反叛版画", "rebel print"),
    METAL("heavy metal", "重金属", "重金属音乐"), HARD_ROCK("hard rock", "硬摇滚"),
    GRAFFITI("street graffiti", "街头涂鸦"), HIPHOP("hip hop", "hip-hop", "嘻哈"),
    ANALOG("模拟复古", "analog retro"), TAPE("lo-fi tape", "lo-fi 磁带"),
    VINYL("vinyl", "黑胶"), FILM("电影", "胶片", "film", "cinema"), SOUNDTRACK("原声带", "soundtrack"),
    PARTICLE("粒子消散", "particle dissolution"), DIGITAL("数字解构", "digital deconstruction"),
    EXPERIMENTAL("实验电子", "experimental electronic", "experimental electronica"),
    ACID("液态迷幻", "acid psychedelia"), FROST("冰雪", "极地氛围", "polar ambient", "ice crystal"),
    FLAME("火焰主题", "烈焰主题", "火焰", "fire theme", "flame theme"),
    CHIP("chiptune", "8-bit", "8-bit music", "8位音乐", "芯片音乐"),
    FUTURE("未来流行", "future pop"), PRISM("幻彩电子", "prism electronic"),
    NOISE("颗粒噪声艺术", "granular noise art");

    val pattern = Regex(terms.sortedByDescending { it.length }.joinToString("|") {
        if (it.first().code < 128) "(?<![a-z0-9])" + Regex.escape(it) + "(?![a-z0-9])" else Regex.escape(it)
    })
}

private val protection = Regex(
    "民谣|民謠|抒情|原声(?!带)|原聲|木吉他|[男女]声吉他|吉他弹唱|指弹|轻音乐|钢琴独奏|治愈|儿歌|摇篮曲|国风|古风|戏曲|" +
        "(?<![a-z])(folk|acoustic|singer-songwriter|ballad|lullaby|children's music|solo piano)(?![a-z])",
)
private val negative = Regex("不|非|无|未|拒绝|告别|并没|\\b(no|not|never|without|isn't|isn’t|former|unlike)\\b")
private val ambiguous = Regex("《|》|[“”\"]|合作|翻唱|影响|类似|相比|致敬|\\b(like|inspired|collaborat\\w*|cover|tribute|influence\\w*)\\b")
private val attribution = Regex(
    "擅长|主打|以.+为主|风格|专注|代表|歌手|音乐人|乐队|演奏|创作|主题|流派|作品融合|" +
        "\\b(is|are|plays?|makes?|creates?|known for|specializes in|band|artist|producer|duo|musician|act)\\b",
)
private val separator = Regex("[,;、|\\n]+")
private val sentences = Regex("[。！？!?;\\n.，,]+")
private fun normalize(s: String) = Normalizer.normalize(s, Normalizer.Form.NFKC).lowercase().trim()
private fun structured(values: List<String>) = values.flatMap { normalize(it).split(separator) }.map { it.trim() }.toSet()

internal data class Evidence(val tag: Boolean, val bio: Boolean, val repeated: Boolean, val weak: Boolean) {
    val strong = tag || bio || repeated
    val score = 1.0 - (if (tag) .10 else 1.0) * (if (bio) .24 else 1.0) *
        (if (repeated) .35 else 1.0) * (if (weak) .82 else 1.0)

    fun admits(tier: Tier) = when (tier) {
        Tier.A -> score >= .35
        Tier.B -> strong && score >= .65
        Tier.C -> tag && (bio || repeated) && score >= .95
    }
}

internal class ArtistEvidence(input: ArtisticThemeContext) {
    private val genres = structured(input.music.genres)
    private val tracks = input.music.trackGenres.entries.filter { it.key.isNotBlank() }.take(50).map { structured(it.value) }
    private val bio = normalize(input.description.take(4096))
    private val clauses = bio.split(sentences).filterNot { it.trim() in genres }
    private val broad = structured(input.music.tags) - genres
    private val weak = normalize((input.titles + input.title + input.music.subtitle + broad).joinToString("\n"))
    private val sources = (genres + broad + input.music.trackTags + tracks.flatten() + bio + weak).joinToString("\n")
    val veto = !input.complete || input.description.length > 4096 || protection.containsMatchIn(normalize(sources)) ||
        clauses.any { clause -> negative.containsMatchIn(clause) && Anchor.entries.any { it.pattern.containsMatchIn(clause) } } ||
        (genres + broad + tracks.flatten()).any { negative.containsMatchIn(it) }

    private val cache = mutableMapOf<Anchor, Evidence>()
    fun of(anchor: Anchor): Evidence = cache.getOrPut(anchor) {
        val count = tracks.count { tags -> anchor.terms.any { it in tags } }
        Evidence(
            tag = anchor.terms.any { it in genres },
            bio = clauses.any {
                anchor.pattern.containsMatchIn(it) && attribution.containsMatchIn(it) &&
                    !negative.containsMatchIn(it) && !ambiguous.containsMatchIn(it)
            },
            repeated = tracks.size >= 5 && count >= 3 && count * 5 >= tracks.size * 2,
            weak = anchor.pattern.containsMatchIn(weak),
        )
    }

    fun strength(id: ArtisticWordmarkId): Double? {
        if (id.tier == Tier.C && veto) return null
        if (id.context.isNotEmpty() && id.context.none { of(it).strong }) return null
        return id.anchors.map(::of).filter { it.admits(id.tier) }.maxOfOrNull { it.score }
    }
}
