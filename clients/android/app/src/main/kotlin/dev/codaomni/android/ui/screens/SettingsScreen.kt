// Android 原生 Jetpack Compose 设置与关于页：支持版本查看、实时检查 APK 更新与零重启音源配置热更新（深浅统一液态玻璃）。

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
import dev.codaomni.android.ui.components.CodaIcon
import dev.codaomni.android.ui.components.CodaIconKind
import dev.codaomni.android.ui.components.IosSquircleShape
import dev.codaomni.android.ui.components.LiquidGlassSpec
import dev.codaomni.android.ui.components.iosLiquidGlass
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

@Composable
fun SettingsScreen(
    bridgeBaseUrl: String,
    isLight: Boolean,
    onRefreshBridge: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    var checking by remember { mutableStateOf(false) }
    var statusText by remember { mutableStateOf("当前版本 v0.1.0 · 点击「检查更新」检测最新 APK 安装包与热更新") }
    var latestVersion by remember { mutableStateOf("v0.1.0") }
    var downloadUrl by remember { mutableStateOf("https://github.com/Matrtex/Coda-Omni/releases") }
    var hasUpdate by remember { mutableStateOf(false) }

    Column(modifier = Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(16.dp)) {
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
                        text = "Android 原生 Kotlin + Compose · 零 WebView · PolyForm Noncommercial 1.0.0",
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
                            val res = withContext(Dispatchers.IO) {
                                runCatching {
                                    val conn = URL("$bridgeBaseUrl/api/update/check?platform=android&currentVersion=0.1.0").openConnection() as HttpURLConnection
                                    conn.connectTimeout = 6000
                                    conn.readTimeout = 6000
                                    JSONObject(conn.inputStream.bufferedReader().use { it.readText() })
                                }.getOrNull()
                            }
                            if (res != null) {
                                latestVersion = "v${res.optString("latestVersion", "0.1.0")}"
                                hasUpdate = res.optBoolean("hasUpdate", false)
                                val asset = res.optString("assetUrl", "")
                                downloadUrl = if (asset.isNotBlank()) asset else res.optString("releaseUrl", downloadUrl)
                                statusText = res.optString("message", "当前已是最新版本 v0.1.0")
                            } else {
                                statusText = "无法连接更新服务，请稍后重试或前往发行页面获取最新 APK。"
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
                        scope.launch {
                            val msg = withContext(Dispatchers.IO) {
                                runCatching {
                                    val conn = URL("$bridgeBaseUrl/api/update/hot-refresh").openConnection() as HttpURLConnection
                                    conn.requestMethod = "POST"
                                    conn.connectTimeout = 5000
                                    JSONObject(conn.inputStream.bufferedReader().use { it.readText() }).optString("message")
                                }.getOrNull()
                            } ?: "已完成本地音源配置热刷新"
                            statusText = msg
                            onRefreshBridge()
                        }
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
    }
}
