// Android 原生 Jetpack Compose 设置与关于页：支持端上直连 GitHub 检查最新 APK、热刷新推荐缓存及展示 CPU ABI 与全厂商媒体识别状态。

package dev.codaomni.android.ui.screens

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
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
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.SyncLiquidGlassScroll
import dev.codaomni.android.ui.components.iosLiquidGlass
import dev.codaomni.android.ui.components.rememberPageBottomInset
import dev.codaomni.shared.BridgeApiClient
import kotlinx.coroutines.launch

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

    var checking by remember { mutableStateOf(false) }
    var statusText by remember { mutableStateOf("当前版本 v0.1.4 · 内置 7 大音乐平台端上直连引擎已就绪") }
    var latestVersion by remember { mutableStateOf("v0.1.4") }
    var downloadUrl by remember { mutableStateOf("https://github.com/Matrtex/Coda-Omni/releases") }
    var hasUpdate by remember { mutableStateOf(false) }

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
                        text = "关于 Coda-Omni ($latestVersion)",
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

            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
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
                            val info = bridge.checkAppUpdate("0.1.4", "android")
                            if (info != null) {
                                latestVersion = "v${info.latestVersion}"
                                hasUpdate = info.hasUpdate
                                downloadUrl = info.assetUrl.ifBlank { info.releaseUrl }
                                statusText = info.message
                            } else {
                                statusText = "无法连接 GitHub 发行服务，请检查网络或前往发行页查看最新 APK。"
                            }
                            checking = false
                        }
                    },
                ) {
                    Text(if (checking) "检查中…" else "检查更新", fontWeight = FontWeight.SemiBold)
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
                    Text("热更新配置")
                }
            }

            if (hasUpdate) {
                Spacer(modifier = Modifier.height(2.dp))
                Button(
                    shape = IosSquircleShape(99.dp),
                    colors = ButtonDefaults.buttonColors(
                        containerColor = Color(0xFF22C55E),
                        contentColor = Color.White,
                    ),
                    onClick = {
                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(downloadUrl)))
                    },
                ) {
                    Text("下载最新 Android 安装包 (.apk)", fontWeight = FontWeight.SemiBold)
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
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (!notifGranted) {
                        Button(
                            onClick = { OemMediaCompat.openNotificationSettings(context) },
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = spec.primaryCtaBg, contentColor = spec.primaryCtaFg),
                        ) { Text("开启通知/灵动岛", fontSize = 12.sp, fontWeight = FontWeight.SemiBold) }
                    }
                    if (!batteryOk) {
                        Button(
                            onClick = { OemMediaCompat.openBatteryOptimizationSettings(context) },
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = spec.secondaryCtaBg, contentColor = spec.secondaryCtaFg),
                        ) { Text("允许后台保活（防息屏中断）", fontSize = 12.sp) }
                    }
                }
            }
        }
    }
}
