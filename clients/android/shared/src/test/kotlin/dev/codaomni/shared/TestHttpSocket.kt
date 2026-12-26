// 用本地套接字模拟 Bridge 和插件 HTTP 交互。
package dev.codaomni.shared

import java.io.ByteArrayOutputStream
import java.io.InputStream

internal fun writeHttpResponse(conn: java.net.Socket, contentType: String, bodyBytes: ByteArray) {
    val header = "HTTP/1.1 200 OK\r\nContent-Type: $contentType\r\nContent-Length: ${bodyBytes.size}\r\nConnection: close\r\n\r\n"
    conn.getOutputStream().apply {
        write(header.toByteArray(Charsets.UTF_8))
        write(bodyBytes)
        flush()
    }
}

internal fun readHttpRequest(input: InputStream): Triple<String, String, String>? {
    val headerBuf = ByteArrayOutputStream()
    var state = 0
    while (true) {
        val b = input.read()
        if (b == -1) return null
        headerBuf.write(b)
        state = when {
            state == 0 && b == '\r'.code -> 1
            state == 1 && b == '\n'.code -> 2
            state == 2 && b == '\r'.code -> 3
            state == 3 && b == '\n'.code -> 4
            b == '\r'.code -> 1
            else -> 0
        }
        if (state == 4) break
    }
    val headerLines = headerBuf.toByteArray().toString(Charsets.UTF_8).split("\r\n")
    val reqParts = headerLines.firstOrNull()?.split(" ") ?: return null
    val method = reqParts.getOrNull(0) ?: "GET"
    val path = (reqParts.getOrNull(1) ?: "/").substringBefore('?')
    val contentLength = headerLines
        .firstOrNull { it.startsWith("Content-Length:", ignoreCase = true) }
        ?.substringAfter(':')
        ?.trim()
        ?.toIntOrNull()
        ?: 0
    if (contentLength <= 0) return Triple(method, path, "")
    val bodyBytes = ByteArray(contentLength)
    var offset = 0
    while (offset < contentLength) {
        val n = input.read(bodyBytes, offset, contentLength - offset)
        if (n <= 0) break
        offset += n
    }
    return Triple(method, path, String(bodyBytes, 0, offset, Charsets.UTF_8))
}
