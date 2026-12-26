// 全厂商 Android 系统原生媒体播放识别与兼容层：深度覆盖 vivo OriginOS 5-7、OPPO/一加 ColorOS、小米澎湃 HyperOS、荣耀 MagicOS、华为鸿蒙 HarmonyOS、三星 One UI、魅族 Flyme 与 Google Pixel。

package dev.codaomni.android.playback

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaRouter2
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

data class AudioOutputDeviceItem(
    val id: Int,
    val name: String,
    val typeLabel: String,
    val isExternal: Boolean,
    val isActive: Boolean,
)

data class OemTrackMetaSnapshot(
    val mediaId: String,
    val title: String,
    val artist: String,
    val album: String,
    val durationMs: Long,
    val coverUrl: String?,
)

object OemPlaybackBridge {
    const val PLAYBACK_CHANNEL_ID = "coda_omni_media_playback_v2"

    @Volatile
    var hasQueue: Boolean = false

    @Volatile
    var isTransitioningTrack: Boolean = false

    @Volatile
    var currentTrackMeta: OemTrackMetaSnapshot? = null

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

    @Volatile
    var currentAudioHeaders: Map<String, String> = emptyMap()

    internal var switchStream: (suspend (MediaItem, Map<String, String>, () -> Boolean) -> Boolean)? = null

    fun pushArtwork(mediaId: String, bytes: ByteArray) {
        onUpdateArtwork?.invoke(mediaId, bytes)
    }
}

object OemMediaCompat {
    private const val ACTION_META_CHANGED = "com.android.music.metachanged"
    private const val ACTION_PLAYSTATE_CHANGED = "com.android.music.playstatechanged"
    private const val ACTION_QUEUE_CHANGED = "com.android.music.queuechanged"

