// 按包去重并串行下载，提供单包进度和批次失败清单。
package dev.codaomni.shared

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

data class PackageProgress(
    val current: String,
    val completed: Int,
    val total: Int,
    val failures: List<PluginRepoEntryModel>,
    val fraction: Float? = null,
    val failureErrors: Map<String, String> = emptyMap(),
)

suspend fun BridgeApiClient.downloadPackages(
    entries: List<PluginRepoEntryModel>,
    progress: (PackageProgress) -> Unit,
): PackageProgress {
    val packages = entries.distinctBy { it.id }
    val failures = mutableListOf<PluginRepoEntryModel>()
    val failureErrors = linkedMapOf<String, String>()
    var count = 0
    val endpoint = baseUrl
    val remote = remoteBridgeOnline
    for (entry in packages) {
        val state = PackageProgress(entry.name, count, packages.size, failures.toList(), failureErrors = failureErrors.toMap())
        progress(state)
        var errMsg: String? = null
        val success = try {
            check(endpoint == baseUrl && remote == remoteBridgeOnline)
            if (remote) {
                connectBootstrapPlatforms(listOf(entry.id), entry.updateAvailable, true) == 1
            } else withContext(Dispatchers.IO) {
                CommunityPluginDiscovery.setDisclaimerAccepted(pluginEngine.storage, true)
                pluginEngine.installPluginFromUrl(
                    url = entry.url,
                    sha256 = entry.sha256,
                    expectedId = entry.id,
                    expectedVersion = entry.version,
                    requireUpgrade = entry.installed,
                    nativeVariant = entry.nativeVariant,
                ) { bytes, size ->
                    if (size > 0) progress(state.copy(fraction = (bytes.toFloat() / size).coerceIn(0f, 1f)))
                }
                true
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            errMsg = e.message?.trim()?.ifBlank { null }
            false
        }
        if (success) count++ else {
            failures.add(entry)
            failureErrors[entry.id] = errMsg ?: "下载或校验失败"
        }
    }
    return PackageProgress("", count, packages.size, failures, failureErrors = failureErrors.toMap()).also(progress)
}
