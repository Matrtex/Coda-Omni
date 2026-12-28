// 回归跨设备统一版本化歌单 JSON 往返、旧版兼容、冲突合并、敏感字段清洗与坏文件拒绝。
package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class LocalPlaylistsTest {
    private val a = SongModel("1", "a", "同名", "甲", "专辑", albumId = "al", extraJson = """{"tokenId":"music"}""")
    private val b = SongModel("1", "b", "同名", "乙")
    private val list = LocalPlaylist("原名", listOf(a), "id")

    private fun readFixture(name: String): String {
        var dir: File? = File(System.getProperty("user.dir") ?: ".").canonicalFile
        while (dir != null && !File(dir, "core/fixtures/playlist-exchange").isDirectory) {
            dir = dir.parentFile
        }
        val target = File(requireNotNull(dir), "core/fixtures/playlist-exchange/$name")
        assertTrue("应能找到全端共用样例: $target", target.isFile)
        return target.readText(Charsets.UTF_8)
    }

    @Test
    fun crossDeviceRoundTripAndPrivateUris() {
        val uri = SongModel("l", "local", "本地", localUri = "content://media/audio/1")
        val mixed = list.update(listOf(a, b, uri))
        assertEquals(mixed, PlaylistJson.decode(PlaylistJson.encode(listOf(mixed), true), true).single())
        val exportedSingle = PlaylistJson.encodeSingle(mixed, 1735344000000L)
        val env = JSONObject(exportedSingle)
        assertEquals(PlaylistJson.SCHEMA, env.getString("schema"))
        assertEquals(PlaylistJson.SCHEMA_VERSION, env.getInt("schemaVersion"))
        assertEquals("playlist", env.getString("kind"))
        assertFalse(exportedSingle.contains("content://"))
        assertEquals(listOf(a, b, uri.copy(localUri = null)), PlaylistJson.read(exportedSingle.byteInputStream()).single().songs)
        assertEquals(a, PlaylistJson.decode(PlaylistJson.exportSong(a)).single().songs.single())
    }

    @Test
    fun importsWpfAndWebAndResolvesConflictsIdFirst() {
        val wpf = PlaylistJson.decode("""[{"Name":"原名","Songs":[{"SourceId":"b","Id":1,"Title":"同名","ArtistText":"乙"}]}]""")
        val web = PlaylistJson.decode("""{"localPlaylists":[{"id":"id","title":"异名","songs":[
            {"id":"1","sourceId":"a","title":"覆盖"},{"id":"1","sourceId":"b","title":"重复"}]}]}""")
        val merged = mergePlaylists(listOf(list), wpf + web)
        val numeric = b.copy(pluginFieldsJson = """{"id":1}""")
        assertEquals(listOf(a, numeric), merged.single().songs)
        assertEquals(1, songToPluginJson(merged.single().songs.last()).get("id"))
        assertEquals("原名", merged.single().title)
        assertEquals(merged, mergePlaylists(merged, web + wpf))
        assertEquals(listOf(numeric, a), merged.single().songs.moved(0, 1))
    }

    @Test
    fun sharedFixturesRoundTripMergeAndSanitize() {
        val base = PlaylistJson.decode(readFixture("v1-single-mixed.json"))
        val wpf = PlaylistJson.decode(readFixture("legacy-wpf-playlists.json"))
        val web = PlaylistJson.decode(readFixture("legacy-web-local-playlists.json"))
        val androidLegacy = PlaylistJson.decode(readFixture("legacy-android-array.json"))

        assertEquals(1, wpf.size)
        val merged = mergePlaylists(base, wpf + web + androidLegacy)
        assertEquals(2, merged.size)
        assertEquals("夜航混合歌单", merged[0].title)
        assertEquals(
            listOf("source-alpha:1001", "source-beta:1001", "local:local-track-7", "local:win-local-9", "source-delta:3003"),
            merged[0].songs.map { it.songKey },
        )

        val exportedAll = PlaylistJson.encodeAll(merged, 1735346000000L)
        assertEquals("playlists", JSONObject(exportedAll).getString("kind"))
        listOf("SESSION=secret", "SUQzAwAAAA==", "should-be-removed", "tok-123", "ticket=", "private.flac", "stream.mp3", "secret.flac", "content://")
            .forEach { forbidden -> assertFalse("导出不应包含敏感内容: $forbidden", exportedAll.contains(forbidden)) }

        val decodedAgain = PlaylistJson.decode(exportedAll)
        assertEquals(merged[0].songs.map { it.songKey }, decodedAgain[0].songs.map { it.songKey })
        assertEquals(merged, mergePlaylists(merged, wpf + web + androidLegacy))
    }

    @Test
    fun malformedFileFailsAsOneUnit() {
        val cases = JSONObject(readFixture("invalid-cases.json")).getJSONArray("cases")
        for (i in 0 until cases.length()) {
            val raw = cases.getJSONObject(i).getString("raw")
            assertThrows(Exception::class.java) { PlaylistJson.decode(raw) }
        }
        val deep = "[".repeat(70) + "]".repeat(70)
        assertThrows(Exception::class.java) { PlaylistJson.decode(deep) }
    }

    @Test
    fun crossPlatformHandoffRoundTripHook() {
        val inPath = System.getenv("CODA_ROUNDTRIP_IN")
        val raw = if (!inPath.isNullOrBlank()) File(inPath).readText(Charsets.UTF_8) else readFixture("v1-single-mixed.json")
        val lists = PlaylistJson.decode(raw)
        assertTrue(lists.isNotEmpty())
        val single = PlaylistJson.encodeSingle(lists.first(), 1735344000000L)
        val all = PlaylistJson.encodeAll(lists, 1735344000000L)
        System.getenv("CODA_ROUNDTRIP_OUT_SINGLE")?.takeIf { it.isNotBlank() }?.let { File(it).writeText(single, Charsets.UTF_8) }
        System.getenv("CODA_ROUNDTRIP_OUT_ALL")?.takeIf { it.isNotBlank() }?.let { File(it).writeText(all, Charsets.UTF_8) }
        assertEquals(1, PlaylistJson.decode(single).size)
        assertEquals(lists.size, PlaylistJson.decode(all).size)
    }
}
