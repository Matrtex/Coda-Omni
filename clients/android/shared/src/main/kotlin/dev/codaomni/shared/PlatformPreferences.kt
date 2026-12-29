// 以音源为单位保存优先级和音质；目录权重只用于尚未排序的音源。
package dev.codaomni.shared

import org.json.JSONArray

class PlatformPreferences internal constructor(private val storage: DirectStorage) {
    private val orderKey = "platform_order_v1"

    private fun order(): List<String> = runCatching {
        val ids = JSONArray(storage.getString(orderKey) ?: "[]")
        (0 until ids.length()).map { ids.getString(it) }
    }.getOrDefault(emptyList())

    internal fun <T> sorted(items: List<T>, id: (T) -> String): List<T> {
        val rank = order().withIndex().associate { it.value to it.index }
        return items.sortedBy { rank[id(it)] ?: Int.MAX_VALUE }
    }

    fun orderedAccounts(accounts: List<PlatformAccountModel>) = sorted(accounts) { it.sourceId }

    fun move(current: List<String>, source: String, position: Int) {
        val ids = current.distinct().toMutableList()
        if (!ids.remove(source)) return
        ids.add(position.coerceIn(0, ids.size), source)
        storage.putString(orderKey, JSONArray(ids).toString())
    }

    fun quality(source: String) = storage.getString("platform_quality_$source").orEmpty()

    fun choose(source: String, quality: String) {
        if (quality.isBlank()) storage.remove("platform_quality_$source")
        else storage.putString("platform_quality_$source", quality)
    }
}

// 插件按从高到低声明档位，特效音质可能没有码率。
fun TrackQualitiesModel.playableTiers(preferred: String): List<String> {
    val ids = qualities.filter { it.available && it.selectable }.map { it.id }.distinct()
    if (qualities.isEmpty()) return listOf(preferred.ifBlank { "lossless" }, "standard").distinct()
    val start = ids.indexOf(preferred)
    return if (start > 0) ids.drop(start) else ids
}
