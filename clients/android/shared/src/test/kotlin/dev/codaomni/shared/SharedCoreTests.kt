// Android 与 Wear OS 共享核心单元测试：覆盖逐字歌词、队列、纯插件零内置、QuickJS .codaplugin 沙盒全链路、Hub 下载卸载与 HTTP 联调。

package dev.codaomni.shared

import org.json.JSONObject

import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.atomic.AtomicReference
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream
import kotlin.concurrent.thread

class SharedCoreTests {
    @Test
    fun testFormatDurationAndQuality() {
        assertEquals("0:00", MusicFormatters.formatDuration(0L))
        assertEquals("3:15", MusicFormatters.formatDuration(195_000L))
        assertEquals("1:01:01", MusicFormatters.formatDuration(3_661_000L))
        assertEquals("无损 · 999 kbps", MusicFormatters.formatQualityLabel("lossless", 999_000.0))
        assertEquals("Hi-Res", MusicFormatters.formatQualityLabel("hires"))
        assertEquals("exhigh", MusicFormatters.normalizeQuality("high"))
        assertEquals("lossless", MusicFormatters.normalizeQuality(null))
        assertEquals("jymaster", MusicFormatters.normalizeQuality("JYMASTER"))
        assertTrue(TrackQualitiesModel(sourceId = "undeclared").menuQualities.isEmpty())
    }

    @Test
    fun testFormatCommentCountCompact() {
        assertEquals("", MusicFormatters.formatCommentCountCompact(-5L))
        assertEquals("", MusicFormatters.formatCommentCountCompact(0L))
        assertEquals("520", MusicFormatters.formatCommentCountCompact(520L))
        assertEquals("999+", MusicFormatters.formatCommentCountCompact(1_000L))
        assertEquals("2.2万", MusicFormatters.formatCommentCountCompact(22_000L))
        assertEquals("10万+", MusicFormatters.formatCommentCountCompact(100_000L))
    }

    @Test
    fun testLrcYrcTtmlAndCursor() {
        val raw = """
            [00:00.00]作词：测试作词
            [00:05.00]第一句歌词
            [00:10.50]第二句歌词
            [00:16.00]第三句歌词
        """.trimIndent()
        val trans = "[00:05.10]Line One\n[00:10.45]Line Two"
        val parsed = LyricParser.parseLrc(raw, trans, filterMetadata = true)
        assertEquals(3, parsed.size)
        assertEquals("第一句歌词", parsed[0].text)
        assertEquals("Line One", parsed[0].translation)
        assertEquals(1, LyricParser.findActiveIndex(parsed, 11_000L))

        val yrc = "[1000,2000](1000,500,0)晴(1500,500,0)天"
        val yrcLines = LyricParser.parseAutoDetect(yrc)
        assertEquals(2, yrcLines[0].words.size)
        assertEquals(1, LyricParser.findCursor(yrcLines, 1600L).wordIndex)

        val ttml = """
            <tt><body><div>
            <p begin="00:02.000" end="00:05.000" ttm:agent="v2">
              <span begin="00:02.000" end="00:03.000">星</span><span begin="00:03.000" end="00:05.000">空</span>
              <span ttm:role="x-translation">Starry Sky</span>
              <span ttm:role="x-roman">hoshizora</span>
            </p>
            </div></body></tt>
        """.trimIndent()
        val ttmlLines = LyricParser.parseAutoDetect(ttml)
        assertEquals("星空", ttmlLines[0].text)
        assertEquals("Starry Sky", ttmlLines[0].translation)
        assertTrue(ttmlLines[0].isSecondaryAgent)

        // 纯 LRC 长间奏智能演唱时长限幅 + 严格原唱跨源评分过滤翻唱
        val longGap = listOf(LyricLineModel(startMs = 10_000L, endMs = 30_000L, text = "短暂一句"))
        assertTrue(LyricParser.findCursor(longGap, 12_500L).wordProgress >= 0.95f)
        val target = SongModel(id = "q1", sourceId = "qqmusic", title = "晴天", artistText = "周杰伦", durationMs = 269_000L)
        assertNull(scoreCrossMatchCandidate(target, "bilibili", SongModel(id = "b1", sourceId = "bilibili", title = "周杰伦 晴天 女声版", artistText = "某UP", durationMs = 268_000L)))
        assertNull(scoreCrossMatchCandidate(target, "netease", SongModel(id = "n2", sourceId = "netease", title = "晴天", artistText = "某翻唱歌手", durationMs = 269_000L)))
        assertTrue((scoreCrossMatchCandidate(target, "netease", SongModel(id = "n1", sourceId = "netease", title = "晴天", artistText = "周杰伦", durationMs = 269_000L)) ?: 0) >= 240)
        assertTrue(isSuspiciouslyShortAudioBytes(181_521L, 247_000L))
        assertTrue(isSuspiciouslyShortAudioBytes(480_000L, 247_000L))
        assertFalse(isSuspiciouslyShortAudioBytes(4_257_925L, 247_000L))
    }

