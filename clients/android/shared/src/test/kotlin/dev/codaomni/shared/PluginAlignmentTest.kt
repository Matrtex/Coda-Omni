// 双源沙盒、临时扫码会话、洛雪脚本与重启持久化回归；所有账号和媒体地址均为测试数据。
package dev.codaomni.shared

import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

internal fun dualPackage(): ByteArray {
    val manifest = """{"id":"duo","version":"1.0.0","sources":[
        {"id":"alpha","name":"甲","profile":{"qualities":["hires","standard"]}},
        {"id":"beta","name":"乙","profile":{"qualities":["lossless","standard"]}}]}"""
    val code = """
        module.exports.activate = function(coda) {
          for (const id of ['alpha', 'beta']) {
            let session = '';
            const song = {id: 7, title: id, artists: 'test'};
            const capabilities = {
              'search@1': {async searchSongs(kw) {
                if (kw === 'slow') await new Promise(done => setTimeout(done, 250));
                return {items: [song]};
              }},
              'auth@1': {
                createQr(channel) {return {key: channel, imageBase64: 'data:image/jpeg;base64,/9j/'};},
                async checkLogin(key) {
                  session = 'uncommitted';
                  if (key === 'late') await new Promise(done => setTimeout(done, 250));
                  return {status: 'confirmed', credentials: {cookie: key === 'empty' ? null : key}};
                },
                restoreSession({cookie}) {
                  if (cookie === 'throw') throw Error('restore failed');
                  if (cookie === 'false') return false;
                  if (cookie === 'deny') return {ok: false};
                  session = cookie;
                  coda.storage.set('owner', cookie);
                },
                getProfile() {return {nickname: session};},
                logout() {session = ''; coda.storage.remove('owner');}
              },
              'playback.audio@1': {getAudioSource(song, tier) {
                if (!session || coda.storage.get('owner') !== session) return {unavailable:true};
                return {url:'https://example.invalid/' + id + '/' + session + '/' + song.id, quality: tier};
              }},
              'catalog@1': {getPlaylistDetail() {return {songs:[song]};}}
            };
            if (id === 'alpha') capabilities['coda.comments@1'] = {
              getComments() { return {items: [], total: 0}; },
              postComment({trackId, content, replyToCommentId}) {
                if (!session) throw Error('no session');
                return {id:trackId + '-' + replyToCommentId, content, user:{nickname:session}, time:1};
              }
            };
            if (id === 'alpha') capabilities['library@1'] = {
              getUserLibrary() {return {playlists:[{id:session, name:session}], likedSongs:[song]};}
            };
            coda.sources.register({id, capabilities});
          }
        };
    """.trimIndent()
    val bytes = ByteArrayOutputStream()
    ZipOutputStream(bytes).use { zip ->
        for ((name, text) in mapOf("plugin.json" to manifest, "main.js" to code)) {
            zip.putNextEntry(ZipEntry(name))
            zip.write(text.toByteArray())
            zip.closeEntry()
        }
    }
    return bytes.toByteArray()
}

class PluginAlignmentTest {
    private val storage = MemoryDirectStorage()
    private val engine = LocalPluginEngine(storage)

    private suspend fun login(source: String, key: String): QrPollModel {
        val qr = engine.createQrLogin(source, key)!!
        assertTrue(qr.imageBase64!!.startsWith("data:image/jpeg"))
        return engine.pollQrLogin(source, qr.key)!!
    }

    @Test
    fun localCommentPostingUsesOnlyTheSelectedAccount() = runBlocking {
        engine.installPluginZipBytes(dualPackage())
        val client = BridgeApiClient(storage = storage)
        val song = SongModel("song", "alpha", "标题")
        assertTrue(client.fetchCommentPage(song).canPostComment)
        assertFalse(client.fetchCommentPage(song.copy(sourceId = "beta")).canPostComment)
        assertEquals("请先登录该平台账号后再发表评论",
            runCatching { client.postComment(song, "测试") }.exceptionOrNull()?.message)
        assertEquals("confirmed", login("alpha", "one").status)
        val posted = client.postComment(song, " 中文 ", "reply")
        assertEquals("song-reply", posted.id)
        assertEquals("中文", posted.content)
        assertEquals("one", posted.nickname)
    }

