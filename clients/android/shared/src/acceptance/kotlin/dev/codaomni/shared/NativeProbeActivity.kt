// 仅供验收包从已校验索引按包摘要执行一次实时原生探测，不启动插件脚本或输出原始回执。
package dev.codaomni.shared

import android.app.Activity
import android.os.Bundle
import android.widget.TextView
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withTimeout
import org.json.JSONObject
import java.io.File

class NativeProbeActivity : Activity() {
    private val scope = CoroutineScope(Dispatchers.IO)

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val output = TextView(this).apply {
            textSize = 18f
            setPadding(48, 96, 48, 48)
            text = "正在验证安装记录和原生模块…"
        }
        setContentView(output)
        val sha = intent.getStringExtra("sha256").orEmpty()
        scope.launch {
            val text = runCatching { probe(sha) }.getOrDefault("安装记录、架构或完整性校验失败")
            runOnUiThread { if (!isDestroyed) output.text = text }
        }
    }

    private suspend fun probe(sha: String): String {
        require(sha.matches(Regex("[0-9a-fA-F]{64}")))
        val storage = object : DirectStorage {
            override fun getPluginsDir() = File(filesDir, "coda-plugins")
            override fun getString(key: String): String? {
                require(key == PluginInstallJournal.INDEX)
                return getSharedPreferences("coda_omni_mobile_store", MODE_PRIVATE).getString(key, null)
            }
            override fun putString(key: String, value: String) = error("只读")
            override fun remove(key: String) = error("只读")
        }
        val gate = PluginStorageGate.forStorage(storage)
        return gate.mutex.withLock {
            gate.requireReady(storage)
            val plugin = PluginZipInstaller.loadInstalledPlugins(storage)
                .first { it.enabled && it.sha256.equals(sha, true) }
            val client = NativeServiceClient(applicationContext)
            val module = NativeModule.resolve(plugin, storage.getPluginsDir(), client.targets)
            try {
                val addons = JSONObject(File(plugin.dirPath, "plugin.json").readText()).getJSONObject("nativeAddons")
                val target = client.targets.first { addons.optJSONObject(it) != null }
                val prefix = "ABI = ${processAbi()}\ntarget = $target\n"
                val info = runCatching {
                    withTimeout(10_000) { client.send(module, "info", JSONObject()) }
                }.getOrNull() ?: return@withLock prefix + "Binder / info 失败或超时"
                val methods = info.optJSONArray("methods")
                val status = when (info.opt("ok")) {
                    true -> "true"
                    false -> "false"
                    else -> "unspecified"
                }
                buildString {
                    append(prefix)
                    appendLine("Binder info = received")
                    appendLine("ok = $status")
                    appendLine("ops present = ${info.has("ops")}")
                    appendLine("methods present = ${methods != null}")
                    for (name in listOf("stream_open", "stream_fetch_segment", "stream_close")) {
                        appendLine("$name = ${methods != null && (0 until methods.length()).any { methods.opt(it) == name }}")
                    }
                    append("segmented = ${info.supportsSegments()}")
                }
            } finally {
                client.close()
                NativeWorkspace.release(module.work)
            }
        }
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }
}
