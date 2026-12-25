// 校验平台资料库完整响应、分页数据和缺失字段的不同语义。

package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AccountLibraryTest {
    private fun parse(input: String) = parseAccountLibrary(JSONObject(input), "a") {
        PlaylistItemModel(id = it.getString("id"), name = it.getString("name"))
    }

    @Test
    fun parsesBothFieldsFromTheSameSource() {
        val loaded = parse(
            """{"playlists":[{"id":"p","name":"测试"}],"likedSongs":{"items":[{"id":"s","title":"曲目","sourceId":"b"}]}}""",
        )!!
        assertEquals("a:p", loaded.playlists!!.single().playlistKey)
        assertEquals("a:s", loaded.likedSongs!!.single().songKey)
    }

    @Test
    fun emptyRowsAreDistinctFromUnavailableAndMalformedResponses() {
        assertNull(parse("""{}"""))
        assertNull(parse("""{"likedSongs":[{}]}"""))
        val loaded = parse("""{"likedSongs":[]}""")!!
        assertNull(loaded.playlists)
        assertTrue(loaded.likedSongs!!.isEmpty())
        assertNull(parse("""{"playlists":[]}""")!!.likedSongs)
    }

    @Test
    fun songPayloadPreservesAlbumIdAndExtraData() {
        val song = SongModel(
            id = "h1",
            sourceId = "mock",
            title = "曲目",
            albumId = "80801225",
            albumName = "专辑",
            extraJson = """{"albumAudioId":"574622983"}""",
        )
        val payload = songToPluginJson(song)
        assertEquals("80801225", payload.getString("albumId"))
        assertEquals("80801225", payload.getJSONObject("album").getString("id"))
        assertEquals("574622983", payload.getJSONObject("data").getString("albumAudioId"))
    }
}
