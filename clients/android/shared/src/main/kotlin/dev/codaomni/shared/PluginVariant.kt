// 目录与原生加载器共用进程架构，变体的下载地址与摘要始终成对校验。
package dev.codaomni.shared

import android.os.Build
import android.os.Process
import org.json.JSONObject

internal fun processAbi(): String? =
    (if (Process.is64Bit()) Build.SUPPORTED_64_BIT_ABIS else Build.SUPPORTED_32_BIT_ABIS).firstOrNull()

internal fun androidTargets(abi: String?) = when (abi) {
    "arm64-v8a" -> listOf("aarch64-linux-android", "android-arm64-v8a", "android-arm64")
    "armeabi-v7a" -> listOf("armv7-linux-androideabi", "android-armeabi-v7a")
    "x86_64" -> listOf("x86_64-linux-android", "android-x86_64")
    "x86" -> listOf("i686-linux-android", "android-x86")
    else -> emptyList()
}

internal data class CatalogPackage(val url: String, val sha: String, val native: Boolean)

// 已明确声明变体时，损坏或不匹配的记录不参与合并，也不触发旧镜像和基础包缓存回退。
internal fun JSONObject.selectPackage(base: String, abi: String?, loopback: Boolean): CatalogPackage? {
    if (!has("variants")) return catalogPackage(base, abi)
    return runCatching { catalogPackage(base, abi) }.getOrNull()
        ?.takeIf { CommunityPluginDiscovery.isSafeCatalogUrl(it.url, loopback) }
}

internal fun JSONObject.catalogPackage(base: String, abi: String?): CatalogPackage? {
    val variants = if (has("variants")) getJSONObject("variants") else null
    val native = variants != null && variants.length() > 0
    val spec = if (native) {
        val all = requireNotNull(variants)
        val keys = all.keys().asSequence().toList()
        val targets = androidTargets(abi)
        val key = targets.firstNotNullOfOrNull { target -> keys.firstOrNull { it.equals(target, true) } }
            ?: targets.firstNotNullOfOrNull { target ->
                keys.firstOrNull { all.optJSONObject(it)?.optString("targetTriple").equals(target, true) }
            } ?: return null
        all.getJSONObject(key).also {
            check(!it.has("targetTriple") || targets.any { t -> t.equals(it.optString("targetTriple"), true) }) {
                "插件变体架构不匹配"
            }
        }
    } else this
    val url = PluginZipInstaller.resolveRelativeUrl(base, (spec.opt("url") ?: spec.opt("downloadUrl")) as? String)
    val sha = (spec.opt("sha256") as? String)?.trim().orEmpty()
    check(CommunityPluginDiscovery.isValidSha256Hex(sha)) { "目录条目缺少有效的 64 位 SHA-256 摘要" }
    return CatalogPackage(url, sha, native)
}

internal fun InstalledLocalPlugin.needsRepair(targetVersion: String, native: Boolean, abi: String?): Boolean {
    if (!native || version != targetVersion) return false
    if (nativeFingerprint.length != 128) return true
    return runCatching {
        val manifest = java.io.File(dirPath, "plugin.json").checkedNode()
        require(manifest.length() in 1..PluginZipInstaller.MAX_SINGLE_FILE_BYTES)
        val addons = JSONObject(manifest.readText()).getJSONObject("nativeAddons")
        androidTargets(abi).none { addons.optJSONObject(it) != null }
    }.getOrDefault(true)
}

internal fun JSONObject.requireAndroidModule(storage: DirectStorage, entries: Map<String, ByteArray>) {
    val perms = getJSONArray("permissions")
    require((0 until perms.length()).any { perms.opt(it) == "native-addon" })
    val modules = getJSONObject("nativeAddons")
    val spec = androidTargets(storage.nativeAbi()).firstNotNullOfOrNull { modules.optJSONObject(it) }
        ?: error("插件缺少当前进程架构的原生模块")
    val path = spec.getString("path")
    val bytes = entries[path]
    require(path.endsWith(".so") && bytes != null && bytes.isNotEmpty() &&
        DirectHttp.sha256Hex(bytes) == spec.getString("sha256")) { "原生模块文件或摘要无效" }
}

internal fun parseSemverSegments(raw: String): List<Long>? {
    val core = raw.trim().trimStart('v', 'V').substringBefore('-').substringBefore('+')
    if (core.isEmpty()) return null
    val parts = core.split('.')
    val out = ArrayList<Long>(parts.size)
    for (seg in parts) {
        if (seg.isEmpty() || !seg.all(Char::isDigit)) return null
        out.add(seg.toLongOrNull() ?: return null)
    }
    return out.takeIf { it.isNotEmpty() }
}
