// Android 极简 iOS / OriginOS 7 分组列表风格设置与关于页：清爽版本更新（支持应用内一键下载覆盖安装）、播控权限与可折叠设备详情。

package dev.codaomni.android.ui.screens

import android.content.Intent
import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.storage.ApkInstallLaunchResult
import dev.codaomni.android.storage.AppUpdateInstaller
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.CodaSfGlyph
import dev.codaomni.android.ui.components.CodaSfIcon
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale

@Composable
fun SettingsScreen(
    bridge: BridgeApiClient,
    isLight: Boolean,
    onRefreshBridge: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    val oemProfile = remember { OemMediaCompat.detectOemProfile() }
    val abiText = remember { OemMediaCompat.deviceAbiSummary() }
    var audioOut by remember { mutableStateOf(OemMediaCompat.currentAudioOutputLabel(context)) }
    var notifGranted by remember { mutableStateOf(OemMediaCompat.hasNotificationPermission(context)) }
    var batteryOk by remember { mutableStateOf(OemMediaCompat.isIgnoringBatteryOptimizations(context)) }
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                audioOut = OemMediaCompat.currentAudioOutputLabel(context)
                notifGranted = OemMediaCompat.hasNotificationPermission(context)
                batteryOk = OemMediaCompat.isIgnoringBatteryOptimizations(context)
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    val installedVersion = remember { AppUpdateInstaller.readInstalledVersionName(context, "0.1.14") }
    var checking by remember { mutableStateOf(false) }
    var downloading by remember { mutableStateOf(false) }
    var downloadProgress by remember { mutableFloatStateOf(-1f) }
    var downloadedApk by remember { mutableStateOf<File?>(null) }
    var statusText by remember { mutableStateOf("") }
    var latestVersion by remember { mutableStateOf(installedVersion) }
    var downloadUrl by remember { mutableStateOf("https://github.com/Matrtex/Coda-Omni/releases") }
    var hasUpdate by remember { mutableStateOf(false) }
    var showCompatNotes by remember { mutableStateOf(false) }

    val okGreen = if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80)
    val warnAmber = if (isLight) Color(0xFFD97706) else Color(0xFFFBBF24)

    fun triggerApkInstall(file: File) {
        statusText = when (AppUpdateInstaller.launchApkInstall(context, file)) {
            ApkInstallLaunchResult.Launched -> "已调起系统安装器，确认后即可原位覆盖升级至 v$latestVersion"
            ApkInstallLaunchResult.NeedsUnknownSourcesPermission -> "请先开启「允许安装未知应用」，返回后再次点击「立即安装」"
            ApkInstallLaunchResult.Failed -> "拉起安装器失败，请点击下方「改用浏览器下载」"
        }
    }

    fun checkForUpdate() {
        if (checking) return
        scope.launch {
            checking = true
            statusText = "正在检查最新版本…"
            val info = bridge.checkAppUpdate(installedVersion, "android")
            if (info != null) {
                latestVersion = info.latestVersion.trimStart('v', 'V')
                hasUpdate = info.hasUpdate
                downloadUrl = info.assetUrl.ifBlank { info.releaseUrl }
                downloadedApk = null
                statusText = if (info.hasUpdate) "发现新版本 v$latestVersion" else "当前已是最新版本 v$installedVersion"
            } else {
                statusText = "暂时无法连接更新服务，请稍后重试"
            }
            checking = false
        }
    }

    fun startInAppDownload() {
        val readyFile = downloadedApk?.takeIf { it.exists() }
        if (readyFile != null) {
            triggerApkInstall(readyFile)
            return
        }
        if (downloading) return
        scope.launch {
            downloading = true
            downloadProgress = -1f
            statusText = "正在下载 v$latestVersion 安装包…"
            val result = AppUpdateInstaller.downloadApk(context, downloadUrl) { done, total ->
                val doneMb = done / (1024.0 * 1024.0)
                val msg = if (total > 0L) {
                    val totalMb = total / (1024.0 * 1024.0)
                    val pct = ((done * 100L) / total).coerceIn(0L, 100L)
                    downloadProgress = (done.toFloat() / total.toFloat()).coerceIn(0f, 1f)
                    String.format(Locale.US, "正在下载 %.1f / %.1f MB (%d%%)", doneMb, totalMb, pct)
                } else {
                    String.format(Locale.US, "正在下载 %.1f MB…", doneMb)
                }
                scope.launch(Dispatchers.Main) { statusText = msg }
            }
            withContext(Dispatchers.Main) {
                downloading = false
                result.onSuccess { file ->
                    downloadedApk = file
                    triggerApkInstall(file)
                }.onFailure { err ->
                    statusText = "下载失败（${err.message ?: "网络异常"}），可改用浏览器下载"
                }
            }
        }
    }

    val scrollState = rememberScrollState()
    SyncLiquidGlassScroll(scrollState)
    val bottomInset = rememberPageBottomInset()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(scrollState)
            .padding(top = 8.dp, bottom = bottomInset),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        // 顶部精简品牌标识头：无开发术语堆积
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 4.dp, vertical = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(IosSquircleShape(13.dp))
                    .background(spec.surfaceCardBg),
                contentAlignment = Alignment.Center,
            ) {
                CodaIcon(kind = CodaIconKind.Library, tint = spec.foregroundInk, size = 22.dp, active = true)
            }
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = "Coda-Omni",
                        color = spec.foregroundInk,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                        softWrap = false,
                    )
                    Box(
                        modifier = Modifier
                            .clip(IosSquircleShape(99.dp))
                            .background(if (hasUpdate) okGreen.copy(alpha = 0.16f) else spec.surfaceCardBg)
                            .padding(horizontal = 8.dp, vertical = 2.dp),
                    ) {
                        Text(
                            text = if (hasUpdate) "有新版本 v$latestVersion" else "v$installedVersion",
                            color = if (hasUpdate) okGreen else spec.secondaryInk,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
                Text(
                    text = statusText.ifBlank { "跨平台纯净无损音乐播放器" },
                    color = spec.secondaryInk,
                    fontSize = 12.sp,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        // 分组 1：应用更新与数据
        SettingsSectionGroup(title = "更新与数据", spec = spec) {
            SettingsActionRow(
                label = "检查软件更新",
                value = when {
                    checking -> "检查中…"
                    hasUpdate -> "v$latestVersion 可用"
                    else -> "v$installedVersion"
                },
                valueColor = if (hasUpdate) okGreen else spec.mutedInk,
                spec = spec,
                onClick = ::checkForUpdate,
            )

            AnimatedVisibility(visible = hasUpdate) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 14.dp, end = 14.dp, bottom = 14.dp, top = 2.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    if (downloading) {
                        if (downloadProgress in 0f..1f) {
                            LinearProgressIndicator(
                                progress = { downloadProgress },
                                modifier = Modifier.fillMaxWidth().height(4.dp).clip(IosSquircleShape(99.dp)),
                                color = okGreen,
                                trackColor = spec.dividerColor,
                            )
                        } else {
                            LinearProgressIndicator(
                                modifier = Modifier.fillMaxWidth().height(4.dp).clip(IosSquircleShape(99.dp)),
                                color = okGreen,
                                trackColor = spec.dividerColor,
                            )
                        }
                    }
                    val readyFile = downloadedApk?.takeIf { it.exists() }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(13.dp))
                            .background(if (downloading) okGreen.copy(alpha = 0.55f) else okGreen)
                            .clickable(enabled = !downloading, onClick = ::startInAppDownload)
                            .padding(vertical = 11.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = when {
                                downloading -> "正在下载安装包…"
                                readyFile != null -> "立即安装 v$latestVersion"
                                else -> "应用内下载并安装 v$latestVersion"
                            },
                            color = Color.White,
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(10.dp))
                            .clickable {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(downloadUrl)))
                            }
                            .padding(vertical = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "改用浏览器下载安装包",
                            color = spec.secondaryInk,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }

            HorizontalDivider(color = spec.dividerColor, thickness = 0.5.dp, modifier = Modifier.padding(start = 14.dp))

            SettingsActionRow(
                label = "刷新歌单与推荐缓存",
                value = "立即刷新",
                spec = spec,
                onClick = {
                    onRefreshBridge()
                    statusText = "已刷新全平台推荐与歌单数据"
                },
            )
        }

        // 分组 2：系统播放与后台权限
        SettingsSectionGroup(title = "播放与系统权限", spec = spec) {
            SettingsActionRow(
                label = "当前音频输出",
                value = audioOut,
                spec = spec,
                showChevron = false,
                onClick = null,
            )
            HorizontalDivider(color = spec.dividerColor, thickness = 0.5.dp, modifier = Modifier.padding(start = 14.dp))
            SettingsActionRow(
                label = "通知与锁屏播控",
                value = if (notifGranted) "已开启" else "去开启",
                valueColor = if (notifGranted) okGreen else warnAmber,
                spec = spec,
                onClick = { OemMediaCompat.openNotificationSettings(context) },
            )
            HorizontalDivider(color = spec.dividerColor, thickness = 0.5.dp, modifier = Modifier.padding(start = 14.dp))
            SettingsActionRow(
                label = "后台播放保活",
                value = if (batteryOk) "已允许" else "去设置",
                valueColor = if (batteryOk) okGreen else warnAmber,
                spec = spec,
                onClick = { OemMediaCompat.openBatteryOptimizationSettings(context) },
            )
        }

        // 分组 3：关于与设备信息（简洁键值行，兼容说明默认折叠）
        SettingsSectionGroup(title = "关于", spec = spec) {
            SettingsActionRow(label = "系统环境", value = "${oemProfile.romName} · $abiText", spec = spec, showChevron = false, onClick = null)
            HorizontalDivider(color = spec.dividerColor, thickness = 0.5.dp, modifier = Modifier.padding(start = 14.dp))
            SettingsActionRow(label = "开源许可", value = "PolyForm Noncommercial", spec = spec, showChevron = false, onClick = null)
            HorizontalDivider(color = spec.dividerColor, thickness = 0.5.dp, modifier = Modifier.padding(start = 14.dp))
            SettingsActionRow(
                label = "锁屏与状态栏播控说明",
                value = if (showCompatNotes) "收起" else "展开",
                spec = spec,
                onClick = { showCompatNotes = !showCompatNotes },
            )
            AnimatedVisibility(visible = showCompatNotes) {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(start = 14.dp, end = 14.dp, bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(oemProfile.nativeFeature, color = spec.secondaryInk, fontSize = 11.5.sp, lineHeight = 17.sp)
                    Text(oemProfile.keepAliveHint, color = spec.mutedInk, fontSize = 11.5.sp, lineHeight = 17.sp)
                }
            }
        }
    }
}

@Composable
private fun SettingsSectionGroup(
    title: String,
    spec: LiquidGlassSpec,
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = IosSquircleShape(16.dp)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            text = title,
            color = spec.mutedInk,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            modifier = Modifier.padding(horizontal = 6.dp),
        )
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(spec.surfaceCardBg)
                .then(if (!spec.isLight) Modifier.border(0.7.dp, spec.surfaceBorder, shape) else Modifier),
            content = content,
        )
    }
}

@Composable
private fun SettingsActionRow(
    label: String,
    value: String,
    spec: LiquidGlassSpec,
    valueColor: Color = spec.mutedInk,
    showChevron: Boolean = true,
    onClick: (() -> Unit)?,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 14.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            text = label,
            color = spec.foregroundInk,
            fontSize = 14.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Text(
            text = value,
            color = valueColor,
            fontSize = 12.5.sp,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        if (showChevron && onClick != null) {
            CodaSfIcon(
                glyph = CodaSfGlyph.ChevronRight,
                tint = spec.mutedInk,
                size = 12.dp,
            )
        }
    }
}
