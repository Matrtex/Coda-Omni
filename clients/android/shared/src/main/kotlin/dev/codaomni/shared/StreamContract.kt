// 原生回执使用严格 UTF-8 和协议类型，避免 JSONObject 隐式转换字符串、布尔值与整数。
package dev.codaomni.shared

import org.json.JSONObject

internal fun validModuleId(id: String) = id.isNotBlank() && id !in setOf(".", "..") &&
    id.encodeToByteArray(throwOnInvalidSequence = true).size in 1..128 &&
    id.none { it in "/\\:" || it.isISOControl() }

internal fun JSONObject.exactInteger(key: String): Long = when (val n = get(key)) {
    is Int -> n.toLong()
    is Long -> n
    else -> error("分段整数类型无效")
}

internal fun JSONObject.validateStreamMetadata() {
    for (key in listOf("quality", "actualQuality", "codec")) if (has(key)) require(get(key) is String)
    for (key in listOf("sampleRateHz", "bitDepth")) if (has(key)) require(exactInteger(key) > 0)
    if (has("bitrateKbps")) require((get("bitrateKbps") as Number).toDouble().let { it.isFinite() && it > 0 })
    if (has("isTrial")) require(get("isTrial") is Boolean)
}

internal fun ByteArray.rpcText(): String {
    require(size in 1..MAX_RPC)
    return decodeToString(throwOnInvalidSequence = true)
}

internal fun validateReply(method: String, rc: Int, value: JSONObject) {
    if (method in setOf("stream_open", "stream_fetch_segment", "stream_close")) {
        require(value.get("ok") == (rc == 0))
    }
    if (rc != 0) {
        require(value.get("ok") == false && (value.get("code") as String).isNotBlank() && value.get("message") is String)
    }
}

internal fun rpcLength(length: Long, capacity: Long): Int {
    require(length in 1..MAX_RPC.toLong() && capacity in length..MAX_RPC.toLong())
    return length.toInt()
}

internal fun JSONObject.supportsSegments(): Boolean {
    if (has("ok") && opt("ok") != true) return false
    val methods = optJSONArray("methods") ?: return false
    val declared = (0 until methods.length()).map { methods.get(it) }
    return declared.containsAll(listOf("stream_open", "stream_fetch_segment", "stream_close"))
}
