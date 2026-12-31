// 统一搜索范围、匹配层级及来源优先级，保留平台内原始顺序。
package dev.codaomni.shared

private val spaces = Regex("\\s+")

internal fun searchText(value: String) = value.trim().lowercase().replace(spaces, " ")

private fun matchTier(value: String, query: String): Int {
    val text = searchText(value)
    return when {
        text == query -> 0
        text.startsWith(query) -> if (text[query.length].isLetterOrDigit()) 2 else 1
        text.contains(query) -> 3
        else -> 4
    }
}

fun SongModel.isDeviceAudio(): Boolean = sourceId.equals("local", true) &&
    localUri?.let { it.startsWith("content://") || it.startsWith("file://") || it.startsWith("/") } == true

fun SearchBundleResult.ranked(
    keyword: String,
    source: String,
    order: Map<String, Int>,
    primary: String? = null,
    local: List<SongModel> = emptyList(),
): SearchBundleResult {
    val q = searchText(keyword)
    val words = q.split(' ')
    val all = source.isBlank() || source.equals("aggregate", true)
    val library = source == "library"
    fun accepts(id: String) = !id.equals("local", true) && (all || source.equals(id, true))
    fun <T> rank(rows: List<T>, id: (T) -> String, key: (T) -> String, tier: (T) -> Int): List<T> =
        rows.distinctBy(key).map { it to tier(it) }.sortedWith(compareBy(
            { it.second }, { !id(it.first).equals(primary, true) },
            { order[id(it.first).lowercase()] ?: Int.MAX_VALUE }, { id(it.first).lowercase() },
        )).map { it.first }
    val device = when {
        library -> local
        all -> local.filter { it.isDeviceAudio() }
        else -> emptyList()
    }
    val matches = device.filter { song ->
        val fields = listOf(song.title, song.artistText, song.albumName).map(::searchText)
        words.all { word -> fields.any { word in it } }
    }
    return SearchBundleResult(
        songs = rank(
            matches + songs.filter { !library && accepts(it.sourceId) && it.id.isNotBlank() && it.title.isNotBlank() },
            { it.sourceId }, { it.songKey },
        ) { song ->
            val fields = song.artistText.split('/', '、', ',', '，', '&') + song.title + song.albumName
            if (words.all { word -> fields.any { searchText(it) == word } }) 0
            else fields.minOf { matchTier(it, q) }
        },
        artists = rank(
            artists.filter { !library && accepts(it.sourceId) },
            { it.sourceId }, { it.sourceId.lowercase() + ":" + it.id.ifBlank { searchText(it.name) } },
        ) { matchTier(it.name, q) },
        albums = rank(
            albums.filter { !library && accepts(it.sourceId) }, { it.sourceId }, { it.albumKey },
        ) { album ->
            val fields = album.artistName.split('/', '、', ',', '，', '&') + album.name
            if (words.all { word -> fields.any { searchText(it) == word } }) 0
            else fields.minOf { matchTier(it, q) }
        },
    )
}

internal fun SearchBundleResult.onlySource(source: String) = SearchBundleResult(
    songs.filter { it.sourceId.equals(source, true) },
    artists.filter { it.sourceId.equals(source, true) },
    albums.filter { it.sourceId.equals(source, true) },
)

internal operator fun SearchBundleResult.plus(other: SearchBundleResult) = SearchBundleResult(
    songs + other.songs, artists + other.artists, albums + other.albums,
)
