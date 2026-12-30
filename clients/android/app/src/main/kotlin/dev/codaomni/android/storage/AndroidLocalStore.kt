// Android 本地持久化仓储：通过 SharedPreferences 持久化深浅主题、首选音质、平台登录态、喜爱曲目与听歌历史。

package dev.codaomni.android.storage

import android.content.Context
import android.content.Intent
import android.net.Uri
import dev.codaomni.shared.AlbumItemModel
import dev.codaomni.shared.DirectStorage
import dev.codaomni.shared.ListeningRecordModel
import dev.codaomni.shared.PlaylistItemModel
import dev.codaomni.shared.RecommendBundleModel
import dev.codaomni.shared.SongModel
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

class AndroidLocalStore(context: Context) : DirectStorage {
    private val appContext = context.applicationContext
    private val prefs = appContext.getSharedPreferences("coda_omni_mobile_store", Context.MODE_PRIVATE)

    override fun nativeServiceContext(): Context = appContext
    override fun getPluginsDir(): File = File(appContext.filesDir, "coda-plugins").apply { mkdirs() }

    override fun getString(key: String): String? = prefs.getString(key, null)

    override fun putString(key: String, value: String) {
        prefs.edit().putString(key, value).apply()
    }

    override fun commitPluginIndex(value: String) {
        check(prefs.edit().putString("coda_local_plugins_index_v1", value).commit()) { "插件索引写入失败" }
    }

    override fun remove(key: String) {
        prefs.edit().remove(key).apply()
    }

    fun loadDarkTheme(defaultDark: Boolean = true): Boolean = prefs.getBoolean("pref_dark_theme", defaultDark)

    fun saveDarkTheme(isDark: Boolean) {
        prefs.edit().putBoolean("pref_dark_theme", isDark).apply()
    }

    fun loadDockVisualStyle(defaultId: String = "plan_a"): String =
        prefs.getString("pref_dock_visual_style", defaultId) ?: defaultId

    fun saveDockVisualStyle(styleId: String) {
        prefs.edit().putString("pref_dock_visual_style", styleId).apply()
    }

    fun loadPreferredQuality(sourceId: String): String = prefs.getString("platform_quality_$sourceId", "").orEmpty()

    fun savePreferredQuality(sourceId: String, quality: String) {
        prefs.edit().putString("platform_quality_$sourceId", quality).apply()
    }

    fun loadBridgeUrl(): String = prefs.getString("pref_bridge_url", "") ?: ""

    fun saveBridgeUrl(url: String) {
        prefs.edit().putString("pref_bridge_url", url.trim()).apply()
    }

    // 旧版混存了手动收藏和自动导入的云端喜欢，保留原始数据供逐首恢复。
    fun loadLegacyLikes(): List<SongModel> = readLikes("liked_songs_v1")

    fun loadLocalLikes(): List<SongModel>? =
        if (prefs.contains("liked_local_v2")) readLikes("liked_local_v2") else null

    private fun readLikes(key: String): List<SongModel> {
        val raw = prefs.getString(key, null) ?: return emptyList()
        return runCatching {
            val arr = JSONArray(raw)
            buildList {
                for (i in 0 until arr.length()) {
                    parseSong(arr.optJSONObject(i))?.let { add(it) }
                }
            }
        }.getOrDefault(emptyList())
    }

    fun loadImportedTracks(): List<SongModel> = readLikes("imported_tracks")

    fun importAudio(rows: List<SongModel>, tracks: MutableList<SongModel>, folder: Boolean): Int {
        val saved = loadImportedTracks().toMutableList()
        val before = tracks.size
        val known = tracks.mapTo(hashSetOf()) { it.localUri }
        rows.forEach { song ->
            val uri = song.localUri ?: return@forEach
            if (!known.add(uri)) return@forEach
            tracks.add(0, song)
            try {
                // 文件夹的持久授权已由目录选择器获取，单个文档另行申请。
                if (!folder) appContext.contentResolver.takePersistableUriPermission(Uri.parse(uri), Intent.FLAG_GRANT_READ_URI_PERMISSION)
                saved.add(0, song)
            } catch (_: SecurityException) {
                // 部分文档提供方只授权当前会话。
            }
        }
        saveImportedTracks(saved)
        return tracks.size - before
    }

    private fun saveImportedTracks(songs: List<SongModel>) {
        val data = JSONArray()
        songs.forEach { data.put(serializeSong(it)) }
        putString("imported_tracks", data.toString())
    }

