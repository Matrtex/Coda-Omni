// 本机诊断只接收固定枚举、数字与严格版本号，不记录原始请求、错误消息或插件内容。
package dev.codaomni.shared

enum class DiagnosticEvent {
    PLUGIN, AUTH_SUMMARY, QR_CREATE, QR_POLL, SMS, PASSWORD, COOKIE, LOGOUT, LOGIN_SUCCESS,
    SEARCH_PAGE, WALL_PAGE, COMMENTS_PAGE, RESOLVE, UNAVAILABLE, TRIAL, PLAYING,
    NETWORK_ERROR, FORMAT_ERROR, DECODER_ERROR, PLAYBACK_ERROR, REQUEST_ERROR,
}

object LocalDiagnostics {
    private val records = ArrayDeque<String>()
    private val safeVersion = Regex("""v?[0-9]{1,4}(?:\.[0-9]{1,4}){1,3}""")

    @Synchronized
    fun record(
        event: DiagnosticEvent,
        bridge: Boolean,
        started: Long = System.nanoTime(),
        cursor: Int? = null,
        version: String? = null,
        stage: PlaybackStage? = null,
        reason: PlaybackReason? = null,
        deltaFrames: Long? = null,
    ) {
        val elapsed = ((System.nanoTime() - started) / 1_000_000).coerceAtLeast(0)
        val route = if (bridge) "bridge" else "direct"
        val line = buildString {
            append("${System.currentTimeMillis()} $route $event durationMs=$elapsed")
            if (event == DiagnosticEvent.PLUGIN) append(" version=${version?.takeIf(safeVersion::matches) ?: "unknown"}")
            cursor?.takeIf { it in 0..1_000_000 }?.let { append(" cursor=$it") }
            stage?.let { append(" stage=${it.name}") }
            reason?.let { append(" reason=${it.name}") }
            deltaFrames?.let { append(" frameDelta=$it") }
        }
        if (records.size == 240) records.removeFirst()
        records.addLast(line)
    }

    @Synchronized
    fun export(): String = records.joinToString("\n", prefix = "Coda-Omni Android diagnostics v1\n", postfix = "\n")
}