    @Test
    fun isolatesSourceAccountsPlaybackAndLogout() = runBlocking {
        engine.installPluginZipBytes(dualPackage())
        assertEquals(1, engine.listPluginSummaries().size)
        assertEquals(1, engine.listInstalledPlugins().size)
        val accounts = engine.listPlatformAccounts().associateBy { it.sourceId }
        assertTrue(accounts.getValue("alpha").hasLibrary)
        assertFalse(accounts.getValue("beta").hasLibrary)
        assertEquals(setOf("alpha:7", "beta:7"), engine.searchSongs("x").map { it.songKey }.toSet())
        for ((id, owner) in listOf("alpha" to "one", "beta" to "two", "alpha" to "three")) {
            assertEquals("confirmed", login(id, owner).status)
            val song = engine.searchSongs("x", id).single()
            assertEquals(id, song.title)
            val audio = engine.resolveAudio(song)
            assertEquals("https://example.invalid/$id/$owner/7", audio?.url)
        }
        val restarted = LocalPluginEngine(storage)
        val playlist = restarted.fetchAccountLibrary("alpha")!!.playlists!!.single()
        assertEquals("three", playlist.id)
        val song = restarted.fetchPlaylistDetail("alpha", playlist.id).single()
        assertTrue(restarted.resolveAudio(song)!!.url.endsWith("alpha/three/7"))
        restarted.logout("alpha")
        assertEquals(listOf("beta"), restarted.listPlatformAccounts().filter { it.loggedIn }.map { it.sourceId })
        assertTrue(restarted.resolveAudio(restarted.searchSongs("x", "beta").single())!!.url.endsWith("beta/two/7"))
        val slow = async { restarted.searchSongs("slow") }
        delay(80)
        assertTrue(restarted.uninstallPlugin("duo"))
        assertTrue(slow.await().isEmpty())
        assertTrue(restarted.listPlatformAccounts().isEmpty())
        assertNull(storage.getString("coda_plugin_auth_beta"))
    }

    @Test
    fun rejectsMissingCredentialsRestoreFailuresOldCodesAndCancelledPolls() = runBlocking {
        engine.installPluginZipBytes(dualPackage())
        for (key in listOf("empty", "deny", "false", "throw")) {
            assertEquals("error", login("alpha", key).status)
            assertFalse(engine.listPlatformAccounts().any { it.loggedIn })
        }
        assertEquals("confirmed", login("alpha", "valid").status)
        engine.createQrLogin("alpha", "old")
        engine.createQrLogin("alpha", "late")
        assertEquals("expired", engine.pollQrLogin("alpha", "old")?.status)
        val pending = async { engine.pollQrLogin("alpha", "late") }
        delay(60)
        engine.cancelQrLogin("alpha", "late")
        assertNotEquals("confirmed", pending.await()?.status)
        assertEquals("valid", engine.fetchAccountLibrary("alpha")?.playlists?.single()?.name)
        engine.logout("alpha")
        assertFalse(LocalPluginEngine(storage).listPlatformAccounts().any { it.loggedIn })
    }

    @Test
    fun failedRestartNeverReportsAnActiveAccount() = runBlocking {
        engine.installPluginZipBytes(dualPackage())
        storage.putString("coda_plugin_auth_alpha", """{"credential":"deny"}""")
        val reboot = LocalPluginEngine(storage)
        val account = reboot.listPlatformAccounts().first { it.sourceId == "alpha" }
        assertFalse(account.loggedIn)
        assertNotNull(account.sessionError)
        assertNull(reboot.fetchAccountLibrary("alpha"))
        assertTrue(reboot.resolveAudio(SongModel("7", "alpha", "title"))!!.unavailable)
    }

