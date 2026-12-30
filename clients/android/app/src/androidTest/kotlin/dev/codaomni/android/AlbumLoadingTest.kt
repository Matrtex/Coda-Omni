// 用本地 QuickJS 合成专辑测量冷启、重复进入、慢页切换与失败重试。
package dev.codaomni.android

import android.graphics.Bitmap
import android.os.SystemClock
import android.util.Log
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.playback.PlaybackCoordinator
import dev.codaomni.android.ui.components.LocalMotion
import dev.codaomni.android.ui.screens.DetailHost
import dev.codaomni.shared.*
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class AlbumLoadingTest {
    @get:Rule val rule = createComposeRule()

    @Test
    fun firstRowsSurviveReentryCancellationAndRetry() {
        val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
        val plugin = dir.resolve("album-fixture-" + System.nanoTime()).apply { mkdirs() }
        val storage = MemoryDirectStorage(plugin)
        plugin.resolve("plugin.json").writeText("""{"sources":[{"id":"fixture"}]}""")
        plugin.resolve("main.js").writeText("""
            module.exports.activate = coda => {
              const calls = {};
              coda.sources.register({id: 'fixture', capabilities: {'catalog@1': {
                async getAlbumTracksPage(album) {
                  const id = album.id;
                  const call = calls[id] = (calls[id] || 0) + 1;
                  if (id === 'retry' && call === 1) throw Error('fixture failure');
                  await new Promise(resolve => setTimeout(resolve, id === 'slow' ? 2200 : 300));
                  const items = Array.from({length:10}, (_, i) => ({
                    id:id + '-' + i, title:id + ' sample ' + i, sourceId:'fixture'
                  }));
                  return {items, total:10, hasMore:false, meta:{company:'call-' + call}};
                }
              }}});
            };
        """.trimIndent())
        storage.putString("coda_local_plugins_index_v1", JSONArray().put(
            JSONObject().put("id", "fixture").put("dirPath", plugin.absolutePath).put("name", "合成数据"),
        ).toString())
        val nav = DetailNavigation().apply { bridge = BridgeApiClient(storage = storage) }
        rule.setContent {
            val scope = rememberCoroutineScope()
            nav.scope = scope
            nav.playback = remember { PlaybackCoordinator(nav.bridge, scope) }
            CompositionLocalProvider(LocalMotion provides true) {
                WindowContent(emptyList()) { DetailHost(nav, false, Modifier.fillMaxSize()) }
            }
        }
        fun open(id: String): Long {
            val start = SystemClock.elapsedRealtime()
            rule.runOnUiThread {
                Log.i("AlbumProbe", "open $id")
                nav.album(AlbumItemModel(id, "fixture", "观察样本 $id", "合成乐团", trackCount = 10))
            }
            return start
        }
        fun ready(id: String, start: Long, capture: String) {
            rule.waitUntil(10000) { rule.onAllNodesWithText("$id sample 0").fetchSemanticsNodes().isNotEmpty() }
            rule.onNodeWithText("$id sample 0").assertIsDisplayed()
            val rows = nav.stack.last().rows
            Log.i("AlbumProbe", "visible $id " + (SystemClock.elapsedRealtime() - start) + " " + rows.meta?.company)
            assertEquals(10, rows.songs.size)
            assertTrue(rows.songs.all { it.id.startsWith("$id-") })
            if (InstrumentationRegistry.getArguments().getString("capture") == "true") {
                dir.resolve("rows-$capture.png").outputStream().use {
                    rule.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 95, it)
                }
            }
        }
        ready("a", open("a"), "cold")
        rule.runOnIdle { nav.back() }
        rule.waitForIdle()
        ready("a", open("a"), "warm")
        assertEquals("call-1", nav.stack.last().rows.meta?.company)
        open("slow")
        rule.waitForIdle()
        SystemClock.sleep(150)
        val slow = nav.stack.last().rows
        rule.runOnIdle { nav.back() }
        ready("b", open("b"), "switch")
        assertTrue(slow.songs.isEmpty())
        rule.onNodeWithText("slow sample 0").assertDoesNotExist()
        rule.runOnIdle { nav.back() }
        rule.onNodeWithText("a sample 0").assertIsDisplayed()
        val start = open("retry")
        rule.waitUntil(5000) { nav.stack.last().rows.error }
        rule.onNodeWithText("暂未获取到该专辑曲目列表，点按重试").performClick()
        ready("retry", start, "retry")
        assertEquals("call-2", nav.stack.last().rows.meta?.company)
        rule.runOnIdle { nav.clear() }
        rule.waitForIdle()
        ready("a", open("a"), "reset")
        assertEquals("call-2", nav.stack.last().rows.meta?.company)
    }
}
