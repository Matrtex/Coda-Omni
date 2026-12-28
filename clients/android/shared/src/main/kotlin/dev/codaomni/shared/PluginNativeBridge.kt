// Android 端 coda.native 契约对齐桥接层：校验清单权限与架构声明，未授权或当前端不支持动态库时返回标准契约结果。

package dev.codaomni.shared

import org.json.JSONObject
import java.io.File

internal class PluginNativeException(
    val code: String,
    override val message: String,
) : RuntimeException(message)

internal object PluginNativeBridge {
    private val androidTargetKeys = listOf(
        "aarch64-linux-android",
        "android-arm64-v8a",
        "armv7-linux-androideabi",
        "android-armeabi-v7a",
        "x86_64-linux-android",
        "android-x86_64",
    )

    fun handleAsyncOp(plugin: InstalledLocalPlugin, op: String, p: JSONObject): Any? = when (op) {
        "native_info" -> JSONObject.NULL
        "native_invoke", "native_invoke_blob" -> {
            val manifest = readManifest(plugin)
            val perms = manifest?.optJSONArray("permissions")
            val hasPerm = perms != null && (0 until perms.length()).any {
                perms.optString(it).equals("native-addon", ignoreCase = false)
            }
            if (!hasPerm) {
                throw PluginNativeException("permission-denied", "插件未声明 native-addon 权限")
            }
            val method = p.optString("method").trim()
            if (method.isEmpty()) {
                throw PluginNativeException("invalid-arg", "缺少原生扩展方法名")
            }
            val addons = manifest.optJSONObject("nativeAddons")
            val hasAndroidDecl = addons != null && androidTargetKeys.any { addons.has(it) }
            if (hasAndroidDecl) {
                throw PluginNativeException(
                    "native-not-approved",
                    "Android 端本地沙盒暂未开放插件原生动态库执行授权",
                )
            }
            throw PluginNativeException(
                "native-unsupported",
                "当前运行环境未启用或未声明匹配的原生扩展模块",
            )
        }
        else -> null
    }

    private fun readManifest(plugin: InstalledLocalPlugin): JSONObject? {
        val file = File(plugin.dirPath, "plugin.json")
        if (!file.isFile) return null
        return runCatching { JSONObject(file.readText(Charsets.UTF_8)) }.getOrNull()
    }
}
