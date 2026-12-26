// 验证音频授权、账号退出隔离、实际档位以及部分响应的缓存边界。
package dev.codaomni.android.playback

import dev.codaomni.shared.ResolvedAudioModel
import dev.codaomni.shared.SongModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayedAudioTest {
    private val song = SongModel("one", "source", "music")
    private val audio = ResolvedAudioModel(
        "https://example.invalid/play?signature=secret", "无损", mapOf("Cookie" to "secret"),
        qualityId = "lossless", cacheAllowed = true, cacheAccountScope = "session-1",
    )

    @Test
    fun onlyAuthorizedNonPreviewWithActualQualityCanHit() {
        for (bad in listOf(
            audio.copy(cacheAllowed = false), audio.copy(isTrial = true), audio.copy(unavailable = true),
            audio.copy(qualityId = ""), audio.copy(cacheAccountScope = ""), audio.copy(url = "content://music"),
        )) assertNull(audioKey("direct", "a", song, bad))
        assertNull(audioKey("direct", "a", song.copy(previewUrl = audio.url), audio))
    }

    @Test
    fun namespaceIsIndependentOfCredentialsButNotAccountOrQuality() {
        val key = checkNotNull(audioKey("direct", "a", song, audio))
        assertEquals(key, audioKey("direct", "a", song, audio.copy(headers = emptyMap(), url = "https://example.invalid/renew")))
        assertFalse(key.contains("secret"))
        assertNotEquals(key, audioKey("direct", "a", song.copy(sourceId = "other"), audio))
        assertNotEquals(key, audioKey("direct", "a", song.copy(id = "two"), audio))
        assertNotEquals(key, audioKey("bridge", "a", song, audio))
        assertNotEquals(key, audioKey("direct", "b", song, audio))
        assertNotEquals(key, audioKey("direct", "a", song, audio.copy(cacheAccountScope = "session-2")))
        assertNotEquals(key, audioKey("direct", "a", song, audio.copy(qualityId = "standard")))
    }

    @Test
    fun unknownLengthRangesAndNoStoreAreRejected() {
        val headers = mapOf("content-length" to listOf("450"))
        assertTrue(completeResponse(450, headers))
        assertFalse(completeResponse(449, headers))
        assertFalse(completeResponse(-1, emptyMap()))
        assertFalse(completeResponse(450, headers + ("Content-Range" to listOf("bytes 0-449/1000"))))
        assertFalse(completeResponse(450, headers + ("cache-control" to listOf("private, no-store"))))
        assertFalse(completeResponse(450, headers + ("Content-Type" to listOf("application/x-mpegURL"))))
    }
}