    fun saveLocalLikes(songs: List<SongModel>) {
        val arr = JSONArray()
        songs.forEach { arr.put(serializeSong(it)) }
        prefs.edit().putString("liked_local_v2", arr.toString()).apply()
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

    /** 仅在确认来源和账号一致后复用首屏。 */
    fun saveHomeSnapshot(scope: String, bundle: RecommendBundleModel) {
        if (bundle == RecommendBundleModel()) return remove("home_bundle_snapshot_v1")
        val tArr = JSONArray().apply { bundle.tracks.take(24).forEach { put(serializeSong(it)) } }
        val pArr = JSONArray().apply {
            bundle.playlists.filterNot { it.isPersonalized }.take(16).forEach { p ->
                put(
                    JSONObject()
                        .put("id", p.id)
                        .put("sourceId", p.sourceId)
                        .put("sourceName", p.sourceName)
                        .put("shortName", p.shortName)
                        .put("name", p.name)
                        .put("coverUrl", p.coverUrl ?: "")
                        .put("copywriter", p.copywriter)
                        .put("trackCount", p.trackCount)
                        .put("isPersonalized", p.isPersonalized),
                )
            }
        }
        val aArr = JSONArray().apply {
            bundle.albums.take(16).forEach { a ->
                put(
                    JSONObject()
                        .put("id", a.id)
                        .put("sourceId", a.sourceId)
                        .put("name", a.name)
                        .put("artistName", a.artistName)
                        .put("coverUrl", a.coverUrl ?: "")
                        .put("publishDate", a.publishDate)
                        .put("trackCount", a.trackCount)
                        .put("artistId", a.artistId),
                )
            }
        }
        val root = JSONObject().put("scope", scope).put("tracks", tArr).put("playlists", pArr).put("albums", aArr)
        prefs.edit().putString("home_bundle_snapshot_v1", root.toString()).apply()
    }

    fun loadHomeSnapshot(scope: String): RecommendBundleModel? {
        val raw = prefs.getString("home_bundle_snapshot_v1", null)?.trim().orEmpty()
        if (raw.isEmpty()) return null
        return runCatching {
            val root = JSONObject(raw)
            if (root.optString("scope") != scope) return null
            val tracks = buildList {
                val arr = root.optJSONArray("tracks")
                if (arr != null) for (i in 0 until arr.length()) parseSong(arr.optJSONObject(i))?.let { add(it) }
            }
            val playlists = buildList {
                val arr = root.optJSONArray("playlists")
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        val o = arr.optJSONObject(i) ?: continue
                        if (o.optBoolean("isPersonalized")) continue
                        val id = o.optString("id").trim()
                        val name = o.optString("name").trim()
                        if (id.isEmpty() || name.isEmpty()) continue
                        add(
                            PlaylistItemModel(
                                id = id,
                                sourceId = o.optString("sourceId"),
                                sourceName = o.optString("sourceName"),
                                shortName = o.optString("shortName"),
                                name = name,
                                coverUrl = o.optString("coverUrl").ifBlank { null },
                                copywriter = o.optString("copywriter"),
                                trackCount = o.optInt("trackCount", 0),
                                isPersonalized = o.optBoolean("isPersonalized", false),
                            ),
                        )
                    }
                }
            }
            val albums = buildList {
                val arr = root.optJSONArray("albums")
                if (arr != null) {
                    for (i in 0 until arr.length()) {
                        val o = arr.optJSONObject(i) ?: continue
                        val id = o.optString("id").trim()
                        val name = o.optString("name").trim()
                        if (id.isEmpty() || name.isEmpty()) continue
                        add(
                            AlbumItemModel(
                                id = id,
                                sourceId = o.optString("sourceId"),
                                name = name,
                                artistName = o.optString("artistName", "未知歌手"),
                                coverUrl = o.optString("coverUrl").ifBlank { null },
                                publishDate = o.optString("publishDate"),
                                trackCount = o.optInt("trackCount", 0),
                                artistId = o.optString("artistId"),
                            ),
                        )
                    }
                }
            }
            if (tracks.isEmpty() && playlists.isEmpty() && albums.isEmpty()) null
            else RecommendBundleModel(tracks = tracks, playlists = playlists, albums = albums)
        }.getOrNull()
    }

    private fun serializeSong(s: SongModel): JSONObject = JSONObject()
        .put("id", s.id)
        .put("sourceId", s.sourceId)
        .put("title", s.title)
        .put("artistText", s.artistText)
        .put("likedAt", s.likedAt)
        .put("coverReferer", s.coverReferer)
        .put("albumName", s.albumName)
        .put("durationMs", s.durationMs)
        .put("coverUrl", s.coverUrl ?: "")
        .put("localUri", s.localUri ?: "")
        .put("artistId", s.artistId)
        .put("albumId", s.albumId)
        .put("pluginFields", s.pluginFieldsJson)
        .apply {
            val extra = s.extraJson?.trim()
            if (!extra.isNullOrEmpty() && extra.startsWith('{')) {
                runCatching { put("data", JSONObject(extra)) }
            }
        }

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
            likedAt = o.optLong("likedAt").takeIf { it > 0 },
            coverReferer = o.optString("coverReferer").ifBlank { null },
            albumName = o.optString("albumName", ""),
            durationMs = o.optLong("durationMs", 0L),
            coverUrl = o.optString("coverUrl").ifBlank { null },
            localUri = o.optString("localUri").ifBlank { null },
            artistId = o.optString("artistId", ""),
            albumId = o.optString("albumId", ""),
            extraJson = o.optJSONObject("data")?.toString(),
            pluginFieldsJson = o.optString("pluginFields").ifBlank { null },
        )
    }
}