    @Test
    fun testQueueControllerAndListeningReport() {
        val queue = QueueController()
        val songs = listOf(
            SongModel(id = "1", title = "Song A", artistText = "歌手甲"),
            SongModel(id = "2", title = "Song B", artistText = "歌手乙"),
            SongModel(id = "3", title = "Song C", artistText = "歌手甲"),
        )
        queue.setQueue(songs, 0)
        assertEquals("1", queue.currentSong?.id)
        queue.loopMode = LoopMode.REPEAT_ONE
        assertEquals("1", queue.moveNext(manual = false)?.id)
        assertEquals("2", queue.moveNext(manual = true)?.id)
        queue.loopMode = LoopMode.SEQUENCE
        assertEquals("3", queue.moveNext(manual = true)?.id)
        assertNull(queue.moveNext(manual = true))
        queue.loopMode = LoopMode.REPEAT_ALL
        assertEquals("1", queue.moveNext(manual = true)?.id)
        assertTrue(queue.moveItem(0, 2))
        assertEquals(2, queue.currentIndex)
        queue.clear()
        assertNull(queue.currentSong)

        val report = ListeningReportModel.build(
            listOf(
                ListeningRecordModel(songs[0], 1_700_000_000_000L, 120_000L),
                ListeningRecordModel(songs[2], 1_700_000_100_000L, 180_000L),
            ),
        )
        assertEquals(2, report.totalPlays)
        assertEquals(5L, report.totalMinutes)
        assertEquals("歌手甲", report.topArtist)
    }

    @Test
    fun testPurePluginQuickJsSandboxAndHubDownload() = runBlocking {
        // 1. 零内置商业平台合规校验
        val storage = MemoryDirectStorage()
        val engine = LocalPluginEngine(storage)
        assertEquals(0, engine.listPlatformAccounts().size)
        val qrMatrix = PureQrEncoder.encode("https://example.invalid/login?token=0123456789abcdef")
        assertNotNull(qrMatrix)
        assertTrue(qrMatrix!!.size >= 29)
        assertTrue(PluginZipInstaller.compareSemver("0.2.0", "0.1.1") > 0)

        // 2. 构建真实 .codaplugin ZIP 并经由本地 HTTP Hub 服务端按需下载、校验 SHA-256、在 QuickJS 沙盒运行并卸载
        val mockZip = buildMockPluginZip()
        val mockSha = DirectHttp.sha256Hex(mockZip)
        val hubSocket = ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"))
        val hubPort = hubSocket.localPort
        val hubThread = thread(isDaemon = true) {
            while (!hubSocket.isClosed) {
                val sock = runCatching { hubSocket.accept() }.getOrNull() ?: break
                sock.use { conn ->
                    val parsed = readHttpRequest(conn.getInputStream()) ?: return@use
                    val path = parsed.second
                    if (path == "/catalog.json") {
                        val body = """{"name":"测试插件中心","plugins":[{"id":"demo-hub","name":"演示云音乐","shortName":"演示","version":"1.0.0","description":"QuickJS 沙盒插件","brandColor":"#FA2D48","glyph":"D","url":"/packages/demo-hub.codaplugin","sha256":"$mockSha"}]}"""
                        writeHttpResponse(conn, "application/json; charset=utf-8", body.toByteArray(Charsets.UTF_8))
                    } else if (path == "/packages/demo-hub.codaplugin") {
                        writeHttpResponse(conn, "application/zip", mockZip)
                    } else {
                        writeHttpResponse(conn, "application/json", "{}".toByteArray(Charsets.UTF_8))
                    }
                }
            }
        }

        try {
            val client = BridgeApiClient(initialBaseUrl = "", storage = storage)
            assertEquals(0, client.fetchAuthSummary().size)

            val catalog = client.setBootstrapConfig("http://127.0.0.1:$hubPort")
            assertTrue(catalog.configured)
            assertEquals("测试插件中心", catalog.catalogName)
            assertEquals(1, catalog.items.size)
            assertEquals(false, catalog.items[0].installed)

            val installedCount = client.connectBootstrapPlatforms(listOf("demo-hub"))
            assertEquals(1, installedCount)

            val platforms = client.fetchAuthSummary()
            assertEquals(1, platforms.size)
            assertEquals("demo-hub", platforms[0].sourceId)
            assertTrue(platforms[0].supportsQr && platforms[0].supportsWebLogin && platforms[0].hasLibrary)
            assertNull(platforms[0].webLoginAuthorizeUrl)
            assertNull(PluginWebAuthorization.open(client, platforms[0]))
            assertNotNull(platforms[0].iconUrl)

            val rec = client.fetchRecommendBundle()
            assertEquals(1, rec.tracks.size)
            assertEquals("QuickJS沙盒曲目", rec.tracks[0].title)
            // 验证 QuickJS 内部成功调用宿主的 MD5 + AES-128-ECB 原语
            assertEquals("5d41402abc4b2a76b9719d911017c592", rec.tracks[0].albumName)

            val search = client.aggregateSearchSongs("测试")
            assertEquals(1, search.size)

            val qr = client.createQrLogin("demo-hub")
            assertNotNull(qr)
            assertEquals("demo-qr-key", qr!!.key)

            val nick = client.cookieLogin("demo-hub", "demo_token=ok")
            assertEquals("沙盒听友", nick)

            val userPls = client.fetchSourcePlaylists("demo-hub")
            assertEquals(1, userPls.size)
            assertEquals("创建的歌单", userPls[0].groupName)

            assertTrue(client.uninstallPlugin("demo-hub"))
            assertEquals(0, client.fetchAuthSummary().size)
        } finally {
            hubSocket.close()
            hubThread.join(1000)
        }
    }

