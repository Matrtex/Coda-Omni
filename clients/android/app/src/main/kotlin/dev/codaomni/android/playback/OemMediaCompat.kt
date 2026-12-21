// 全厂商 Android 系统原生媒体播放识别与兼容层：覆盖 vivo OriginOS 原子岛/原子随身听、小米澎湃OS、OPPO ColorOS 流体云、华为鸿蒙、荣耀 MagicOS、三星 One UI、魅族 Flyme 及标准 AOSP/蓝牙车机。

package dev.codaomni.android.playback

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.media3.common.MediaItem
import java.io.ByteArrayOutputStream

data class OemMediaProfile(
    val vendorKey: String,
    val romName: String,
    val nativeFeature: String,
    val keepAliveHint: String,
)

object OemPlaybackBridge {
    @Volatile
    var hasQueue: Boolean = false

    @Volatile
    var onSkipNext: (() -> Unit)? = null

    @Volatile
    var onSkipPrevious: (() -> Unit)? = null

    @Volatile
    var onUpdateArtwork: ((String, ByteArray) -> Unit)? = null

    @Volatile
    var browsableItems: List<MediaItem> = emptyList()

    @Volatile
    var lastPlayedItem: MediaItem? = null

    fun pushArtwork(mediaId: String, bytes: ByteArray) {
        onUpdateArtwork?.invoke(mediaId, bytes)
    }
}

object OemMediaCompat {
    private const val ACTION_META_CHANGED = "com.android.music.metachanged"
    private const val ACTION_PLAYSTATE_CHANGED = "com.android.music.playstatechanged"
    private const val ACTION_QUEUE_CHANGED = "com.android.music.queuechanged"

    /** 识别当前厂商系统并返回对应的原生灵动岛/播控中心特性描述。 */
    fun detectOemProfile(): OemMediaProfile {
        val mfr = Build.MANUFACTURER.orEmpty().lowercase()
        val brand = Build.BRAND.orEmpty().lowercase()
        val fingerprint = "$mfr $brand"

        return when {
            "vivo" in fingerprint || "iqoo" in fingerprint -> {
                val ver = readSystemProp("ro.vivo.os.build.display.id")
                    .ifBlank { readSystemProp("ro.vivo.os.version") }
                    .ifBlank { "OriginOS" }
                OemMediaProfile(
                    vendorKey = "vivo",
                    romName = "vivo $ver",
                    nativeFeature = "原子岛 / 原子随身听 / 锁屏封面与进度条",
                    keepAliveHint = "请在系统设置中允许通知与后台高耗电，原子随身听即可自动识别 Coda-Omni",
                )
            }
            "xiaomi" in fingerprint || "redmi" in fingerprint || "poco" in fingerprint -> {
                val ver = readSystemProp("ro.mi.os.version.name")
                    .ifBlank { readSystemProp("ro.miui.ui.version.name") }
                    .ifBlank { "HyperOS" }
                OemMediaProfile(
                    vendorKey = "xiaomi",
                    romName = "小米 $ver",
                    nativeFeature = "澎湃超级岛 / 控制中心媒体卡片 / 锁屏封面",
                    keepAliveHint = "建议在省电策略设为「无限制」并开启锁屏通知以保持后台播控稳定",
                )
            }
            "oppo" in fingerprint || "oneplus" in fingerprint || "realme" in fingerprint -> {
                val ver = readSystemProp("ro.build.version.oplusrom")
                    .ifBlank { readSystemProp("ro.build.version.opporom") }
                    .ifBlank { "ColorOS" }
                OemMediaProfile(
                    vendorKey = "oppo",
                    romName = "OPPO / 一加 $ver",
                    nativeFeature = "流体云音乐胶囊 / 锁屏播控 / 蓝牙音频联动",
                    keepAliveHint = "建议允许通知与后台运行，流体云即可实时显示封面与切歌",
                )
            }
            "huawei" in fingerprint -> {
                val ver = readSystemProp("hw_sc.build.platform.version")
                    .ifBlank { readSystemProp("ro.build.version.emui") }
                    .ifBlank { "HarmonyOS" }
                OemMediaProfile(
                    vendorKey = "huawei",
                    romName = "华为 $ver",
                    nativeFeature = "播控中心 / 实况窗 / HiCar 车机媒体识别",
                    keepAliveHint = "建议在应用启动管理中改为手动管理并允许后台活动",
                )
            }
            "honor" in fingerprint -> {
                val ver = readSystemProp("ro.build.version.magic").ifBlank { "MagicOS" }
                OemMediaProfile(
                    vendorKey = "honor",
                    romName = "荣耀 $ver",
                    nativeFeature = "灵动胶囊 / YOYO 媒体卡片 / 锁屏控制",
                    keepAliveHint = "建议允许通知并关闭电池优化，确保灵动胶囊持续响应",
                )
            }
            "samsung" in fingerprint -> {
                OemMediaProfile(
                    vendorKey = "samsung",
                    romName = "三星 One UI",
                    nativeFeature = "Now Bar 胶囊 / 锁屏小组件 / 媒体输出面板",
                    keepAliveHint = "建议将电池使用量设为「不受限制」以防息屏断连",
                )
            }
            "meizu" in fingerprint -> {
                OemMediaProfile(
                    vendorKey = "meizu",
                    romName = "魅族 Flyme",
                    nativeFeature = "Aicy 灵动岛 / 锁屏播控 / 通知栏媒体卡片",
                    keepAliveHint = "建议开启通知权限与后台保活，支持灵动岛实时显示",
                )
            }
            else -> OemMediaProfile(
                vendorKey = "android",
                romName = "Android ${Build.VERSION.RELEASE}",
                nativeFeature = "原生 Media3 播控中心 / 锁屏波浪进度条 / 蓝牙车机 AVRCP",
                keepAliveHint = "标准系统媒体会话已自动启用，支持锁屏、控制中心与耳机线控",
            )
        }
    }

