// 回归跨设备文件交换、旧版兼容、冲突保留与损坏拒绝。
package dev.codaomni.shared

import org.junit.Assert.*
import org.junit.Test

class LocalPlaylistsTest {
    private val a = SongModel("1", "a", "同名", "甲", "专辑", albumId = "al", extraJson = """{"tokenId":"music"}""")
    private val b = SongModel("1", "b", "同名", "乙")
    private val list = LocalPlaylist("原名", listOf(a), "id")

    @Test
    fun crossDeviceRoundTripAndPrivateUris() {
        val uri = SongModel("l", "local", "本地", localUri = "content://media/audio/1")
        val mixed = list.update(listOf(a, b, uri))
        assertEquals(mixed, PlaylistJson.decode(PlaylistJson.encode(listOf(mixed), true), true).single())
        val exported = PlaylistJson.encode(listOf(mixed))
        assertFalse(exported.contains("content://"))
        assertEquals(listOf(a, b, uri.copy(localUri = null)), PlaylistJson.read(exported.byteInputStream()).single().songs)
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
    fun malformedFileFailsAsOneUnit() {
        listOf("{", "null", "[] junk", """{"songs":[{}]}""",
            """[{"id":"x","name":"坏","songs":[{"id":"a","sourceId":"a","title":"好"},{}]}]""",
            """{"localPlaylists":[{"id":"bad","title":"缺曲目"}]}""").forEach { raw ->
            assertThrows(Exception::class.java) { PlaylistJson.decode(raw) }
        }
    }
}