    @Test
    fun testBridgeApiClientEndToEndWithSocketServer() = runBlocking {
        val serverSocket = ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"))
        val syncedJson = AtomicReference("{\"snapshot\":null}")
        val lastCommentReq = AtomicReference("")
        val heart = AtomicReference("")
        val loginReply = AtomicReference("""{"ok":false,"loggedIn":true}""")
        val authUrl = AtomicReference("https://auth.example.invalid/authorize")
        val worker = thread(isDaemon = true) {
            while (!serverSocket.isClosed) {
                val sock = runCatching { serverSocket.accept() }.getOrNull() ?: break
                sock.use { conn ->
                    val parsed = readHttpRequest(conn.getInputStream()) ?: return@use
                    val (method, path, reqBody) = parsed
                    val respJson = when {
                        path == "/api/health" -> "{\"ok\":true,\"pluginOnlyMode\":true}"
                        path == "/api/auth/summary" ->
                            """{"platforms":[{"source":{"id":"demo-a","pluginId":"demo-plugin"},"auth":{"supported":true,"hasLibrary":true,"supportsSetLiked":true,"loggedIn":true,"webLoginAuthorizeUrl":"${authUrl.get()}"}}]}"""
                        path == "/api/sources/demo-a/auth/cookie" && method == "POST" -> loginReply.get()
                        path == "/api/recommend" -> "{\"tracks\":[{\"id\":\"r1\",\"sourceId\":\"demo-a\",\"title\":\"推荐曲\",\"artists\":[{\"name\":\"测试歌手\"}]}],\"playlists\":[{\"id\":\"pl1\",\"sourceId\":\"demo-a\",\"sourceName\":\"演示平台\",\"name\":\"每日推荐歌单\",\"coverUrl\":\"http://example.com/pl.jpg\",\"trackCount\":30,\"isPersonalized\":true}],\"albums\":[{\"id\":\"al1\",\"sourceId\":\"demo-a\",\"name\":\"示例专辑\",\"artistName\":\"测试歌手\",\"coverUrl\":\"http://example.com/al.jpg\",\"publishDate\":\"2026-01-01\",\"trackCount\":10}]}"
                        path == "/api/sources/demo-a/library" -> "{\"playlists\":[{\"id\":\"u1\",\"sourceId\":\"demo-a\",\"sourceName\":\"演示平台\",\"name\":\"我的红心歌单\",\"trackCount\":42,\"isCloud\":true}]}"
                        path == "/api/sources/demo-a/liked-songs" ->
                            """{"items":[{"id":"v","title":"单源"}],"hasMore":false}"""
                        path == "/api/favorites/liked-songs" ->
                            """{"items":[{"id":"v","sourceId":"demo-a","title":"聚合"}],"failedSources":["b"],"hasMore":false}"""
                        path == "/api/library/like" && method == "POST" -> {
                            heart.set(reqBody)
                            """{"ok":true,"supported":true,"liked":true}"""
                        }
                        path == "/api/aggregate/search/stream" ->
                            """{"sourceId":"b","songs":[{"id":"1","title":"先到"}]}""" + "\n" +
                                """{"sourceId":"a","songs":[{"id":"1","title":"后到"}]}"""
                        path == "/api/detail/page" && reqBody.contains("artist_songs") ->
                            """{"items":[{"id":"one","title":"首首"}],"nextOffset":37,"hasMore":true,"total":71}"""
                        path == "/api/detail" -> "{\"detail\":{\"tracks\":[{\"id\":\"d1\",\"sourceId\":\"demo-a\",\"title\":\"歌单首曲\",\"artists\":[{\"name\":\"测试歌手\"}]}]}}"
                        path == "/api/lyrics/resolve" ->
                            """{"lyrics":{"main":"[00:01]行词","qrc":{"text":"[1000,500]桥(1000,500)"},"trans":"[00:01]译"}}"""
                        path == "/api/tracks/demo-a/r1/comments" && method == "POST" -> {
                            val body = JSONObject(reqBody)
                            """{"ok":true,"comment":{"id":"${body.getString("replyToCommentId")}","content":"${body.getString("content")}"}}"""
                        }
                        path == "/api/comments" -> {
                            lastCommentReq.set(reqBody)
                            if (JSONObject(reqBody).optBoolean("countOnly")) {
                                """{"total":61,"supported":true,"matchedSourceId":"demo-b","items":[]}"""
                            } else
                            "{\"total\":22000,\"items\":[{\"id\":\"c1\",\"content\":\"评论不错\",\"likedCount\":12,\"user\":{\"nickname\":\"评委\",\"avatarUrl\":\"http://example.com/a.jpg\"}}]}"
                        }
                        path == "/api/sync" && method == "PUT" -> {
                            syncedJson.set(reqBody)
                            "{\"ok\":true}"
                        }
                        path == "/api/sync" && method == "GET" -> syncedJson.get()
                        else -> "{}"
                    }
                    writeHttpResponse(conn, "application/json; charset=utf-8", respJson.toByteArray(Charsets.UTF_8))
                }
            }
        }

        try {
            val client = BridgeApiClient("http://127.0.0.1:${serverSocket.localPort}")
            assertTrue(client.checkHealth())
            val platform = client.fetchAuthSummary().single()
            assertTrue(platform.supportsWebLogin)
            assertEquals(authUrl.get(), platform.webLoginAuthorizeUrl)
            assertNull(client.cookieLogin("demo-a", "test"))
            loginReply.set("""{"ok":true,"loggedIn":false}""")
            assertNull(client.cookieLogin("demo-a", "test"))
            loginReply.set("""{"ok":true,"loggedIn":true,"profile":{"nickname":"远端听友"}}""")
            val auth = requireNotNull(PluginWebAuthorization.open(client, platform))
            assertEquals("远端听友", client.cookieLogin("demo-a", "test", auth))
            authUrl.set("https://other.example.invalid/authorize")
            assertNull(client.cookieLogin("demo-a", "test", auth))
            val rec = client.fetchRecommend()
            assertEquals("推荐曲", rec.firstOrNull()?.title)
            val bundle = client.fetchRecommendBundle("demo-a")
            assertEquals(1, bundle.tracks.size)
            assertEquals("https://example.com/pl.jpg", bundle.playlists.firstOrNull()?.coverUrl)
            val userPlaylists = client.fetchSourcePlaylists("demo-a")
            assertEquals(42, userPlaylists.firstOrNull()?.trackCount)
            assertEquals("单源", client.fetchAccountLibrary("demo-a")?.likedSongs?.single()?.title)
            client.withLibraryLoader(listOf(platform, platform.copy(sourceId = "b"))) { load ->
                assertEquals("聚合", load("demo-a")?.likedSongs?.single()?.title)
                assertNull(load("b")?.likedSongs)
            }
            assertEquals(CloudWrite.SAVED, client.setCloudLiked(platform, rec.single(), true))
            val write = org.json.JSONObject(heart.get())
            assertTrue(write.getBoolean("liked"))
            assertEquals("demo-a", write.getJSONObject("song").getString("sourceId"))
            val batches = mutableListOf<Int>()
            val streamed = client.aggregateSearchBundleStreaming("同名") { batches.add(it.songs.size) }
            assertEquals(listOf(1, 2), batches)
            assertEquals(listOf("b:1", "a:1"), streamed.songs.map { it.songKey })
            val artist = DetailTarget("demo-a", "id-A", "歌手", DetailKind.ARTIST_SONGS)
            assertEquals(37, DetailReader(client, artist).read(0).next)
            val detailTracks = client.fetchPlaylistDetail("demo-a", "pl1", "每日推荐歌单")
            assertEquals("歌单首曲", detailTracks.firstOrNull()?.title)
            val resolvedLyrics = client.loadLyricPayload(rec[0]).parse().single()
            assertEquals("桥", resolvedLyrics.words.single().text)
            assertEquals("译", resolvedLyrics.translation)
            val count = client.fetchCommentPage(rec[0].copy(extraJson = """{"key":7}"""), countOnly = true)
            val countRequest = JSONObject(lastCommentReq.get())
            assertTrue(countRequest.getBoolean("countOnly"))
            assertEquals(1, countRequest.getInt("limit"))
            assertEquals(7, countRequest.getJSONObject("song").getJSONObject("data").getInt("key"))
            assertEquals("demo-b", count.matchedSourceId)
            assertEquals(61L, count.total)
            client.fetchCommentPage(rec[0], "latest", offset = 50)
            assertEquals(50, JSONObject(lastCommentReq.get()).getInt("offset"))
            val (latestCmts, totalCmts) = client.fetchCommentsWithTotal(rec[0], "latest")
            assertEquals(22_000L, totalCmts)
            assertEquals("https://example.com/a.jpg", latestCmts.firstOrNull()?.avatarUrl)
            assertTrue(lastCommentReq.get().contains("\"sort\":\"latest\""))
            assertEquals("回复", client.postComment(rec[0], " 回复 ", "r1").content)
            assertTrue(client.pushSyncSnapshot(rec))
            assertEquals("推荐曲", client.pullSyncLikedSongs().firstOrNull()?.title)
            client.baseUrl = ""
            assertNull(client.cookieLogin("demo-a", "test", auth))
            assertNull(PluginWebAuthorization.open(client, platform))
        } finally {
            serverSocket.close()
            worker.join(1000)
        }
    }

