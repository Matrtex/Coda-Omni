// 以多语种流派与意象词典提取稀疏主题向量，按字段可靠度和不同证据数量加权。
package dev.codaomni.android.ui.screens

import java.text.Normalizer

internal enum class ThemeSignal(val keywords: String) {
    ROCK("rock|rockabilly|hard rock|摇滚|搖滾|电吉他|ロック|록밴드"),
    METAL("metal|metalcore|deathcore|thrash|doom|heavy metal|重金属|金属|金属核|金屬|メタル|메탈"),
    DARK("goth|gothic|dark|darkwave|industrial|黑暗|暗黑|哥特|工业|地狱|暗夜|暗黒"),
    HORROR("halloween|万圣节|horror|blood|bloody|vampire|haunted|nightmare|恐怖|血腥|鲜血|噩梦|惊悚|吸血鬼|骷髅"),
    GRUNGE("grunge|garage|alternative|车库|油渍|另类|垃圾摇滚|粗粝"),
    PUNK("punk|hardcore|punkrock|朋克|庞克|硬核|叛逆|パンク"),
    STREET("graffiti|street|hip hop|hiphop|rap|trap|涂鸦|街头|嘻哈|说唱|滑板|힙합"),
    CYBER("cyber|cyberpunk|neon|glitch|matrix|赛博|賽博|霓虹|故障|机甲|ネオン|サイバー|네온"),
    ELECTRONIC("electronic|electronica|electro|edm|techno|trance|house|dubstep|idm|电子|電音|电音|電子|テクノ|일렉트로닉"),
    SYNTH("synth|synthwave|synthpop|retrowave|outrun|vaporwave|合成波|合成器|蒸汽波"),
    FUTURE("future|futuristic|science fiction|sci fi|quantum|digital|android|robot|ai|科技|未来|未來|数字|量子|机械|科幻|미래"),
    DISSOLVE("dissolve|disintegration|decay|fragment|entropy|消散|粒子消散|particle dissolve|解构|崩解|碎片|熵增|湮灭"),
    STIPPLE("stipple|noise|granular|grain|stardust|particles|particle|pointillism|噪点|噪聲|噪声|微粒|微尘|颗粒|粒子|星尘|星塵|点云|ノイズ"),
    ORIENTAL("国风|國風|古风|古風|中国风|中式|古典诗词|唐诗|宋词|戏曲|京剧|江湖|武侠|古筝|琵琶|汉服|guofeng|guzheng"),
    INK("水墨|禅|禪|留白|山水|写意|空山|古琴|墨韵|墨色|飞白|竹笛|zen|sumi e|guqin|墨絵"),
    PORCELAIN("青花|青瓷|瓷器|瓷韵|陶瓷|瓷釉|汝窑|景德镇|釉色|釉裂|porcelain|ceramic|celadon"),
    SEAL("篆刻|印章|金石|朱砂|雕版|木刻|方印|篆书|版画|woodcut"),
    NATURE("forest|woods|woodland|leaves|meadow|botanical|flower|wildflower|nature|garden|森林|自然|树林|草木|花园|山林|田野|溪流|绿意|林间|木漏れ日|숲"),
    FOLK("folk|acoustic|bluegrass|country|民谣|民謠|田园|乡村|抒情|民谣吉他|木吉他|原声吉他|フォーク|포크"),
    COMIC("comic|comics|manga|anime|pop art|superhero|美漫|漫画|动漫|二次元|波普|日漫|アニメ|マンガ|애니메이션"),
    POP("pop|popstar|britpop|kpop|jpop|流行|偶像|甜酷|ポップ|아이돌"),
    DANCE("dance|disco|funk|club|dancefloor|舞曲|舞池|迪斯科|放克|댄스"),
    RETRO("retro|vintage|nostalgia|oldies|city pop|citypop|复古|怀旧|老歌|经典金曲|昭和|シティポップ|레트로"),
    ARCADE("arcade|8 bit|8bit|chiptune|pixel|video game|街机|像素|红白机|电玩|游戏机|游戏音乐|ゲーム"),
    TAPE("cassette|mixtape|tape|analog|analogue|walkman|磁带|卡带|录音带|随身听|卡式|カセット"),
    VINYL("vinyl|turntable|gramophone|黑胶|黑膠|唱片机|留声机|レコード"),
    CLASSICAL("classical|baroque|symphony|orchestra|concerto|opera|sonata|nocturne|quartet|chamber|古典|交响|巴洛克|协奏曲|奏鸣曲|室内乐|歌剧|管弦|クラシック|클래식"),
    LUXURY("couture|luxury|gold|golden|royal|velvet|elegance|高定|奢华|宫廷|鎏金|典雅|华丽|丝绒|珠宝"),
    FROST("winter|snow|snowfall|snowflake|ice|icy|frost|frozen|glacier|blizzard|冬|雪|冰|霜|極寒|凛冽|겨울|눈꽃"),
    FIRE("fire|flames|flame|burn|burning|ember|inferno|blaze|烈火|烈焰|火焰|炽热|燃烧|余烬|火山|灼热|热血|炎|불꽃"),
    LIQUID("psychedelic|psychedelia|liquid|molten|fluid|mercury|acid|melting|迷幻|液态|流体|水银|熔融|融化|幻觉|サイケ"),
    JAZZ("jazz|blues|swing|bebop|saxophone|jazzhop|爵士|蓝调|布鲁斯|萨克斯|ジャズ|재즈"),
    FILM("film|cinema|cinematic|soundtrack|ost|35mm|电影|胶片|银幕|原声带|配乐|映像|映画|영화"),
    AMBIENT("ambient|chill|chillout|dream|ocean|waves|piano|lo fi|lofi|氛围|环境音乐|治愈|梦境|海浪|钢琴|轻音乐|冥想|安眠|癒し"),
    INDIE("indie|experimental|avant garde|minimal|modern|独立|实验|先锋|极简|后现代|インディー"),
}

