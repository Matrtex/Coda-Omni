// 封面请求按访问上下文和尺寸合并，最后一位消费者离开时取消排队解码。
package dev.codaomni.android.ui.components

import dev.codaomni.android.storage.cacheId
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.async
import java.io.InputStream
import java.io.OutputStream

internal class SharedRequests<T>(private val scope: CoroutineScope) {
    private class Flight<T>(val result: Deferred<T>, var users: Int = 0)
    private val pending = mutableMapOf<String, Flight<T>>()

    suspend fun await(key: String, work: suspend () -> T): T {
        val flight = synchronized(pending) {
            pending.getOrPut(key) {
                Flight(scope.async(start = CoroutineStart.LAZY) { work() })
            }.also { it.users++ }
        }
        return try {
            flight.result.await()
        } finally {
            synchronized(pending) {
                if (--flight.users == 0) {
                    pending.remove(key)
                    flight.result.cancel()
                }
            }
        }
    }
}

internal fun artworkKey(url: String, referer: String?, size: Int) = cacheId(url, referer.orEmpty(), size.toString())

internal fun sampleSize(width: Int, height: Int, pixels: Int): Int {
    var scale = 1
    val target = pixels.coerceIn(32, 1536)
    while (maxOf(width, height) / scale >= target * 2) scale *= 2
    return scale
}

// 只跳过 JPEG 段表中长度为 2 的空 APP1。遇到扫描数据立即结束解析，避免误改图像内容。
internal fun stripEmptyApp1(source: InputStream, target: OutputStream) {
    val input = source.buffered()
    val first = input.read()
    val second = input.read()
    if (first >= 0) target.write(first)
    if (second >= 0) target.write(second)
    if (first == 255 && second == 216) {
        while (true) {
            val prefix = input.read()
            if (prefix < 0) break
            val marker = input.read()
            check(marker >= 0)
            if (prefix != 255 || marker !in 224..239) {
                target.write(prefix)
                target.write(marker)
                break
            }
            val hi = input.read()
            val lo = input.read()
            val length = (hi shl 8) + lo
            check(lo >= 0 && length >= 2)
            if (marker == 225 && length == 2) continue
            target.write(byteArrayOf(-1, marker.toByte(), hi.toByte(), lo.toByte()))
            repeat(length - 2) {
                val byte = input.read()
                check(byte >= 0)
                target.write(byte)
            }
        }
    }
    input.copyTo(target)
}