    @Test
    fun testGroupUserPlaylistsByPlatform() {
        val raw = listOf(
            PlaylistItemModel(id = "b2", sourceId = "demo-b", sourceName = "演示乙", shortName = "乙", sourceOrder = 20, name = "乙收藏", groupName = "收藏的歌单", isSubscribed = true),
            PlaylistItemModel(id = "a2", sourceId = "demo-a", sourceName = "演示甲", shortName = "甲", sourceOrder = 10, name = "甲收藏", groupName = "收藏的歌单", isSubscribed = true),
            PlaylistItemModel(id = "a1", sourceId = "demo-a", sourceName = "演示甲", shortName = "甲", sourceOrder = 10, name = "我喜欢的音乐", groupName = "创建的歌单", isSubscribed = false),
            PlaylistItemModel(id = "b1", sourceId = "demo-b", sourceName = "演示乙", shortName = "乙", sourceOrder = 20, name = "乙自建", groupName = "创建的歌单", isSubscribed = false),
        )
        val sections = groupUserPlaylistsByPlatform(raw)
        assertEquals(4, sections.size)
        assertEquals("demo-a", sections[0].sourceId)
        assertEquals("创建的歌单", sections[0].groupName)
        assertEquals("demo-a", sections[1].sourceId)
        assertEquals("收藏的歌单", sections[1].groupName)
        assertEquals("demo-b", sections[2].sourceId)
        assertEquals("乙 · 创建", sections[2].chipLabel(multiPlatform = true))
        assertEquals("创建的歌单", sections[2].chipLabel(multiPlatform = false))
    }

