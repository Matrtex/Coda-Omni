// 回归跨设备统一版本化歌单 JSON 往返、cloud+大整数标识、URL/递归清洗、16 MiB 边界与坏文件拒绝。
package dev.codaomni.shared

import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class LocalPlaylistsTest {
    private val a = SongModel("1", "a", "同名", "甲", "专辑", albumId = "al", extraJson = """{"tag":"music"}""", kind = "song")
    private val b = SongModel("1", "b", "同名", "乙", kind = "song")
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
        val uri = SongModel("l", "local", "本地", localUri = "content://media/audio/1", kind = "local")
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
        // 统一 v1 导出必须始终输出字符串 id，不回写数字 id
        val exported = PlaylistJson.encodeSingle(merged.single(), 1735344000000L)
        val songsArr = JSONObject(exported).getJSONArray("playlists").getJSONObject(0).getJSONArray("songs")
        assertTrue(songsArr.getJSONObject(1).get("id") is String)
    }

    @Test
    fun cloudAndBigIntSurviveRoundTripAndPrivateRestart() {
        val lists = PlaylistJson.decode(readFixture("v1-cloud-bigint-edge.json"))
        assertEquals(1, lists.size)
        val songs = lists[0].songs
        assertEquals(3, songs.size)
        assertEquals("9007199254740993", songs[0].id)
        assertEquals("song", songs[0].normalizedKind)
        assertEquals("9007199254740993", songs[1].id)
        assertEquals("cloud", songs[1].normalizedKind)
        assertEquals("18446744073709551615", songs[2].id)
        assertEquals(
            listOf("source-alpha:9007199254740993", "cloud:source-alpha:9007199254740993", "source-beta:18446744073709551615"),
            songs.map { it.songKey },
        )

        val persisted = PlaylistJson.encode(lists, privateFile = true)
        val reloaded = PlaylistJson.decode(persisted, privateFile = true)
        assertEquals(3, reloaded[0].songs.size)
        assertEquals("cloud", reloaded[0].songs[1].normalizedKind)
        assertEquals("18446744073709551615", reloaded[0].songs[2].id)

        val exported = PlaylistJson.encodeSingle(reloaded[0], 1735345000000L)
        val redecoded = PlaylistJson.decode(exported)
        assertEquals(songs.map { it.songKey }, redecoded[0].songs.map { it.songKey })
    }

    @Test
    fun legacyBigIntAndRecursiveLeakSanitization() {
        val lists = PlaylistJson.decode(readFixture("legacy-bigint-and-leaks.json"))
        assertEquals(1, lists.size)
        assertEquals("9007199254740993", lists[0].songs[0].id)
        assertEquals("18446744073709551615", lists[0].songs[1].id)
        assertEquals("https://example.invalid/covers/clean.jpg?param=300y300", lists[0].songs[1].coverUrl)

        val exported = PlaylistJson.encodeAll(lists, 1735348000000L)
        listOf(
            "user:pass@", "X-Amz-Signature", "vkey=", "Users", "/Users/alice", "/storage/emulated",
            "eyJhbGciOiJIUzI1NiJ9", "/api/proxy/", "sig=deadbeef", "stream.flac", "emptyAfterStrip",
        ).forEach { forbidden ->
            assertFalse("导出不应包含泄漏字段或值: $forbidden", exported.contains(forbidden))
        }
        assertTrue(exported.contains("param=300y300"))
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
    fun malformedFileAnd16MiBBoundary() {
        val cases = JSONObject(readFixture("invalid-cases.json")).getJSONArray("cases")
        for (i in 0 until cases.length()) {
            val name = cases.getJSONObject(i).getString("name")
            val raw = cases.getJSONObject(i).getString("raw")
            assertThrows("应拒绝坏文件: $name", Exception::class.java) { PlaylistJson.decode(raw) }
        }
        val deep = "[".repeat(70) + "]".repeat(70)
        assertThrows(Exception::class.java) { PlaylistJson.decode(deep) }

        val prefix = """{"schema":"coda-omni.playlist-exchange","schemaVersion":1,"kind":"playlist","exportedAt":1,"playlists":[{"id":"p","title":"big","description":""""
        val suffix = """","songs":[]}]}"""
        val exactPad = PlaylistJson.MAX_BYTES - prefix.toByteArray(Charsets.UTF_8).size - suffix.toByteArray(Charsets.UTF_8).size
        val exactPayload = prefix + "a".repeat(exactPad) + suffix
        assertEquals(PlaylistJson.MAX_BYTES, exactPayload.toByteArray(Charsets.UTF_8).size)
        assertEquals(1, PlaylistJson.decode(exactPayload).size)
        assertThrows(Exception::class.java) { PlaylistJson.decode(prefix + "a".repeat(exactPad + 1) + suffix) }
    }

    @Test
    fun customCoverImageRoundTripPrivateRestartAndTotalBudget() {
        val custom = PlaylistJson.decode(readFixture("v1-custom-cover.json"))
        assertEquals(1, custom.size)
        val cov = requireNotNull(custom[0].coverImage)
        assertEquals("image/png", cov.mimeType)
        assertEquals(64, cov.width)
        assertEquals(64, cov.height)

        val persisted = PlaylistJson.encode(custom, privateFile = true)
        assertEquals(cov, PlaylistJson.decode(persisted, privateFile = true).single().coverImage)

        val exported = PlaylistJson.encodeSingle(custom.single(), 1735349600000L)
        assertEquals(cov, PlaylistJson.decode(exported).single().coverImage)

        // 超过 4 MiB 总封面预算拒绝导出与解码（使用真实可完整解码的 ~110 KiB 合法无元数据 PNG）
        val validBigPng = buildCleanPng(192, 192)
        assertTrue(validBigPng.size > 100 * 1024 && validBigPng.size <= PlaylistCoverValidator.MAX_BYTES)
        val bigCover = PlaylistCoverImage("image/png", 192, 192, java.util.Base64.getEncoder().encodeToString(validBigPng))
        val many = (0 until 40).map { LocalPlaylist("预算-$it", emptyList(), id = "ov-$it", coverImage = bigCover) }
        assertThrows(Exception::class.java) { PlaylistJson.encodeAll(many, 1L) }
    }

    private fun buildCleanPng(width: Int, height: Int): ByteArray {
        fun writeBE32(s: java.io.ByteArrayOutputStream, v: Int) {
            s.write((v ushr 24) and 0xFF)
            s.write((v ushr 16) and 0xFF)
            s.write((v ushr 8) and 0xFF)
            s.write(v and 0xFF)
        }
        fun writeChunk(s: java.io.ByteArrayOutputStream, type: String, data: ByteArray) {
            val tb = type.toByteArray(Charsets.US_ASCII)
            val crc = java.util.zip.CRC32().apply { update(tb); update(data) }.value.toInt()
            writeBE32(s, data.size)
            s.write(tb)
            s.write(data)
            writeBE32(s, crc)
        }
        val raw = ByteArray((width * 3 + 1) * height)
        var pos = 0
        for (y in 0 until height) {
            raw[pos++] = 0
            for (x in 0 until width) {
                raw[pos++] = ((x * 255) / width).toByte()
                raw[pos++] = ((y * 255) / height).toByte()
                raw[pos++] = (((x + y) * 127) / (width + height)).toByte()
            }
        }
        val z = java.io.ByteArrayOutputStream()
        z.write(0x78)
        z.write(0x01)
        var off = 0
        while (off < raw.size) {
            val take = minOf(65535, raw.size - off)
            z.write(if (off + take == raw.size) 1 else 0)
            z.write(take and 0xFF)
            z.write((take ushr 8) and 0xFF)
            val nlen = take.inv() and 0xFFFF
            z.write(nlen and 0xFF)
            z.write((nlen ushr 8) and 0xFF)
            z.write(raw, off, take)
            off += take
        }
        var a = 1
        var b = 0
        for (byte in raw) { a = (a + (byte.toInt() and 0xFF)) % 65521; b = (b + a) % 65521 }
        writeBE32(z, (b shl 16) or a)
        val ihdr = java.io.ByteArrayOutputStream().apply {
            writeBE32(this, width)
            writeBE32(this, height)
            write(byteArrayOf(8, 2, 0, 0, 0))
        }.toByteArray()
        return java.io.ByteArrayOutputStream().apply {
            write(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
            writeChunk(this, "IHDR", ihdr)
            writeChunk(this, "IDAT", z.toByteArray())
            writeChunk(this, "IEND", ByteArray(0))
        }.toByteArray()
    }

    @Test
    fun failClosedWhenDecoderReturnsNullOrCorruptPixelBatchPreservesLibrary() {
        val existing = PlaylistJson.decode(readFixture("v1-single-mixed.json"))
        // 构造结构有效但纯 JVM ImageIO.read 返回 null 的 WebP 封面，以及混入坏像素熵流 JPEG 的整批导入
        val invalid = JSONObject(readFixture("invalid-cases.json")).getJSONArray("cases")
        val targetCases = setOf(
            "cover-image-jpeg-corrupt-entropy",
            "cover-image-webp-corrupt-bitstream",
            "cover-image-png-with-iccp-metadata",
            "cover-image-jpeg-with-app2-icc-metadata",
        )
        var verified = 0
        for (i in 0 until invalid.length()) {
            val item = invalid.getJSONObject(i)
            val name = item.getString("name")
            if (name !in targetCases) continue
            val failed = runCatching { PlaylistJson.decode(item.getString("raw")) }.isFailure
            assertTrue("应 fail-closed 拒绝并保留原库: $name", failed)
            verified++
        }
        assertEquals(targetCases.size, verified)
        // 验证纯 JVM ImageIO.read 返回 null 时即使结构完全合法的 WebP 也不回退接受
        val validWebpHeaderPayload = ByteArray(40)
        // RIFF(32)WEBP VP8 (20) + 10B VP8 keyframe hdr (16x16) + 10B zeros
        "RIFF".toByteArray().copyInto(validWebpHeaderPayload, 0)
        validWebpHeaderPayload[4] = 32
        "WEBP".toByteArray().copyInto(validWebpHeaderPayload, 8)
        "VP8 ".toByteArray().copyInto(validWebpHeaderPayload, 12)
        validWebpHeaderPayload[16] = 20
        validWebpHeaderPayload[20] = 0x70; validWebpHeaderPayload[21] = 0x01; validWebpHeaderPayload[22] = 0x00
        validWebpHeaderPayload[23] = 0x9D.toByte(); validWebpHeaderPayload[24] = 0x01; validWebpHeaderPayload[25] = 0x2A
        validWebpHeaderPayload[26] = 16; validWebpHeaderPayload[28] = 16
        val webpCover = PlaylistCoverImage(
            mimeType = "image/webp",
            width = 16,
            height = 16,
            dataBase64 = java.util.Base64.getEncoder().encodeToString(validWebpHeaderPayload),
        )
        assertTrue(runCatching { PlaylistCoverValidator.validate(webpCover) }.isFailure)
        assertEquals(1, existing.size)
        assertEquals("pl-mixed-001", existing.first().id)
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
