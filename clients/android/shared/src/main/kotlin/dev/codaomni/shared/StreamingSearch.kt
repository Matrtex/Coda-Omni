// 按 NDJSON 行发布可用来源，同一实体仅在第一次出现时追加。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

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

internal suspend fun BridgeApiClient.streamSearch(
    keyword: String,
    source: String,
    publish: suspend (SearchBundleResult) -> Unit,
): SearchBundleResult? {
    val body = JSONObject().put("keyword", keyword)
    if (source.isNotBlank() && source != "aggregate") body.put("sourceIds", JSONArray().put(source))
    val conn = URL("$baseUrl/api/aggregate/search/stream").openConnection() as HttpURLConnection
    var snapshot = SearchBundleResult()
    try {
        conn.requestMethod = "POST"
        conn.connectTimeout = 8000
        conn.readTimeout = 15000
        conn.instanceFollowRedirects = false
        conn.doOutput = true
        conn.setRequestProperty("Content-Type", "application/json")
        conn.outputStream.use { it.write(body.toString().toByteArray()) }
        if (conn.responseCode !in 200..299) return null
        conn.inputStream.bufferedReader(Charsets.UTF_8).use { reader ->
            while (true) {
                currentCoroutineContext().ensureActive()
                val line = reader.readLine() ?: break
                if (line.isBlank()) continue
                val batch = searchBatch(JSONObject(line), source)
                snapshot = snapshot.append(batch)
                publish(snapshot)
            }
        }
        return snapshot
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        return snapshot.takeUnless { it == SearchBundleResult() }
    } finally {
        conn.disconnect()
    }
}