    @Test
    fun testRealPluginContractAndCommunityDiscovery() = runBlocking {
        // 1. 验证 jsDelivr <-> GitHub Raw 双通道推导与 codaomni:// 深链解析
        val jsd = "https://cdn.jsdelivr.net/gh/demo-org/demo-pack@main/dist/packages/sample.codaplugin"
        val raw = "https://raw.githubusercontent.com/demo-org/demo-pack/main/dist/packages/sample.codaplugin"
        assertEquals(raw, CommunityPluginDiscovery.deriveFallbackDownloadUrl(jsd))
        assertEquals(jsd, CommunityPluginDiscovery.deriveFallbackDownloadUrl(raw))
        assertEquals(
            "https://example.invalid/catalog.json",
            CommunityPluginDiscovery.normalizeHubOrDeepLink("codaomni://hub?url=https%3A%2F%2Fexample.invalid%2F"),
        )

        // 2. 验证真实 .codaplugin 全套能力契约（含真实异步 coda.net.fetch HTTP 调用、recommendations@1 / searchSongs / getAudioSource / coda.comments@1 / catalog@1 / credentials.cookie）
        val mockApiServer = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val mockPort = mockApiServer.localPort
        val mockThread = thread(isDaemon = true) {
            runCatching {
                mockApiServer.accept().use { conn ->
                    readHttpRequest(conn.getInputStream())
                    writeHttpResponse(
                        conn,
                        "application/json",
                        """{"title":"异步网络推荐曲"}""".toByteArray(Charsets.UTF_8),
                    )
                }
            }
        }
        val storage = MemoryDirectStorage()
        assertEquals(false, CommunityPluginDiscovery.isDisclaimerAccepted(storage))
        CommunityPluginDiscovery.setDisclaimerAccepted(storage, true)
        assertTrue(CommunityPluginDiscovery.isDisclaimerAccepted(storage))

        val manifest = """{"coda":1,"id":"real-contract","name":{"zh-Hans":"标准契约平台"},"version":"1.2.0","main":"main.js","brandColor":"#E60026","order":10,"sources":[{"id":"real-contract","shortName":{"zh-Hans":"契约"},"mark":{"glyph":"R","image":"assets/icon.png","palette":["#E60026"]}}]}"""
        val mainJs = """
            module.exports = {
              activate: function (coda) {
                var savedCookie = '';
                coda.sources.register({
                  id: 'real-contract',
                  capabilities: {
                    'recommendations@1': {
                      getRecommendations: async function () {
                        var resp = await coda.net.fetch('http://127.0.0.1:$mockPort/rec');
                        var data = await resp.json();
                        return { songs: [{ id: 's100', title: data.title || 'fallback', artists: ['歌手甲'], durationMs: 210000 }], playlists: [], albums: [] };
                      }
                    },
                    'search@1': {
                      searchSongs: async function (kw, lim, off) {
                        return { items: [{ id: 's200', title: kw + '#' + lim + ':' + off, artists: ['歌手乙'], durationMs: 200000 }] };
                      }
                    },
                    'playback.audio@1': {
                      getAudioSource: async function (song, q) {
                        return { url: 'https://cdn.example.invalid/' + song.id + '.' + q + '.flac', quality: q, bitrate: 999000, isTrial: false };
                      }
                    },
                    'lyrics@1': {
                      getLyrics: async function () {
                        return { lrc: '[00:01]行词', yrc: '[1000,500](1000,500,0)字', tlyric: { text: '[00:01]译' } };
                      }
                    },
                    'coda.comments@1': {
                      getComments: async function (song, sort, off, lim) {
                        return { total: lim === 1 ? 61 : 12800, items: [{ id: String(off), content: sort + ':' + song.id + ':' + lim, likedCount: 88, user: { nickname: '听友丙' } }] };
                      }
                    },
                    'catalog@1': {
                      getPlaylistDetail: async function (entity) {
                        return { tracks: [{ id: 'p1', title: '歌单曲:' + entity.id, artists: ['歌手丁'], durationMs: 180000 }] };
                      }
                    },
                    'library@1': {
                      getLikedSongsPage: function (off, lim) {
                        return { items: [{ id: 's' + off, title: '曲目' }], nextOffset: off + 9, hasMore: off === 0 };
                      },
                      setLiked: function (song, liked) { return { ok: true, liked: liked }; }
                    },
                    'auth@1': {
                      webLoginAuthorizeUrl: 'https://auth.example.invalid/grant',
                      validate: function (creds) {
                        if (creds.cookie === 'error') throw new Error('校验失败');
                        if (creds.cookie === 'empty') return null;
                        if (creds.cookie === 'object') return { valid: true };
                        return creds.cookie === 'confirmed' || creds.cookie === 'restore-error' || creds.cookie === 'restore-denied';
                      },
                      createQr: async function (ch) { return { key: 'qr-' + (ch || 'default'), url: 'https://example.invalid/qr' }; },
                      checkLogin: async function (key) {
                        return { status: 'confirmed', nickname: '扫码听友', credentials: { cookie: 'SID=' + key } };
                      },
                      restoreSession: function (creds) {
                        if (creds.cookie === 'restore-denied') return { ok: false };
                        if (creds.cookie === 'restore-error') throw new Error('无法恢复会话');
                        savedCookie = (creds && creds.cookie) || '';
                      },
                      getProfile: async function (creds) {
                        var ck = (creds && creds.cookie) || savedCookie;
                        return ck ? { id: 'u9', nickname: '用户:' + ck } : null;
                      }
                    }
                  }
                });
              }
            };
        """.trimIndent()
        val zipOut = ByteArrayOutputStream()
        ZipOutputStream(zipOut).use { zos ->
            zos.putNextEntry(ZipEntry("plugin.json")); zos.write(manifest.toByteArray(Charsets.UTF_8)); zos.closeEntry()
            zos.putNextEntry(ZipEntry("main.js")); zos.write(mainJs.toByteArray(Charsets.UTF_8)); zos.closeEntry()
            zos.putNextEntry(ZipEntry("assets/icon.png")); zos.write(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47)); zos.closeEntry()
        }