    fun isVivoOriginOs(): Boolean = detectOemProfile().vendorKey == "vivo"

    /** 返回当前系统厂商的原生播控识别徽章文本。 */
    fun systemOsBadge(): String {
        val p = detectOemProfile()
        return "${p.romName} · ${p.nativeFeature}"
    }

    /** Android 13+ 检查通知权限，缺失会导致各厂商灵动岛与控制中心无法抓取媒体胶囊。 */
    fun hasNotificationPermission(context: Context): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return true
        return context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
    }

    /** 检查是否已加入系统电池优化白名单（防止息屏后台被杀导致播控消失）。 */
    fun isIgnoringBatteryOptimizations(context: Context): Boolean {
        val pm = context.getSystemService(PowerManager::class.java) ?: return true
        return pm.isIgnoringBatteryOptimizations(context.packageName)
    }

    /** 一键跳转系统应用通知设置（开启通知栏与灵动岛/原子岛/流体云展示）。 */
    fun openNotificationSettings(context: Context) {
        val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
            putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(intent) }
    }

    /** 一键跳转系统电池优化 / 后台保活设置。 */
    fun openBatteryOptimizationSettings(context: Context) {
        val intent = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(intent) }.onFailure {
            val fallback = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                data = Uri.fromParts("package", context.packageName, null)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            runCatching { context.startActivity(fallback) }
        }
    }

    /** 将封面位图压缩为 JPEG 字节数组，写入 MediaMetadata.artworkData 供全厂商灵动岛与锁屏模糊背景使用。 */
    fun bitmapToArtworkBytes(bitmap: Bitmap?): ByteArray? {
        bitmap ?: return null
        return runCatching {
            val maxEdge = 512
            val w = bitmap.width
            val h = bitmap.height
            val target = if (w > maxEdge || h > maxEdge) {
                val scale = maxEdge.toFloat() / maxOf(w, h).toFloat()
                Bitmap.createScaledBitmap(
                    bitmap,
                    (w * scale).toInt().coerceAtLeast(1),
                    (h * scale).toInt().coerceAtLeast(1),
                    true,
                )
            } else {
                bitmap
            }
            ByteArrayOutputStream().use { out ->
                target.compress(Bitmap.CompressFormat.JPEG, 88, out)
                out.toByteArray()
            }
        }.getOrNull()
    }

    /** 发送标准 Android / AVRCP / 厂商桌面组件元数据与状态广播，兼容车机、手表、原子随身听与第三方小组件。 */
    fun broadcastPlaybackState(
        context: Context,
        trackId: String,
        title: String,
        artist: String,
        album: String,
        isPlaying: Boolean,
        positionMs: Long,
        durationMs: Long,
        metaChanged: Boolean,
    ) {
        if (title.isBlank()) return
        fun buildIntent(action: String) = Intent(action).apply {
            putExtra("id", trackId)
            putExtra("track", title)
            putExtra("artist", artist)
            putExtra("album", album)
            putExtra("playing", isPlaying)
            putExtra("isplaying", isPlaying)
            putExtra("position", positionMs)
            putExtra("duration", durationMs)
            putExtra("package", context.packageName)
        }
        runCatching {
            if (metaChanged) {
                context.sendBroadcast(buildIntent(ACTION_META_CHANGED))
                context.sendBroadcast(buildIntent(ACTION_QUEUE_CHANGED))
            }
            context.sendBroadcast(buildIntent(ACTION_PLAYSTATE_CHANGED))
        }
    }

    private fun readSystemProp(key: String): String = runCatching {
        val cls = Class.forName("android.os.SystemProperties")
        val getter = cls.getMethod("get", String::class.java, String::class.java)
        getter.invoke(null, key, "") as? String ?: ""
    }.getOrDefault("")
}
