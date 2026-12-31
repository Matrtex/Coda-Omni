// 回归跨平台全量排序、游标、详情元数据与红心回执。
package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.IOException

class LibraryPagesTest {
    @Test
    fun completeLibraryWithIrregularOverlapsAndRetryBeforeFirstSlice() = runBlocking {
        val requests = mutableListOf<Int>()
        var interrupted = false
        val cloud = collectLikes(listOf("a")) { offset ->
            requests.add(offset)
            if (offset == 37 && !interrupted) {
                interrupted = true
                throw IOException("断线")
            }
            val end = minOf(1051, offset + if (offset == 0) 37 else 193)
            JSONObject().put("offset", offset).put("total", 1051).put("hasMore", end < 1051)
                .put("nextOffset", end).put("items", JSONArray().apply {
                    for (id in maxOf(0, offset - 1) until end) {
                        put(JSONObject().put("id", id).put("title", "song-$id").put("likedAt", 1700000000 + id))
                    }
                })
        }.getValue("a")
        assertEquals(listOf(0, 37, 37, 230, 423, 616, 809, 1002), requests)
        assertEquals(1051, cloud.size)
        val local = listOf(cloud.first(), SongModel("0", "b", "本机甲"), SongModel("1", "local", "本机乙"))
        val list = LikeList(sortedLikes(cloud, local, LikeSort.NEWEST))
        assertEquals(1053, list.total)
        assertEquals(50, list.visible().size)
        assertEquals("1050", list.visible().first().id)
        assertEquals("1001", list.visible().last().id)
        assertEquals("local:1", list.visible(1100).last().songKey)
        assertEquals(1053, list.all.distinctBy { it.songKey }.size)
        assertEquals("0", sortedLikes(cloud, local, LikeSort.OLDEST).first().id)
        assertEquals(cloud, sortedLikes(cloud, local, LikeSort.PLATFORM).take(1051))
        val queue = QueueController()
        queue.setQueue(list.visible())
        queue.appendPage(list.all.drop(49))
        assertEquals(list.all, queue.allTracks)
    }

    @Test
    fun textTimesAndMissingValues() {
        val instant = 1700000000000L
        listOf(1700000000, instant, "1700000000", "1700000000000", "2023-11-14T22:13:20Z",
            "2023-11-15T06:13:20+08:00").forEach { assertEquals(instant, parseLikedTime(it)) }
        assertNull(parseLikedTime("bad"))
        val songs = listOf(SongModel("a", "s", "Ｂ", "Unknown"), SongModel("b", "s", "a", "Z"), SongModel("c", "s", "c", "Ａ"))
        assertEquals(listOf("b", "a", "c"), sortedLikes(songs, emptyList(), LikeSort.TITLE).map { it.id })
        assertEquals(listOf("c", "b", "a"), sortedLikes(songs, emptyList(), LikeSort.ARTIST).map { it.id })
    }

    @Test
    fun rejectsStallsAndPartialSnapshots() {
        assertThrows(IllegalArgumentException::class.java) {
            JSONObject("""{"nextOffset":5,"hasMore":true}""").nextCursor(5, 50, 50)
        }
        assertThrows(IllegalArgumentException::class.java) {
            runBlocking { collectLikes(listOf("a")) {
                JSONObject("""{"items":[{"id":"x","title":"x"}],"hasMore":true}""")
            } }
        }
        val data = runBlocking { collectLikes(listOf("a", "b")) {
            JSONObject("""{"items":[],"sources":["b"],"failedSources":["a"],"total":0}""")
        } }
        assertEquals(setOf("b"), data.keys)
    }

    @Test
    fun detailReaderRetainsOnlyRelevantMusicEvidenceAndFallbacks() {
        val playlist = PlaylistItemModel(
            "p", name = "旧时光", copywriter = "复古", music = DetailMusicInfo(listOf("卡带"), "随身听"),
        )
        val target = DetailTarget("a", "p", playlist.name, DetailKind.PLAYLIST, playlist = playlist)
        val payload = JSONObject("""{
            "meta":{"tags":["磁带",{"name":"爵士"}],"year":1986,"alias":["旧日"]},
            "items":[{"id":"1","title":"Side A","genre":"disco","data":{"tags":["synthwave"]},
                "album":{"id":"x","name":"Archive","releaseDate":"1982-12-31","style":"pop"},
                "ignored":"metal horror"}]
        }""")
        val page = parseDetailPage(payload, target, 0, legacy = true)
        assertEquals(listOf("磁带", "爵士", "卡带"), page.music.tags)
        assertEquals(listOf("旧日"), page.aliases)
        assertEquals("随身听", page.music.subtitle)
        assertEquals("复古", page.description)
        assertEquals("1986", page.publishDate)
        assertEquals(listOf("disco", "synthwave", "pop"), page.music.trackTags)
        assertEquals(1982, page.music.releaseYears.single())
        assertEquals(2023, JSONObject().put("publishTime", 1700000000000L).musicYear())
        assertEquals(1985, JSONObject().put("publishTime", 473385600000L).musicYear())
        assertEquals(1985, JSONObject().put("publishTime", 473385600L).musicYear())
        assertEquals(1985, JSONObject().put("releaseDate", "19850401").musicYear())
        assertNull(JSONObject().put("id", "1984").musicYear())
    }