        val engine = LocalPluginEngine(storage)
        val rec = engine.installPluginZipBytes(zipOut.toByteArray())
        assertEquals("契约", rec.shortName)
        assertEquals("R", rec.glyph)
        assertNotNull(rec.iconUrl)

        val bundle = engine.fetchRecommendBundle()
        mockApiServer.close()
        mockThread.join(1_000)
        assertEquals("异步网络推荐曲", bundle.tracks.firstOrNull()?.title)

        val found = engine.searchSongs("青花瓷", "real-contract")
        assertEquals("青花瓷#20:0", found.firstOrNull()?.title)

        val audio = engine.resolveAudio(found[0], "lossless")
        assertNotNull(audio)
        assertEquals("https://cdn.example.invalid/s200.lossless.flac", audio!!.url)

        val directLyrics = engine.loadLyricPayload(found[0]).parse().single()
        assertEquals("字", directLyrics.words.single().text)
        assertEquals("译", directLyrics.translation)
        val directCount = engine.commentPage(found[0], CommentQuery("hot", 0, true), false, null)
        assertEquals(61L, directCount.total)
        assertTrue(directCount.items.isEmpty())
        val directMore = engine.commentPage(found[0], CommentQuery("latest", 25, false), false, null)
        assertEquals("25", directMore.items.single().id)
        assertEquals("latest:s200:25", directMore.items.single().content)
        val (cmts, total) = engine.fetchCommentsWithTotal(found[0], "latest")
        assertEquals(12_800L, total)
        assertTrue(cmts.first().content.startsWith("latest:s200:"))

