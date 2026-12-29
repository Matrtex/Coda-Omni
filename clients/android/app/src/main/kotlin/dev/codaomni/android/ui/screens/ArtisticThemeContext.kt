// 将详情页首屏、曲库与封面归并为一次主题决策的输入，分页和播放状态互不干扰。
package dev.codaomni.android.ui.screens

import dev.codaomni.shared.AlbumDetailModel
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.ArtistDetailModel
import dev.codaomni.shared.DetailKind
import dev.codaomni.shared.DetailMusicInfo
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.SongModel
import dev.codaomni.shared.musicReleaseYear

internal data class ArtisticPageMetadata(
    val subtitle: String = "",
    val description: String = "",
    val tags: List<String> = emptyList(),
    val artists: List<String> = emptyList(),
    val songTitles: List<String> = emptyList(),
    val albumNames: List<String> = emptyList(),
    val trackTags: List<String> = emptyList(),
    val releaseYears: List<Int> = emptyList(),
    val trackCount: Int = 0,
    val albumCount: Int = 0,
)

internal enum class ReleaseEra {
    EARLY, SEVENTIES, EIGHTIES, NINETIES, MILLENNIUM, MODERN;

    companion object {
        fun of(year: Int) = when {
            year < 1970 -> EARLY
            year < 1980 -> SEVENTIES
            year < 1990 -> EIGHTIES
            year < 2000 -> NINETIES
            year < 2010 -> MILLENNIUM
            else -> MODERN
        }
    }
}

internal data class ArtisticThemeContext(
    val title: String,
    val entityKey: String,
    val kind: DetailEntityKind,
    val cover: CoverMoodAnalysis,
    val page: ArtisticPageMetadata = ArtisticPageMetadata(),
) {
    val text = analyzeTitleText(title)
    val semantics = analyzeThemeSemantics(text.normalized, kind, page)
    val eraDistribution = page.releaseYears.filter { it in 1900..2099 }
        .ifEmpty { mentionedDecades(text.normalized, page) }
        .groupingBy(ReleaseEra::of).eachCount().let { counts ->
            val size = counts.values.sum().toFloat()
            counts.mapValues { it.value / size }
        }
}

private val DECADE = Regex("""(?<!\d)(?:(?:19)?([789]0)|(?:20)?(00|10|20))(?:['’]?[sS]|年代)|([七八九])十年代|千禧年|(?i:y2k)""")

// 没有结构化发行日期时才读取明确的年代标记，避免把简介中的出生年份当作作品年代。
private fun mentionedDecades(title: String, page: ArtisticPageMetadata): List<Int> {
    val text = listOf(title, page.subtitle, page.description.take(2048)) + page.tags.take(32)
    return DECADE.findAll(text.joinToString("\n")).map { match ->
        when {
            match.groupValues[1].isNotEmpty() -> 1900 + match.groupValues[1].toInt()
            match.groupValues[2].isNotEmpty() -> 2000 + match.groupValues[2].toInt()
            match.groupValues[3].isNotEmpty() -> 1970 + "七八九".indexOf(match.groupValues[3]) * 10
            else -> 2000
        }
    }.distinct().toList()
}

internal fun artistThemeMetadata(detail: ArtistDetailModel?): ArtisticPageMetadata {
    val albums = detail?.albums.orEmpty()
    val library = libraryMetadata(detail?.hotSongs.orEmpty(), detail?.music, detail?.musicSize ?: 0, albums)
    return library.copy(
        subtitle = detail?.music?.subtitle.orEmpty(),
        description = detail?.briefDesc.orEmpty(),
        artists = (detail?.aliases.orEmpty() + library.artists + albums.take(DetailKind.ARTIST_ALBUMS.limit).map { it.artistName }).distinct(),
        albumCount = maxOf(detail?.albumSize ?: 0, albums.size, library.albumCount),
    )
}

internal fun albumThemeMetadata(
    detail: AlbumDetailModel?,
    artistName: String,
    subtitle: String,
    total: Int,
): ArtisticPageMetadata {
    val tracks = libraryMetadata(detail?.tracks.orEmpty(), detail?.music, total)
    val albumYear = musicReleaseYear(detail?.publishDate.orEmpty())
    return tracks.copy(
        subtitle = listOf(subtitle, detail?.music?.subtitle.orEmpty(), detail?.company.orEmpty())
            .filter { it.isNotBlank() && it != artistName }.distinct().joinToString(" · "),
        description = detail?.description.orEmpty(),
        artists = (listOf(artistName) + tracks.artists).distinct(),
        albumCount = 1,
        releaseYears = albumYear?.let { listOf(it) } ?: tracks.releaseYears,
    )
}

internal fun playlistThemeMetadata(playlist: PlaylistItemModel, tracks: List<SongModel>): ArtisticPageMetadata =
    libraryMetadata(tracks, playlist.music, playlist.trackCount).copy(
        subtitle = listOf(playlist.music.subtitle, playlist.sourceName).filter(String::isNotBlank).joinToString(" · "),
        description = playlist.copywriter,
        tags = playlist.music.tags + listOfNotNull(playlist.groupName.takeIf(String::isNotBlank)),
    )

// 固定采用首批排行与专辑，滚动加载后续页不会稀释热门作品；同名专辑只贡献一次语义证据。
private fun libraryMetadata(
    tracks: List<SongModel>,
    music: DetailMusicInfo?,
    total: Int,
    albums: List<AlbumItemModel> = emptyList(),
): ArtisticPageMetadata {
    val songs = tracks.take(DetailKind.PLAYLIST.limit)
    val releases = albums.take(DetailKind.ARTIST_ALBUMS.limit)
    val albumNames = (releases.map { it.name } + songs.map { it.albumName }).filter(String::isNotBlank).distinct()
    val years = releases.mapNotNull { musicReleaseYear(it.publishDate) }
    return ArtisticPageMetadata(
        artists = songs.map { it.artistText }.distinct(),
        songTitles = songs.map { it.title }.distinct(),
        albumNames = albumNames,
        tags = music?.tags.orEmpty(),
        trackTags = music?.trackTags.orEmpty(),
        releaseYears = years.ifEmpty { music?.releaseYears.orEmpty() },
        trackCount = maxOf(total, tracks.size),
        albumCount = albumNames.size,
    )
}