    @Test
    fun firstArtistPagePreservesIndependentGenreProvenance() {
        val target = DetailTarget("a", "artist", "Demo", DetailKind.ARTIST_SONGS)
        val artist = JSONObject().put("genre", "glitch").put("mood", "noise").put("tags", "chiptune")
        val songs = JSONArray()
        repeat(6) { index ->
            val song = JSONObject().put("id", maxOf(1, index).toString()).put("title", "song")
                .put("album", JSONObject().put("genre", "metal"))
            if (index < 3) song.put("style", "glitch")
            songs.put(song)
        }
        val page = parseDetailPage(JSONObject().put("artist", artist).put("items", songs), target, 0, true)
        assertEquals(listOf("glitch"), page.music.genres)
        assertEquals(5, page.music.trackGenres.size)
        assertEquals(2, page.music.trackGenres.values.count { "glitch" in it })
        assertTrue(page.music.trackGenres.values.none { "metal" in it })
        assertNull(page.cover)
    }

    @Test
    fun independentDetailRoutesAndLegacySlices() {
        val target = DetailTarget("a", "012x", "同名", DetailKind.ARTIST_SONGS)
        val row = JSONObject("""{"id":"t","title":"歌","popularity":0,"album":{"id":"ab","name":"专辑"},
            "artists":[{"id":"one","name":"甲"},{"id":2,"name":"乙"}]}""")
        val root = JSONObject("""{"id":"012x","sourceId":"a","nextOffset":17,"total":62,"hasMore":true,
            "meta":{"artist":{"avatarUrl":"//img.test/{size}","avatarReferer":"r","bio":"简介"}}}""")
            .put("items", JSONArray().put(row))
        val page = parseDetailPage(root, target, 0)
        assertEquals(17, page.next)
        assertEquals("简介", page.description)
        assertEquals("https://img.test/800", page.cover)
        assertEquals("r", page.referer)
        assertEquals("ab", page.songs.single().albumId)
        assertEquals(listOf("one", "2"), page.songs.single().artists.map { it.id })
        assertEquals(0, page.songs.single().popularity)
        assertNull(parsePluginSong(row.put("popularity", 101), "a").popularity)
        assertFalse(target.copy(id = "").valid)
        assertThrows(IllegalArgumentException::class.java) { parseDetailPage(root, target.copy(source = "b"), 0) }
        val albums = JSONObject().put("albums", JSONArray().apply {
            repeat(31) { put(JSONObject().put("id", it).put("name", "同名")) }
        })
        val albumTarget = target.copy(kind = DetailKind.ARTIST_ALBUMS)
        assertEquals(30, parseDetailPage(albums, albumTarget, 0, true).next)
        assertEquals("30", parseDetailPage(albums, albumTarget, 30, true).albums.single().id)
    }

    @Test
    fun sixtyOneCommentsAdvanceByRawRowsAndRespectExplicitOffset() {
        fun page(offset: Int, count: Int) = JSONObject().put("total", 61).put("items", JSONArray().apply {
            repeat(count) { i -> put(JSONObject().put("id", if (i == 1) offset else offset + i).put("content", "x")) }
        })
        fun parseCommentPage(data: JSONObject, offset: Int) =
            parseCommentPage(data, CommentQuery("hot", offset, false), "mock")
        val first = parseCommentPage(page(0, 25), 0)
        assertEquals(24, first.items.size)
        val second = parseCommentPage(page(25, 25), first.next!!)
        val last = parseCommentPage(page(50, 11), second.next!!)
        assertEquals("60", last.items.last().id)
        assertNull(last.next)
        assertEquals(13, parseCommentPage(page(0, 15).put("nextOffset", 13), 0).next)
    }

    @Test
    fun explicitAcknowledgementAndAccountChanges() {
        val reply = JSONObject("""{"supported":true,"ok":true,"liked":false}""")
        assertEquals(CloudWrite.SAVED, cloudReceipt(200, reply, false))
        assertEquals(CloudWrite.REJECTED, cloudReceipt(200, reply, true))
        assertEquals(CloudWrite.CHANGED, cloudReceipt(409, reply, false))
        assertEquals(CloudWrite.OFFLINE, cloudReceipt(502, reply, false))
        assertEquals(CloudWrite.UNSUPPORTED, cloudReceipt(200, reply.put("supported", false), false))
    }

    @Test
    fun streamedBatchesAppendOnceAndKeepSourceScope() {
        fun batch(id: String, source: String = "aggregate") = searchBatch(
            JSONObject("""{"sourceId":"$id","songs":[{"id":1,"title":"同名"}]}"""), source)
        val first = batch("b")
        val merged = first.append(batch("a")).append(first)
        assertEquals(listOf("b:1", "a:1"), merged.songs.map { it.songKey })
        assertTrue(batch("b", "a").songs.isEmpty())
    }
}