        val plSongs = engine.fetchPlaylistDetail("real-contract", "pl-99")
        assertEquals("歌单曲:pl-99", plSongs.firstOrNull()?.title)

        val account = engine.listPlatformAccounts().single()
        assertTrue(account.supportsWebLogin)
        assertNull(account.webLoginUrl)
        assertEquals("https://auth.example.invalid/grant", account.webLoginAuthorizeUrl)
        for (value in listOf("wrong", "error", "empty", "object", "restore-error", "restore-denied")) {
            assertNull(engine.cookieLogin(rec.sourceId, value, account))
            assertFalse(engine.listPlatformAccounts().single().loggedIn)
        }
        assertNull(engine.cookieLogin(rec.sourceId, "confirmed", account.copy(localPluginSha256 = "changed")))
        assertNull(engine.cookieLogin(rec.sourceId, "confirmed", account.copy(webLoginAuthorizeUrl = "https://other.invalid")))
        assertEquals("用户:confirmed", engine.cookieLogin(rec.sourceId, "confirmed", account))
        assertTrue(engine.listPlatformAccounts().single().loggedIn)
        assertNull(engine.cookieLogin(rec.sourceId, "error", account))
        assertEquals("用户:confirmed", engine.listPlatformAccounts().single().nickname)

        val loggedIn = engine.listPlatformAccounts().single()
        assertTrue(loggedIn.supportsSetLiked)
        assertEquals(listOf("s0", "s9"), engine.fetchAccountLibrary(rec.sourceId)?.likedSongs?.map { it.id })
        val direct = BridgeApiClient(storage = storage)
        assertEquals(CloudWrite.SAVED, direct.setCloudLiked(loggedIn, found[0], false))
        val playlist = DetailTarget(rec.sourceId, "pl-99", "喜欢旅行", DetailKind.PLAYLIST)
        assertEquals("歌单曲:pl-99", DetailReader(direct, playlist).read(0).songs.single().title)

