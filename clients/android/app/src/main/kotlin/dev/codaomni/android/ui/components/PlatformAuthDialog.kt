// Android 原生 Jetpack Compose 平台账号登录弹窗：支持多渠道扫码自动轮询、手机验证码与 Cookie 凭据（零 WebView）。

package dev.codaomni.android.ui.components

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.cancelQrLogin
import dev.codaomni.shared.cookieLogin
import dev.codaomni.shared.createQrLogin
import dev.codaomni.shared.pollQrLogin
import dev.codaomni.shared.sendSmsCode
import dev.codaomni.shared.smsLogin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

@Composable
fun PlatformAuthDialog(
    bridge: BridgeApiClient,
    platform: PlatformAccountModel,
    onDismiss: () -> Unit,
    onLoggedIn: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val defaultMode = remember(platform.sourceId) {
        when {
            platform.supportsQr -> "qr"
            platform.supportsSms -> "sms"
            else -> "cookie"
        }
    }
    var mode by remember(platform.sourceId) { mutableStateOf(defaultMode) }
    var selectedChannel by remember(platform.sourceId) { mutableStateOf(platform.qrChannels.firstOrNull()?.id.orEmpty()) }
    var qrKey by remember { mutableStateOf("") }
    var qrBitmap by remember { mutableStateOf<ImageBitmap?>(null) }
    var qrStatus by remember { mutableStateOf("正在生成二维码…") }
    var qrReloadToken by remember { mutableStateOf(0) }
    var countryCode by remember { mutableStateOf("86") }
    var phone by remember { mutableStateOf("") }
    var smsCode by remember { mutableStateOf("") }
    var cookieInput by remember { mutableStateOf("") }
    var errorMsg by remember { mutableStateOf("") }

    DisposableEffect(platform.sourceId) {
        onDispose {
            val k = qrKey
            if (k.isNotBlank()) scope.launch { bridge.cancelQrLogin(platform.sourceId, k) }
        }
    }

    LaunchedEffect(mode, selectedChannel, qrReloadToken) {
        if (mode != "qr") return@LaunchedEffect
        errorMsg = ""
        qrBitmap = null
        qrStatus = "正在生成二维码…"
        val res = bridge.createQrLogin(platform.sourceId, selectedChannel.ifBlank { null })
        if (res == null || res.key.isBlank()) {
            qrStatus = "生成二维码失败"
            errorMsg = "请确认 Bridge 在线且插件支持扫码登录"
            return@LaunchedEffect
        }
        qrKey = res.key
        qrStatus = res.prompt ?: "请使用对应平台手机 App 扫描二维码"
        qrBitmap = res.imageBase64?.let { decodeBase64Image(it) }
        while (true) {
            delay(1500L)
            val poll = bridge.pollQrLogin(platform.sourceId, res.key) ?: continue
            when (poll.status) {
                "scanned" -> qrStatus = poll.message ?: "已扫码，请在手机端确认"
                "expired" -> {
                    qrStatus = "二维码已过期，请点击刷新"
                    break
                }
                "confirmed" -> {
                    qrKey = ""
                    onLoggedIn(poll.nickname ?: "已认证听友")
                    return@LaunchedEffect
                }
                "error" -> errorMsg = poll.message ?: "扫码异常"
            }
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = Color(0xFF1A1E2A),
        titleContentColor = Color.White,
        textContentColor = Color.White,
        title = { Text("登录 ${platform.name}", fontWeight = FontWeight.Bold, fontSize = 18.sp) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (platform.supportsQr) {
                        ModeChip("扫码", mode == "qr") { mode = "qr" }
                    }
                    if (platform.supportsSms) {
                        ModeChip("短信", mode == "sms") { mode = "sms" }
                    }
                    if (platform.supportsCookie || (!platform.supportsQr && !platform.supportsSms)) {
                        ModeChip("Cookie", mode == "cookie") { mode = "cookie" }
                    }
                }

                when (mode) {
                    "qr" -> {
                        if (platform.qrChannels.size > 1) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                platform.qrChannels.forEach { ch ->
                                    ModeChip(ch.label, selectedChannel == ch.id) { selectedChannel = ch.id }
                                }
                            }
                        }
                        Box(
                            modifier = Modifier
                                .size(196.dp)
                                .align(Alignment.CenterHorizontally)
                                .clip(RoundedCornerShape(16.dp))
                                .background(Color.White)
                                .padding(10.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (qrBitmap != null) {
                                Image(bitmap = qrBitmap!!, contentDescription = "登录二维码", modifier = Modifier.size(176.dp))
                            } else {
                                CircularProgressIndicator(color = Color(0xFFFA2D48))
                            }
                        }
                        Text(qrStatus, fontSize = 12.5.sp, color = Color.White.copy(alpha = 0.78f))
                        TextButton(onClick = { qrReloadToken++ }) { Text("刷新二维码", color = Color(0xFFFA2D48)) }
                    }

                    "sms" -> {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            OutlinedTextField(
                                value = countryCode,
                                onValueChange = { countryCode = it },
                                modifier = Modifier.width(64.dp),
                                singleLine = true,
                            )
                            OutlinedTextField(
                                value = phone,
                                onValueChange = { phone = it },
                                placeholder = { Text("手机号") },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                            )
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                            OutlinedTextField(
                                value = smsCode,
                                onValueChange = { smsCode = it },
                                placeholder = { Text("验证码") },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                            )
                            Button(
                                onClick = {
                                    scope.launch {
                                        val ok = bridge.sendSmsCode(platform.sourceId, phone, countryCode)
                                        errorMsg = if (ok) "验证码已发送" else "发送失败"
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF282E42)),
                            ) { Text("发送", fontSize = 12.sp) }
                        }
                        Button(
                            onClick = {
                                scope.launch {
                                    val nick = bridge.smsLogin(platform.sourceId, phone, smsCode, countryCode)
                                    if (nick != null) onLoggedIn(nick) else errorMsg = "短信登录失败"
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                        ) { Text("验证并登录") }
                    }

                    else -> {
                        OutlinedTextField(
                            value = cookieInput,
                            onValueChange = { cookieInput = it },
                            placeholder = { Text("粘贴完整 Cookie 字符串…") },
                            modifier = Modifier.fillMaxWidth().height(110.dp),
                        )
                        Button(
                            onClick = {
                                scope.launch {
                                    val nick = bridge.cookieLogin(platform.sourceId, cookieInput)
                                    if (nick != null) onLoggedIn(nick) else errorMsg = "Cookie 校验未通过"
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            colors = ButtonDefaults.buttonColors(containerColor = Color(0xFFFA2D48)),
                        ) { Text("保存凭据并登录") }
                    }
                }

                if (errorMsg.isNotBlank()) {
                    Spacer(modifier = Modifier.height(2.dp))
                    Text(errorMsg, color = Color(0xFFFF6B81), fontSize = 12.sp)
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("关闭", color = Color.White.copy(alpha = 0.78f)) }
        },
    )
}

@Composable
private fun ModeChip(label: String, active: Boolean, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        colors = ButtonDefaults.buttonColors(
            containerColor = if (active) Color(0xFFFA2D48) else Color(0xFF282E42),
        ),
    ) {
        Text(label, fontSize = 11.5.sp)
    }
}

private fun decodeBase64Image(base64: String): ImageBitmap? = runCatching {
    val bytes = Base64.decode(base64, Base64.DEFAULT)
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
}.getOrNull()
