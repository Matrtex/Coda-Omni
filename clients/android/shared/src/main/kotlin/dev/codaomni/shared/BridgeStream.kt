// 逐行读取 Bridge 的搜索和推荐流，旧版接口缺失时由调用方回退。
package dev.codaomni.shared

import java.net.HttpURLConnection
import java.net.URL
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import org.json.JSONObject

internal suspend fun BridgeApiClient.readStream(
    path: String,
    body: JSONObject? = null,
    receive: suspend (JSONObject) -> Unit,
): Boolean = coroutineScope {
    val connection = URL("$baseUrl$path").openConnection() as HttpURLConnection
    // readLine 是阻塞调用，切词时从独立协程关闭连接。
    val closer = launch(Dispatchers.IO, start = CoroutineStart.UNDISPATCHED) {
        try {
            awaitCancellation()
        } finally {
            connection.disconnect()
        }
    }
    try {
        connection.connectTimeout = 4_000
        connection.readTimeout = 12_000
        connection.instanceFollowRedirects = false
        connection.setRequestProperty("Accept", "application/x-ndjson")
        if (body != null) {
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json; charset=utf-8")
            connection.outputStream.use { it.write(body.toString().toByteArray()) }
        }
        if (connection.responseCode in listOf(404, 405, 501)) return@coroutineScope false
        check(connection.responseCode in 200..299)
        connection.inputStream.bufferedReader(Charsets.UTF_8).use { reader ->
            while (true) {
                currentCoroutineContext().ensureActive()
                val line = reader.readLine() ?: break
                currentCoroutineContext().ensureActive()
                if (line.isBlank()) continue
                val row = runCatching { JSONObject(line) }.getOrNull() ?: continue
                receive(row)
            }
        }
        true
    } finally {
        closer.cancel()
    }
}