private val SEPARATORS = Regex("""[^\p{L}\p{N}]+""")
private fun normalize(value: String) =
    Normalizer.normalize(value, Normalizer.Form.NFKC).lowercase().replace(SEPARATORS, " ").trim()

private val SIGNAL_INDEX = ThemeSignal.entries.flatMap { signal ->
    signal.keywords.split('|').map { normalize(it) to signal }
}.groupBy { it.first.first() }

private fun Char?.latinWord() = this != null && (this in 'a'..'z' || isDigit())

// 按首字符索引，拉丁词仅整词命中（例如 rock 不匹配 rocket），汉日韩词可在连续文本内匹配。
private fun matches(value: String, hits: MutableMap<ThemeSignal, MutableSet<String>>) {
    val text = normalize(value)
    for (i in text.indices) {
        val candidates = SIGNAL_INDEX[text[i]] ?: continue
        if (text[i].latinWord() && text.getOrNull(i - 1).latinWord()) continue
        for ((keyword, signal) in candidates) {
            if (!text.startsWith(keyword, i)) continue
            if (keyword.last().latinWord() && text.getOrNull(i + keyword.length).latinWord()) continue
            hits.getOrPut(signal) { mutableSetOf() }.add(keyword)
        }
    }
}

internal fun analyzeThemeSemantics(
    title: String,
    kind: DetailEntityKind,
    page: ArtisticPageMetadata,
): Map<ThemeSignal, Float> {
    val vector = mutableMapOf<ThemeSignal, Float>()
    fun add(values: List<String>, weight: Float, maxLength: Int = 160) {
        val hits = mutableMapOf<ThemeSignal, MutableSet<String>>()
        for (value in values) {
            if (value.isNotBlank()) matches(value.take(maxLength), hits)
        }
        for ((signal, terms) in hits) {
            val evidence = weight * (1f + 0.25f * (terms.size - 1).coerceAtMost(3))
            vector[signal] = (vector.getOrDefault(signal, 0f) + evidence).coerceAtMost(1.4f)
        }
    }
    // 姓名与厂牌常含偶然同名词；专辑、歌单标题和显式标签有更高解释力。
    add(listOf(title), if (kind == DetailEntityKind.ARTIST) 0.36f else 1.05f)
    add(page.tags.take(32), 1.12f)
    add(listOf(page.description), 0.88f, 3072)
    add(listOf(page.subtitle), 0.47f, 384)
    add(page.trackTags.take(48), 0.72f)
    add(page.songTitles, 0.49f)
    add(page.albumNames.filterNot { it.equals(title, true) }, 0.55f)
    add(page.artists.filterNot { it.equals(title, true) }, 0.20f)
    return vector
}