        val qr = engine.createQrLogin("real-contract", "wx")
        assertEquals("qr-wx", qr?.key)
        val poll = engine.pollQrLogin("real-contract", "qr-wx")
        assertEquals("confirmed", poll?.status)
        assertEquals("用户:SID=qr-wx", poll?.nickname)
        assertTrue(engine.uninstallPlugin(rec.id))
        assertNull(engine.cookieLogin(rec.sourceId, "confirmed", account))
    }

    @Test
    fun directLoginRejectsIncompleteCapability() = runBlocking {
        for (method in listOf("restoreSession: function () {},", "validate: function () { return true; },")) {
            val engine = LocalPluginEngine(MemoryDirectStorage())
            val source = engine.installPluginZipBytes(
                buildMockPluginZip("webLoginAuthorizeUrl: 'https://login.example.invalid/grant', $method"),
            )
            val platform = engine.listPlatformAccounts().single()
            assertNull(engine.cookieLogin(source.sourceId, "test", platform))
            assertFalse(engine.listPlatformAccounts().single().loggedIn)
            assertTrue(engine.uninstallPlugin(source.id))
        }
    }

    private fun buildMockPluginZip(extraAuth: String = ""): ByteArray {
        val manifest = """{"id":"demo-hub","name":{"zh-Hans":"演示云音乐"},"shortName":"演示","version":"1.0.0","entry":"main.js","icon":"assets/icon.png","brandColor":"#FA2D48","glyph":"D","order":10,"sources":[{"id":"demo-hub","name":"演示云音乐","shortName":"演示"}]}"""
        val mainJs = """
            exports.activate = function (coda) {
              var md5Val = coda.crypto.md5('hello', 'hex');
              var enc = coda.crypto.aes.encrypt('test1234', '0123456789abcdef', { mode: 'ecb', output: 'hex' });
              if (!enc || enc.length < 16) throw new Error('AES failed');
              coda.sources.register({
                id: 'demo-hub',
                capabilities: {
                  'explore@1': {
                    getRecommend: async function () {
                      return { tracks: [{ id: 't1', sourceId: 'demo-hub', title: 'QuickJS沙盒曲目', artists: ['测试歌手'], albumName: md5Val, durationMs: 210000 }], playlists: [], albums: [] };
                    },
                    getHotKeywords: async function () { return ['测试热词']; }
                  },
                  'search@1': {
                    search: async function (q) {
                      return { items: [{ id: 's1', sourceId: 'demo-hub', title: '搜索:' + q.keyword, artists: ['测试歌手'], durationMs: 180000 }] };
                    }
                  },
                  'auth@1': {
                    webLoginUrl: 'https://example.invalid/login',
                    webLoginTitle: '官方网页登录',
                    $extraAuth
                    createQr: async function () { return { key: 'demo-qr-key', url: 'https://example.invalid/qr/1', prompt: '请扫码' }; },
                    checkLogin: async function () { return { status: 'waiting' }; },
                    credentialLogin: async function (p) { return { credential: p.cookie, profile: { nickname: '沙盒听友' } }; },
                    getProfile: async function () { return { nickname: '沙盒听友' }; }
                  },
                  'library@1': {
                    getUserLibrary: async function () {
                      return { playlists: [{ id: 'p1', name: '我的沙盒歌单', groupName: '创建的歌单', isSubscribed: false, trackCount: 5 }], likedSongs: [] };
                    }
                  }
                }
              });
            };
        """.trimIndent()
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { zos ->
            zos.putNextEntry(ZipEntry("plugin.json"))
            zos.write(manifest.toByteArray(Charsets.UTF_8))
            zos.closeEntry()
            zos.putNextEntry(ZipEntry("main.js"))
            zos.write(mainJs.toByteArray(Charsets.UTF_8))
            zos.closeEntry()
            zos.putNextEntry(ZipEntry("assets/icon.png"))
            zos.write(byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
            zos.closeEntry()
        }
        return out.toByteArray()
    }

}
