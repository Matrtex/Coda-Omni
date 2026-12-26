// Android 应用内 APK 流式下载、未知来源安装授权引导与 FileProvider 原位覆盖安装器。

package dev.codaomni.android.storage

import android.content.Context
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL

enum class ApkInstallLaunchResult {
    Launched,
    NeedsUnknownSourcesPermission,
    Failed,
}

object AppUpdateInstaller {
    private const val MAX_REDIRECTS = 5
    private const val MIN_VALID_APK_BYTES = 512L * 1024L

    fun readInstalledVersionName(context: Context, fallback: String): String {
        return runCatching {
            val info = context.packageManager.getPackageInfo(context.packageName, 0)
            info.versionName?.trim()?.takeIf { it.isNotEmpty() } ?: fallback
        }.getOrDefault(fallback)
    }

    suspend fun downloadApk(
        context: Context,
        url: String,
        onProgress: (downloadedBytes: Long, totalBytes: Long) -> Unit,
    ): Result<File> = withContext(Dispatchers.IO) {
        runCatching {
            val updatesDir = File(context.cacheDir, "updates").apply { mkdirs() }
            updatesDir.listFiles()?.forEach { it.delete() }

            val targetFile = File(updatesDir, "coda-omni-update.apk")
            val partFile = File(updatesDir, "coda-omni-update.apk.part")

            var currentUrl = url.trim()
            var conn: HttpURLConnection? = null
            try {
                for (hop in 0..MAX_REDIRECTS) {
                    val opened = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                        connectTimeout = 15_000
                        readTimeout = 30_000
                        instanceFollowRedirects = false
                        setRequestProperty("User-Agent", "Coda-Omni-Android-Updater/1.0")
                        setRequestProperty("Accept", "application/vnd.android.package-archive,application/octet-stream,*/*")
                    }
                    val code = opened.responseCode
                    if (code in 300..399) {
                        val loc = opened.getHeaderField("Location")?.trim()
                        opened.disconnect()
                        if (loc.isNullOrEmpty()) {
                            error("更新地址重定向缺少 Location")
                        }
                        currentUrl = URL(URL(currentUrl), loc).toString()
                        continue
                    }
                    if (code !in 200..299) {
                        opened.disconnect()
                        error("下载安装包失败：HTTP $code")
                    }
                    conn = opened
                    break
                }

                val activeConn = conn ?: error("更新地址重定向次数过多")
                val totalBytes = activeConn.contentLengthLong.coerceAtLeast(-1L)
                var downloaded = 0L
                var lastReportAt = 0L
                val buf = ByteArray(16 * 1024)

                activeConn.inputStream.use { input ->
                    FileOutputStream(partFile).use { output ->
                        while (true) {
                            currentCoroutineContext().ensureActive()
                            val read = input.read(buf)
                            if (read <= 0) break
                            output.write(buf, 0, read)
                            downloaded += read
                            val now = System.currentTimeMillis()
                            if (now - lastReportAt >= 120L) {
                                lastReportAt = now
                                onProgress(downloaded, totalBytes)
                            }
                        }
                        output.fd.sync()
                    }
                }
                onProgress(downloaded, totalBytes)

                if ((totalBytes > 0 && downloaded != totalBytes) || downloaded < MIN_VALID_APK_BYTES || !hasZipMagic(partFile)) {
                    partFile.delete()
                    error("下载到的文件不是有效的 Android APK 安装包")
                }
                if (targetFile.exists()) targetFile.delete()
                if (!partFile.renameTo(targetFile)) {
                    partFile.copyTo(targetFile, overwrite = true)
                    partFile.delete()
                }
                targetFile
            } finally {
                conn?.disconnect()
            }
        }
    }

    fun launchApkInstall(context: Context, apkFile: File): ApkInstallLaunchResult {
        if (!apkFile.exists() || apkFile.length() < MIN_VALID_APK_BYTES) {
            return ApkInstallLaunchResult.Failed
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            return runCatching {
                val intent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${context.packageName}"),
                ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                context.startActivity(intent)
                ApkInstallLaunchResult.NeedsUnknownSourcesPermission
            }.getOrDefault(ApkInstallLaunchResult.Failed)
        }
        return runCatching {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", apkFile)
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(installIntent)
            ApkInstallLaunchResult.Launched
        }.getOrDefault(ApkInstallLaunchResult.Failed)
    }

    private fun hasZipMagic(file: File): Boolean {
        val header = ByteArray(4)
        val n = runCatching { file.inputStream().use { it.read(header) } }.getOrDefault(0)
        return n == 4 &&
            header[0] == 0x50.toByte() &&
            header[1] == 0x4B.toByte() &&
            header[2] == 0x03.toByte() &&
            header[3] == 0x04.toByte()
    }
}