    @Test
    fun persistedPriorityAndIndependentQuality() = runBlocking {
        storage.putString("pref_quality", "standard")
        engine.installPluginZipBytes(dualPackage())
        val prefs = engine.preferences
        assertEquals("", prefs.quality("alpha"))
        prefs.choose("alpha", "hires")
        prefs.choose("beta", "standard")
        prefs.move(listOf("alpha", "beta"), "beta", 0)
        engine.togglePlatform("beta", false)
        assertEquals("alpha", engine.searchSongs("x").single().sourceId)
        engine.togglePlatform("beta", true)
        val reboot = LocalPluginEngine(storage)
        assertEquals(listOf("beta", "alpha"), reboot.listPlatformAccounts().map { it.sourceId })
        assertEquals("hires", reboot.preferences.quality("alpha"))
        assertEquals("standard", reboot.preferences.quality("beta"))
        val rows = listOf("top", "middle", "base").map { QualityTierOption(it, it, "", available = it != "top") }
        val info = TrackQualitiesModel("alpha", qualities = rows)
        assertEquals(listOf("middle", "base"), info.playableTiers(""))
        assertEquals(listOf("base"), info.playableTiers("base"))
    }

    @Test
    fun streamingSearchRespectsEachSourceInOnePackage() = runBlocking {
        engine.installPluginZipBytes(dualPackage())
        engine.preferences.move(listOf("alpha", "beta"), "beta", 0)
        val results = engine.searchBundleStreaming("x") {}
        assertEquals(listOf("beta:7", "alpha:7"), results.songs.map { it.songKey })
        assertEquals(7, songToPluginJson(results.songs.first()).get("id"))
        engine.togglePlatform("beta", false)
        assertEquals(listOf("alpha:7"), engine.searchBundleStreaming("x") {}.songs.map { it.songKey })
        assertTrue(engine.searchBundleStreaming("x", "beta") {}.songs.isEmpty())
    }

    @Test
    fun directScriptLifecycleAndErrors() = runBlocking {
        val bridge = BridgeApiClient(storage = storage)
        assertTrue(bridge.importLxScript("let = ;").message.contains("语法"))
        assertTrue(bridge.importLxScript("const a = 1;").message.contains("能力"))
        assertTrue(bridge.listLxSources().isEmpty())
        val code = """
            // @version 2
            const {EVENT_NAMES, on, send} = globalThis.lx;
            on(EVENT_NAMES.request, ({source, action, info}) => {
              const timer = setTimeout(() => {}, 20000);
              clearTimeout(timer);
              return 'https://example.invalid/' + source + '/' + action + '/' + info.musicInfo.id + '/' + info.type;
            });
            send(EVENT_NAMES.inited, {sources:{alpha:{actions:['musicUrl']}}});
        """.trimIndent()
        assertTrue(bridge.importLxScript(code).ok)
        val restarted = BridgeApiClient(storage = storage)
        val record = restarted.listLxSources().single()
        assertEquals("2", record.version)
        val song = SongModel("42", "alpha", "title", "artist")
        assertEquals("https://example.invalid/alpha/musicUrl/42/flac", restarted.resolveAudioFull(song)?.url)
        restarted.changeLxSource(record.id, false)
        assertTrue(restarted.resolveAudioFull(song)!!.unavailable)
        restarted.changeLxSource(record.id, null)
        assertTrue(restarted.listLxSources().isEmpty())
        restarted.baseUrl = "http://127.0.0.1:1"
        assertTrue(restarted.importLxScript(code).message.contains("不可达"))
    }

    @Test
    fun optionalExternalScriptRegistration() = runBlocking {
        // Issue 53：Android 0.1.7 + lx-music-source/helloworld/latest.js，样本不随仓库分发。
        val path = System.getenv("CHAR_LX_SAMPLE")
        org.junit.Assume.assumeTrue(!path.isNullOrBlank())
        val code = File(path!!).readText()
        val client = BridgeApiClient()
        val result = client.importLxScript(code, "latest.js")
        assertTrue(result.message, result.ok)
        assertTrue(client.importLxScript(code).ok)
        val source = client.listLxSources().single()
        assertTrue(source.platforms.size > 1)
        println("LX v${source.version} · SHA256 ${DirectHttp.sha256Hex(code.toByteArray())}")
    }
}
