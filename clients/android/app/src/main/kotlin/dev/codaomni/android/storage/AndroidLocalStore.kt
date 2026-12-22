// Android 本地持久化仓储：通过 SharedPreferences 持久化深浅主题、首选音质、平台登录态、喜爱曲目与听歌历史。

package dev.codaomni.android.storage

import android.content.Context
import dev.codaomni.shared.DirectStorage
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.SongModel
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

class AndroidLocalStore(context: Context) : DirectStorage {
    private val appContext = context.applicationContext
    private val prefs = appContext.getSharedPreferences("coda_omni_mobile_store", Context.MODE_PRIVATE)

    override fun getPluginsDir(): File = File(appContext.filesDir, "coda-plugins").apply { mkdirs() }

    override fun getString(key: String): String? = prefs.getString(key, null)

    override fun putString(key: String, value: String) {
        prefs.edit().putString(key, value).apply()
    }

    override fun remove(key: String) {
        prefs.edit().remove(key).apply()
    }

    fun loadDarkTheme(defaultDark: Boolean = true): Boolean = prefs.getBoolean("pref_dark_theme", defaultDark)

    fun saveDarkTheme(isDark: Boolean) {
        prefs.edit().putBoolean("pref_dark_theme", isDark).apply()
    }

    fun loadPreferredQuality(): String = prefs.getString("pref_quality", "lossless") ?: "lossless"

    fun savePreferredQuality(quality: String) {
        prefs.edit().putString("pref_quality", quality).apply()
    }

    fun loadBridgeUrl(): String = prefs.getString("pref_bridge_url", "") ?: ""

    fun saveBridgeUrl(url: String) {
        prefs.edit().putString("pref_bridge_url", url.trim()).apply()
    }

    fun loadLikedSongs(): List<SongModel> {
        val raw = prefs.getString("liked_songs_v1", null) ?: return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    parseSong(arr.optJSONObject(i))?.let { add(it) }
                }
            }
        }.getOrDefault(emptyList())
    }

    fun saveLikedSongs(songs: List<SongModel>) {
        val arr = JSONArray()
        songs.take(500).forEach { arr.put(serializeSong(it)) }
        prefs.edit().putString("liked_songs_v1", arr.toString()).apply()
    }

    fun loadHistory(): List<ListeningRecordModel> {
        val raw = prefs.getString("history_records_v1", null) ?: return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    val obj = arr.optJSONObject(i) ?: continue
                    val song = parseSong(obj.optJSONObject("song")) ?: continue
                    add(
                        ListeningRecordModel(
                            song = song,
                            playedAtMs = obj.optLong("playedAtMs", 0L),
                            listenedMs = obj.optLong("listenedMs", 0L),
                        ),
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    fun saveHistory(records: List<ListeningRecordModel>) {
        val arr = JSONArray()
        records.take(120).forEach { rec ->
            arr.put(
                JSONObject()
                    .put("song", serializeSong(rec.song))
                    .put("playedAtMs", rec.playedAtMs)
                    .put("listenedMs", rec.listenedMs),
            )
        }
        prefs.edit().putString("history_records_v1", arr.toString()).apply()
    }

    private fun serializeSong(s: SongModel): JSONObject = JSONObject()
        .put("id", s.id)
        .put("sourceId", s.sourceId)
        .put("title", s.title)
        .put("artistText", s.artistText)
        .put("albumName", s.albumName)
        .put("durationMs", s.durationMs)
        .put("coverUrl", s.coverUrl ?: "")
        .put("localUri", s.localUri ?: "")
        .put("artistId", s.artistId)
        .put("albumId", s.albumId)

    private fun parseSong(o: JSONObject?): SongModel? {
        o ?: return null
        val id = o.optString("id").trim()
        val title = o.optString("title").trim()
        if (id.isEmpty() || title.isEmpty()) return null
        return SongModel(
            id = id,
            sourceId = o.optString("sourceId", "local"),
            title = title,
            artistText = o.optString("artistText", "未知歌手"),
            albumName = o.optString("albumName", ""),
            durationMs = o.optLong("durationMs", 0L),
            coverUrl = o.optString("coverUrl").ifBlank { null },
            localUri = o.optString("localUri").ifBlank { null },
            artistId = o.optString("artistId", ""),
            albumId = o.optString("albumId", ""),
        )
    }
}
