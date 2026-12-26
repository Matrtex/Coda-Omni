// 用相同布局、亮度和合成时间轴采集一分钟帧时间、超预算帧、进程 CPU 与内存，需显式传入 pacing 参数。
package dev.codaomni.android

import android.os.Debug
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.os.SystemClock
import android.util.Log
import android.view.FrameMetrics
import android.view.Window
import androidx.activity.ComponentActivity
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.test.core.app.ActivityScenario
import androidx.activity.compose.setContent
import androidx.test.platform.app.InstrumentationRegistry
import dev.codaomni.android.ui.components.TrackItemRow
import dev.codaomni.android.ui.nowplaying.NowPlayingLyricsPanel
import dev.codaomni.shared.LyricLineModel
import dev.codaomni.shared.LyricParser
import dev.codaomni.shared.LyricWordModel
import dev.codaomni.shared.SongModel
import kotlinx.coroutines.delay
import org.junit.Assume.assumeTrue
import org.junit.Test

class VisualPacingTest {

    @Test
    fun capture() {
        val mode = InstrumentationRegistry.getArguments().getString("pacing")
        assumeTrue(mode in listOf("idle", "scroll", "words", "lrc", "background"))
        val frames = mutableListOf<Long>()
        val scenario = ActivityScenario.launch(ComponentActivity::class.java)
        val listener = Window.OnFrameMetricsAvailableListener { _, metric, _ ->
            frames.add(metric.getMetric(FrameMetrics.TOTAL_DURATION))
        }
        val lines = List(60) { index ->
            val start = index * 2000L
            val words = if (mode == "words") List(8) {
                LyricWordModel("字", start + it * 250, start + (it + 1) * 250)
            } else emptyList()
            LyricLineModel(start, start + 2000, "字".repeat(8), words)
        }
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        lateinit var activity: ComponentActivity
        scenario.onActivity { activity = it }
        instrumentation.runOnMainSync { activity.setContent {
            if (mode == "words" || mode == "lrc") {
                var position by remember { mutableLongStateOf(0L) }
                LaunchedEffect(mode) {
                    val start = SystemClock.elapsedRealtime()
                    while (true) {
                        position = SystemClock.elapsedRealtime() - start
                        delay(if (mode == "words") 50L else 200L)
                    }
                }
                NowPlayingLyricsPanel(lines, dev.codaomni.shared.LyricStatus.READY,
                    LyricParser.findCursor(lines, position, 0), true, 0, position, {}, {})
            } else {
                val list = rememberLazyListState()
                LazyColumn(state = list) {
                    items(1000) { i ->
                        TrackItemRow(SongModel("$i", title = "测试曲目 $i"), false, false, false, {})
                    }
                }
                if (mode == "scroll") LaunchedEffect(list) {
                    while (true) {
                        withFrameNanos { }
                        list.scrollBy(24f)
                    }
                }
            }
        } }
        instrumentation.runOnMainSync {
            activity.window.decorView.keepScreenOn = true
            if (mode == "background") activity.moveTaskToBack(true)
        }
        SystemClock.sleep(3500)
        instrumentation.runOnMainSync {
            activity.window.addOnFrameMetricsAvailableListener(listener, Handler(Looper.getMainLooper()))
        }
        val cpu = Process.getElapsedCpuTime()
        val start = SystemClock.elapsedRealtime()
        SystemClock.sleep(60_000)
        val elapsed = SystemClock.elapsedRealtime() - start
        val spent = Process.getElapsedCpuTime() - cpu
        val pss = Debug.getPss()
        instrumentation.runOnMainSync {
            activity.window.removeOnFrameMetricsAvailableListener(listener)
            val hz = activity.window.decorView.display.refreshRate
            val slow = frames.count { it > 1e9 / hz }
            val p95 = frames.sorted().getOrNull((frames.size * 0.95).toInt())?.div(1e6)
            Log.i("CodaPacing", "$mode hz=$hz ms=$elapsed frames=${frames.size} slow=$slow p95=$p95 cpuMs=$spent pssKB=$pss")
        }
        instrumentation.runOnMainSync { activity.finish() }
        scenario.close()
    }
}
