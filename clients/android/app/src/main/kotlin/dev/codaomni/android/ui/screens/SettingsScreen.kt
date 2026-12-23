// Android 原生 Jetpack Compose 设置与关于页：支持端上直连 GitHub 检查最新 APK、热刷新推荐缓存及展示 CPU ABI 与全厂商媒体识别状态。

package dev.codaomni.android.ui.screens

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.android.playback.OemMediaCompat
import dev.codaomni.android.storage.ApkInstallLaunchResult
import dev.codaomni.android.storage.AppUpdateInstaller
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale

@OptIn(ExperimentalLayoutApi::class)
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
    val audioOut = remember { OemMediaCompat.currentAudioOutputLabel(context) }
    val notifGranted = OemMediaCompat.hasNotificationPermission(context)
    val batteryOk = OemMediaCompat.isIgnoringBatteryOptimizations(context)

    val installedVersion = remember { AppUpdateInstaller.readInstalledVersionName(context, "0.1.5") }
    var checking by remember { mutableStateOf(false) }
    var downloading by remember { mutableStateOf(false) }
    var downloadProgress by remember { mutableFloatStateOf(-1f) }
    var downloadedApk by remember { mutableStateOf<File?>(null) }
    var statusText by remember { mutableStateOf("当前版本 v$installedVersion · 独立纯插件沙盒引擎已就绪") }
    var latestVersion by remember { mutableStateOf(installedVersion) }
    var downloadUrl by remember { mutableStateOf("https://github.com/Matrtex/Coda-Omni/releases") }
    var hasUpdate by remember { mutableStateOf(false) }

    fun triggerApkInstall(file: File) {
        when (AppUpdateInstaller.launchApkInstall(context, file)) {
            ApkInstallLaunchResult.Launched -> {
                statusText = "已调起系统安装器，按提示确认即可原位覆盖升级至 v$latestVersion"
            }
            ApkInstallLaunchResult.NeedsUnknownSourcesPermission -> {
                statusText = "请在系统页面开启「允许安装未知应用」后返回，再次点击「立即安装」即可升级"
            }
            ApkInstallLaunchResult.Failed -> {
                statusText = "拉起系统安装器失败，可点击「浏览器下载」手动安装"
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
            .padding(bottom = bottomInset),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .iosLiquidGlass(
                    cornerRadius = 20.dp,
                    tintAlpha = if (isLight) 0.82f else 0.40f,
                    elevation = if (isLight) 10.dp else 8.dp,
                    isLight = isLight,
                )
                .padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                CodaIcon(kind = CodaIconKind.Settings, tint = spec.foregroundInk, size = 24.dp, active = true)
                Column {
                    Text(
                        text = "关于 Coda-Omni (v$installedVersion)",
                        color = spec.foregroundInk,
                        fontSize = 17.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "Android 原生 Kotlin + Compose · 零 WebView · 架构 $abiText",
                        color = spec.secondaryInk,
                        fontSize = 12.sp,
                    )
                }
            }

            Text(statusText, color = spec.foregroundInk, fontSize = 13.5.sp, lineHeight = 20.sp)

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    enabled = !checking,
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = spec.primaryCtaBg,
                        contentColor = spec.primaryCtaFg,
                    ),
                    onClick = {
                        scope.launch {
                            checking = true
                            statusText = "正在连接官方发行通道检查最新版本…"
                            val info = bridge.checkAppUpdate(installedVersion, "android")
                            if (info != null) {
                                latestVersion = info.latestVersion.trimStart('v', 'V')
                                hasUpdate = info.hasUpdate
                                downloadUrl = info.assetUrl.ifBlank { info.releaseUrl }
                                downloadedApk = null
                                statusText = info.message
                            } else {
                                statusText = "无法连接 GitHub 发行服务，请检查网络或前往发行页查看最新 APK。"
                            }
                            checking = false
                        }
                    },
                ) {
                    Text(if (checking) "检查中…" else "检查更新", fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false)
                }

                Button(
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = spec.secondaryCtaBg,
                        contentColor = spec.secondaryCtaFg,
                    ),
                    onClick = {
                        statusText = "正在热刷新全平台推荐、歌单与鉴权状态…"
                        onRefreshBridge()
                        statusText = "已完成全平台直连引擎与推荐数据热刷新"
                    },
                ) {
                    Text("热更新配置", maxLines = 1, softWrap = false)
                }
            }

            if (hasUpdate) {
                Spacer(modifier = Modifier.height(2.dp))
                if (downloading) {
                    if (downloadProgress in 0f..1f) {
                        LinearProgressIndicator(
                            progress = { downloadProgress },
                            modifier = Modifier.fillMaxWidth().height(5.dp),
                            color = Color(0xFF22C55E),
                            trackColor = spec.secondaryCtaBg,
                        )
                    } else {
                        LinearProgressIndicator(
                            modifier = Modifier.fillMaxWidth().height(5.dp),
                            color = Color(0xFF22C55E),
                            trackColor = spec.secondaryCtaBg,
                        )
                    }
                }
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    val readyFile = downloadedApk?.takeIf { it.exists() }
                    Button(
                        enabled = !downloading,
                        shape = IosSquircleShape(99.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = Color(0xFF22C55E),
                            contentColor = Color.White,
                        ),
                        onClick = {
                            if (readyFile != null) {
                                triggerApkInstall(readyFile)
                                return@Button
                            }
                            scope.launch {
                                downloading = true
                                downloadProgress = -1f
                                statusText = "正在应用内下载 v$latestVersion 安装包…"
                                val result = AppUpdateInstaller.downloadApk(context, downloadUrl) { done, total ->
                                    val doneMb = done / (1024.0 * 1024.0)
                                    val msg = if (total > 0L) {
                                        val totalMb = total / (1024.0 * 1024.0)
                                        val pct = ((done * 100L) / total).coerceIn(0L, 100L)
                                        downloadProgress = (done.toFloat() / total.toFloat()).coerceIn(0f, 1f)
                                        String.format(Locale.US, "正在下载安装包 %.1f / %.1f MB (%d%%)", doneMb, totalMb, pct)
                                    } else {
                                        String.format(Locale.US, "正在下载安装包 %.1f MB…", doneMb)
                                    }
                                    scope.launch(Dispatchers.Main) { statusText = msg }
                                }
                                withContext(Dispatchers.Main) {
                                    downloading = false
                                    result.onSuccess { file ->
                                        downloadedApk = file
                                        triggerApkInstall(file)
                                    }.onFailure { err ->
                                        statusText = "应用内下载失败（${err.message ?: "网络异常"}），可点击右侧改用浏览器下载"
                                    }
                                }
                            }
                        },
                    ) {
                        Text(
                            text = when {
                                downloading -> "下载中…"
                                readyFile != null -> "立即安装 v$latestVersion"
                                else -> "应用内下载并安装"
                            },
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }

                    Button(
                        shape = IosSquircleShape(99.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = spec.secondaryCtaBg,
                            contentColor = spec.secondaryCtaFg,
                        ),
                        onClick = {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(downloadUrl)))
                        },
                    ) {
                        Text("浏览器下载", maxLines = 1, softWrap = false)
                    }
                }
            }
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .iosLiquidGlass(
                    cornerRadius = 20.dp,
                    tintAlpha = if (isLight) 0.82f else 0.40f,
                    elevation = if (isLight) 10.dp else 8.dp,
                    isLight = isLight,
                )
                .padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("系统原生播控识别与硬件状态", color = spec.foregroundInk, fontSize = 15.5.sp, fontWeight = FontWeight.Bold)
            Text("识别系统：${oemProfile.romName}", color = spec.foregroundInk, fontSize = 13.sp)
            Text("支持特性：${oemProfile.nativeFeature}", color = spec.secondaryInk, fontSize = 12.5.sp)
            Text("当前音频输出：$audioOut · Media3 MediaLibraryService 已注册", color = spec.secondaryInk, fontSize = 12.sp)
            Text(oemProfile.keepAliveHint, color = spec.mutedInk, fontSize = 11.5.sp, lineHeight = 17.sp)
            if (!notifGranted || !batteryOk) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (!notifGranted) {
                        Button(
                            onClick = { OemMediaCompat.openNotificationSettings(context) },
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                        ) { Text("开启通知/灵动岛", fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, softWrap = false) }
                    }
                    if (!batteryOk) {
                        Button(
                            onClick = { OemMediaCompat.openBatteryOptimizationSettings(context) },
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg),
                        ) { Text("允许后台保活（防息屏中断）", fontSize = 12.sp, maxLines = 1, softWrap = false) }
                    }
                }
            }
        }
    }
}
