// 按 NDJSON 行发布可用来源，同一实体仅在第一次出现时追加。
package dev.codaomni.shared

import org.json.JSONObject

internal fun SearchBundleResult.append(batch: SearchBundleResult) = SearchBundleResult(
    (songs + batch.songs).distinctBy { it.songKey },
    (artists + batch.artists).distinctBy { it.artistKey },
    (albums + batch.albums).distinctBy { it.albumKey },
)

internal fun searchBatch(row: JSONObject, source: String): SearchBundleResult {
    val id = row.getString("sourceId")
    if (source != "aggregate" && source.isNotBlank() && id != source) return SearchBundleResult()
    fun rows(key: String): List<JSONObject> {
        val array = row.optJSONArray(key) ?: return emptyList()
        return (0 until array.length()).mapNotNull { array.optJSONObject(it) }
            .filter { it.optCleanString("sourceId", id) == id }
    }
    return SearchBundleResult(
        rows("songs").map { parsePluginSong(it, id) }.filter { it.id.isNotBlank() && it.title.isNotBlank() },
        rows("artists").mapNotNull { parseArtistSummaryJson(it, id, row.optString("sourceName")) },
        rows("albums").mapNotNull { parseAlbumSummaryJson(it, id) },
    )
}
