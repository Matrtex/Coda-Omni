// 播放解析与音质目录按账号、插件代次隔离，完整地址仅在本机内存短期复用。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import java.util.concurrent.TimeUnit

internal class PlaybackCache(private val now: () -> Long = { TimeUnit.NANOSECONDS.toMillis(System.nanoTime()) }) {
    private data class Entry<T>(val value: T, val until: Long)
    private data class AudioKey(val song: String, val requested: String, val automatic: Boolean)
    private val streams = linkedMapOf<AudioKey, Entry<ResolvedAudioModel>>()
    private val catalogs = linkedMapOf<String, Entry<TrackQualitiesModel>>()
    val generation = MutableStateFlow(0L)

    @Synchronized
    fun invalidate() {
        streams.clear()
        catalogs.clear()
        generation.value++
    }

    fun check(version: Long) {
        if (generation.value != version) throw CancellationException("账号或插件已变更")
    }

    @Synchronized
    fun catalog(song: SongModel) = catalogs[song.songKey]?.takeIf { it.until > now() }?.value

    @Synchronized
    fun saveCatalog(version: Long, song: SongModel, value: TrackQualitiesModel) {
        check(version)
        if (!value.sourceId.equals(song.sourceId, true)) return
        catalogs[song.songKey] = Entry(value, now() + 30_000)
        if (catalogs.size > 64) catalogs.remove(catalogs.keys.first())
    }

    @Synchronized
    fun stream(song: SongModel, preferred: String, automatic: Boolean) =
        streams[AudioKey(song.songKey, preferred, automatic)]?.takeIf { it.until > now() }?.value

    @Synchronized
    fun saveStream(version: Long, song: SongModel, preferred: String, automatic: Boolean, audio: ResolvedAudioModel) {
        check(version)
        if (audio.isTrial || audio.unavailable || audio.url.isBlank() || audio.url.endsWith("/index.m3u8")) return
        streams[AudioKey(song.songKey, preferred, automatic)] = Entry(audio, now() + 180_000)
        if (streams.size > 64) streams.remove(streams.keys.first())
    }

    @Synchronized
    fun discard(song: SongModel) {
        streams.keys.removeAll { it.song == song.songKey }
    }
}
