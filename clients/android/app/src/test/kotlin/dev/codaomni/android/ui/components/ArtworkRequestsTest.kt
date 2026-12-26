// 验证封面请求合并、消费者独立取消、尺寸与访问隔离，以及空 APP1 修复。
package dev.codaomni.android.ui.components

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import java.io.ByteArrayOutputStream

class ArtworkRequestsTest {
    @Test
    fun tenConsumersShareOneTransferEvenIfFirstLeaves() = runBlocking {
        var loads = 0
        val release = CompletableDeferred<Unit>()
        val requests = SharedRequests<Int>(this)
        val tasks = List(10) {
            async(start = CoroutineStart.UNDISPATCHED) {
                requests.await("cover") {
                    loads++
                    release.await()
                    42
                }
            }
        }
        tasks.first().cancel()
        release.complete(Unit)
        assertEquals(List(9) { 42 }, tasks.drop(1).awaitAll())
        assertEquals(1, loads)
        assertEquals(43, requests.await("cover") { 43 })
    }

    @Test
    fun targetAndRefererArePartOfIdentity() {
        assertNotEquals(artworkKey("u", "a", 160), artworkKey("u", "b", 160))
        assertNotEquals(artworkKey("u", "a", 160), artworkKey("u", "a", 512))
        assertEquals(16, sampleSize(4096, 3072, 160))
        assertEquals(4, sampleSize(3072, 4096, 1024))
        assertEquals(1, sampleSize(48, 60, 96))
    }

    @Test
    fun emptyExifIsDroppedButNonemptySegmentsAndScanStayIntact() {
        val header = byteArrayOf(-1, -40, -1, -32, 0, 4, 1, 2)
        val empty = byteArrayOf(-1, -31, 0, 2)
        val tail = byteArrayOf(-1, -31, 0, 3, 99, -1, -38) + empty + byteArrayOf(-1, -39)
        fun clean(bytes: ByteArray) = ByteArrayOutputStream().also { stripEmptyApp1(bytes.inputStream(), it) }.toByteArray()
        assertArrayEquals(header + tail, clean(header + empty + empty + tail))
        assertArrayEquals(tail, clean(tail))
    }
}