    /** 精准识别当前厂商系统（覆盖 OriginOS 5-7 / ColorOS / HyperOS / MagicOS / HarmonyOS / One UI / Pixel）并返回原生播控特性说明。 */
    fun detectOemProfile(): OemMediaProfile {
        val mfr = Build.MANUFACTURER.orEmpty().lowercase()
        val brand = Build.BRAND.orEmpty().lowercase()
        val fingerprint = "$mfr $brand"

        return when {
            "vivo" in fingerprint || "iqoo" in fingerprint -> {
                val rawVer = readSystemProp("ro.vivo.os.build.display.id")
                    .ifBlank { readSystemProp("ro.vivo.os.version") }
                    .ifBlank { readSystemProp("ro.vivo.rom.version") }
                    .ifBlank { "OriginOS" }
                val label = if (rawVer.contains("Origin", ignoreCase = true)) rawVer else "OriginOS $rawVer"
                OemMediaProfile(
                    vendorKey = "vivo",
                    romName = "vivo $label",
                    nativeFeature = "锁屏媒体控制 / 控制中心播控 / 蓝牙车机同步",
                    keepAliveHint = "请开启通知权限、锁屏通知与后台高耗电以稳定展示锁屏与控制中心播控（注：OriginOS 原子岛/原子随身听对第三方应用存在系统级包名白名单限制）",
                )
            }
            "xiaomi" in fingerprint || "redmi" in fingerprint || "poco" in fingerprint -> {
                val ver = readSystemProp("ro.mi.os.version.name")
                    .ifBlank { readSystemProp("ro.miui.ui.version.name") }
                    .ifBlank { "HyperOS" }
                OemMediaProfile(
                    vendorKey = "xiaomi",
                    romName = "小米澎湃 $ver",
                    nativeFeature = "超级岛 / 小米妙播 / 控制中心媒体卡片",
                    keepAliveHint = "建议将省电策略设为「无限制」并允许锁屏通知，保证澎湃播控与超级岛持久在线",
                )
            }
            "oppo" in fingerprint || "oneplus" in fingerprint || "realme" in fingerprint -> {
                val ver = readSystemProp("ro.build.version.oplusrom")
                    .ifBlank { readSystemProp("ro.build.version.opporom") }
                    .ifBlank { "ColorOS" }
                OemMediaProfile(
                    vendorKey = "oppo",
                    romName = "ColorOS $ver",
                    nativeFeature = "流体云音乐胶囊 / 锁屏播控 / 跨设备音频流转",
                    keepAliveHint = "开启通知权限与后台运行后，ColorOS 流体云即可自动接管封面与切歌",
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
                    keepAliveHint = "建议在应用启动管理中改为手动管理并允许后台活动，确保实况窗与播控中心常驻",
                )
            }
            "honor" in fingerprint -> {
                val ver = readSystemProp("ro.build.version.magic").ifBlank { "MagicOS" }
                OemMediaProfile(
                    vendorKey = "honor",
                    romName = "荣耀 $ver",
                    nativeFeature = "灵动胶囊 / YOYO 媒体卡片 / 锁屏控制",
                    keepAliveHint = "允许通知并关闭电池优化后，荣耀灵动胶囊即可持续响应播控",
                )
            }
            "samsung" in fingerprint -> {
                val oneUiRaw = readSystemProp("ro.build.version.oneui").toIntOrNull()
                val oneUiLabel = if (oneUiRaw != null && oneUiRaw >= 10000) {
                    "One UI ${oneUiRaw / 10000}.${(oneUiRaw % 10000) / 100}"
                } else {
                    "One UI"
                }
                OemMediaProfile(
                    vendorKey = "samsung",
                    romName = "三星 $oneUiLabel",
                    nativeFeature = "Now Bar 灵动胶囊 / 媒体输出面板 / 锁屏音乐小组件",
                    keepAliveHint = "建议将电池使用量设为「不受限制」，防止息屏后 Now Bar 断开",
                )
            }
            "google" in fingerprint -> {
                OemMediaProfile(
                    vendorKey = "google",
                    romName = "Google Pixel · Android ${Build.VERSION.RELEASE}",
                    nativeFeature = "原生 Media3 波浪进度条 / Media Resumption / Android Auto",
                    keepAliveHint = "已完整注册 MediaLibraryService 与 Media Resumption，支持锁屏与车机一键续播",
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

    /** 返回当前设备的首选 CPU ABI 架构标签（如 arm64-v8a / armeabi-v7a）。 */
    fun deviceAbiSummary(): String = Build.SUPPORTED_ABIS.firstOrNull().orEmpty().ifBlank { "universal" }

    /** 实时读取当前系统音频输出硬件（蓝牙耳机 / USB DAC / 有线耳机 / 扬声器）。 */
    fun currentAudioOutputLabel(context: Context): String {
        val am = context.getSystemService(AudioManager::class.java) ?: return "本机音频"
        val outputs = runCatching { am.getDevices(AudioManager.GET_DEVICES_OUTPUTS) }.getOrNull() ?: return "本机音频"
        val bt = outputs.firstOrNull {
            it.type == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP ||
                (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && it.type == AudioDeviceInfo.TYPE_BLE_HEADSET)
        }
        if (bt != null) {
            val name = bt.productName?.toString()?.trim().orEmpty()
            return if (name.isNotEmpty()) name else "蓝牙音频"
        }
        val usb = outputs.firstOrNull {
            it.type == AudioDeviceInfo.TYPE_USB_HEADSET || it.type == AudioDeviceInfo.TYPE_USB_DEVICE
        }
        if (usb != null) {
            val name = usb.productName?.toString()?.trim().orEmpty()
            return if (name.isNotEmpty()) name else "USB DAC 音频"
        }
        val wired = outputs.firstOrNull {
            it.type == AudioDeviceInfo.TYPE_WIRED_HEADSET || it.type == AudioDeviceInfo.TYPE_WIRED_HEADPHONES
        }
        if (wired != null) return "有线耳机"
        return "手机扬声器"
    }

    /** 枚举当前系统已连接的音频输出硬件，供正在播放页音频输出切换浮层展示。 */
    fun listAudioOutputDevices(context: Context): List<AudioOutputDeviceItem> {
        val am = context.getSystemService(AudioManager::class.java)
            ?: return listOf(AudioOutputDeviceItem(0, "手机扬声器", "本机内置输出", false, true))
        val outputs = runCatching { am.getDevices(AudioManager.GET_DEVICES_OUTPUTS) }.getOrNull().orEmpty()
        val result = mutableListOf<AudioOutputDeviceItem>()
        val seen = mutableSetOf<String>()
        var hasExternal = false

        fun addUnique(id: Int, name: String, typeLabel: String, external: Boolean) {
            val key = "$typeLabel:$name"
            if (seen.add(key)) {
                if (external) hasExternal = true
                result.add(AudioOutputDeviceItem(id, name, typeLabel, external, isActive = false))
            }
        }

        outputs.forEach { dev ->
            val rawName = dev.productName?.toString()?.trim().orEmpty()
            when {
                dev.type == AudioDeviceInfo.TYPE_BLUETOOTH_A2DP ||
                    (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && dev.type == AudioDeviceInfo.TYPE_BLE_HEADSET) ->
                    addUnique(dev.id, rawName.ifBlank { "蓝牙音频" }, "蓝牙无线输出", true)
                dev.type == AudioDeviceInfo.TYPE_USB_HEADSET || dev.type == AudioDeviceInfo.TYPE_USB_DEVICE ->
                    addUnique(dev.id, rawName.ifBlank { "USB DAC 音频" }, "USB 高解析输出", true)
                dev.type == AudioDeviceInfo.TYPE_WIRED_HEADSET || dev.type == AudioDeviceInfo.TYPE_WIRED_HEADPHONES ->
                    addUnique(dev.id, "有线耳机", "3.5mm / Type-C 有线", true)
            }
        }
        addUnique(0, "手机扬声器", "本机内置输出", false)

        return result.mapIndexed { idx, item ->
            val active = if (hasExternal) idx == 0 else !item.isExternal
            item.copy(isActive = active)
        }
    }

    /** 调用 Android 14+ 原生系统音频输出切换面板（MediaRouter2.showSystemOutputSwitcher），不支持时返回 false。 */
    fun openSystemAudioOutputSwitcher(context: Context): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            val opened = runCatching { MediaRouter2.getInstance(context).showSystemOutputSwitcher() }.getOrDefault(false)
            if (opened) return true
        }
        return runCatching {
            val intent = Intent("com.android.systemui.action.LAUNCH_MEDIA_OUTPUT_DIALOG").apply {
                setPackage("com.android.systemui")
                putExtra("package_name", context.packageName)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (intent.resolveActivity(context.packageManager) != null) {
                context.startActivity(intent)
                true
            } else {
                false
            }
        }.getOrDefault(false)
    }

    /** 跳转系统蓝牙设置以快速配对或切换蓝牙耳机。 */
    fun openBluetoothSettings(context: Context) {
        val intent = Intent(Settings.ACTION_BLUETOOTH_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(intent) }
    }

    /** 跳转系统声音与音频设置，或在不支持原生输出切换器时唤起系统音量面板。 */
    fun openSoundOrVolumePanel(context: Context) {
        val am = context.getSystemService(AudioManager::class.java)
        if (am != null) {
            runCatching {
                am.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_SAME, AudioManager.FLAG_SHOW_UI)
            }
            return
        }
        val intent = Intent(Settings.ACTION_SOUND_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { context.startActivity(intent) }
    }

    /** Android 13+ 综合检查运行时通知权限、应用级总开关与播控通知通道开关（任一关闭都会导致锁屏与灵动岛无播控卡片）。 */
    fun hasNotificationPermission(context: Context): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
            if (!granted) return false
        }
        val nm = context.getSystemService(android.app.NotificationManager::class.java) ?: return true
        if (!nm.areNotificationsEnabled()) return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val ch = nm.getNotificationChannel(OemPlaybackBridge.PLAYBACK_CHANNEL_ID)
            if (ch != null && ch.importance == android.app.NotificationManager.IMPORTANCE_NONE) {
                return false
            }
        }
        return true
    }

    /** 检查是否已加入系统电池优化白名单（防止息屏后台被杀导致播控消失）。 */
    fun isIgnoringBatteryOptimizations(context: Context): Boolean {
        val pm = context.getSystemService(PowerManager::class.java) ?: return true
        return pm.isIgnoringBatteryOptimizations(context.packageName)
    }

    /** 一键跳转播控通知通道设置页（通道已建时直达「音乐播放控制」锁屏显示开关，否则回退应用通知页）。 */
    fun openNotificationSettings(context: Context) {
        val nm = context.getSystemService(android.app.NotificationManager::class.java)
        val hasChannel = Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            nm?.getNotificationChannel(OemPlaybackBridge.PLAYBACK_CHANNEL_ID) != null
        val intent = if (hasChannel && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && nm?.areNotificationsEnabled() == true) {
            Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS).apply {
                putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                putExtra(Settings.EXTRA_CHANNEL_ID, OemPlaybackBridge.PLAYBACK_CHANNEL_ID)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
        } else {
            Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
        }
        runCatching { context.startActivity(intent) }.onFailure {
            val fallback = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
                putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            runCatching { context.startActivity(fallback) }
        }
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
