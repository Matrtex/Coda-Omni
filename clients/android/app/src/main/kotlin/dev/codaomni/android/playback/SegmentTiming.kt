// 仅显式启用计时的本地验收包记录单次分段请求的相对耗时，播放头估计不等于声学实测。
package dev.codaomni.android.playback

import android.content.Context
import dev.codaomni.android.BuildConfig
import android.os.SystemClock
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.audio.AudioSink
import java.util.concurrent.atomic.AtomicInteger

@OptIn(UnstableApi::class)
internal object SegmentTiming {
    private const val TAG = "CodaTiming"
    private val stage = AtomicInteger()
    val enabled = BuildConfig.SEGMENT_TIMING
    @Volatile private var origin = 0L

    fun begin() {
        if (!enabled) return
        origin = SystemClock.elapsedRealtimeNanos()
        stage.set(1)
        Log.i(TAG, "request_us=0")
    }

    private fun mark(index: Int, event: String, offsetMs: Long = 0) {
        if (!enabled || !stage.compareAndSet(index, index + 1)) return
        val us = (SystemClock.elapsedRealtimeNanos() - origin) / 1000 + offsetMs * 1000
        Log.i(TAG, event + "_us=" + us)
    }

    fun part() = mark(1, "part")
    fun decoded() = mark(2, "decoded")

    fun observe(player: ExoPlayer) {
        if (!enabled) return
        player.addAnalyticsListener(object : AnalyticsListener {
            override fun onAudioPositionAdvancing(eventTime: AnalyticsListener.EventTime, playoutStartSystemTimeMs: Long) {
                mark(3, "playhead_estimate", playoutStartSystemTimeMs - System.currentTimeMillis())
            }
        })
    }
}

@OptIn(UnstableApi::class)
internal fun segmentedRenderers(
    context: Context,
    activeManifest: ActiveManifestHolder,
    sessions: SegmentedSessionRegistry,
): DefaultRenderersFactory {
    return object : DefaultRenderersFactory(context) {
        override fun buildAudioSink(
            context: Context,
            enableFloatOutput: Boolean,
            enableAudioTrackPlaybackParams: Boolean,
        ): AudioSink? {
            val sink = super.buildAudioSink(context, enableFloatOutput, enableAudioTrackPlaybackParams) ?: return null
            return SegmentedAudioSink(sink, activeManifest, sessions)
        }
    }
}
