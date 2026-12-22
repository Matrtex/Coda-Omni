// Android 原生 Jetpack Compose 平台账号登录弹窗：支持多渠道扫码自动轮询、手机验证码与 Cookie 凭据（深浅统一液态玻璃）。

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
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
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
    isLight: Boolean = false,
    onDismiss: () -> Unit,
    onLoggedIn: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)
    val uriHandler = androidx.compose.ui.platform.LocalUriHandler.current
    val defaultMode = remember(platform.sourceId) {
        when {
            platform.supportsWebLogin -> "web"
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

    val fieldColors = OutlinedTextFieldDefaults.colors(
        focusedTextColor = spec.foregroundInk,
        unfocusedTextColor = spec.foregroundInk,
        focusedContainerColor = spec.inputBg,
        unfocusedContainerColor = spec.inputBg,
        focusedBorderColor = spec.inputFocusBorder,
        unfocusedBorderColor = spec.inputBorder,
        cursorColor = spec.foregroundInk,
        focusedPlaceholderColor = spec.mutedInk,
        unfocusedPlaceholderColor = spec.mutedInk,
    )

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = IosSquircleShape(24.dp),
        containerColor = if (isLight) Color(0xFFFDFDFF) else Color(0xFF141519),
        titleContentColor = spec.foregroundInk,
        textContentColor = spec.foregroundInk,
        title = { Text("登录 ${platform.name}", fontWeight = FontWeight.Bold, fontSize = 18.sp) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    if (platform.supportsWebLogin) {
                        ModeChip(if (platform.sourceId == "itunes") "Apple 官方页" else "官方登录", mode == "web", spec) { mode = "web" }
                    }
                    if (platform.supportsQr) {
                        ModeChip("扫码", mode == "qr", spec) { mode = "qr" }
                    }
                    if (platform.supportsSms) {
                        ModeChip("短信", mode == "sms", spec) { mode = "sms" }
                    }
                    if (!platform.supportsWebLogin && (platform.supportsCookie || (!platform.supportsQr && !platform.supportsSms))) {
                        ModeChip("Cookie", mode == "cookie", spec) { mode = "cookie" }
                    }
                }

                when (mode) {
                    "web" -> {
                        Text(
                            "1. 在系统浏览器打开 Apple 官方页面登录您的 Apple ID，登录后复制 media-user-token 粘贴至下方即可同步 iCloud 资料库。",
                            fontSize = 12.sp,
                            color = spec.secondaryInk,
                        )
                        Button(
                            onClick = { uriHandler.openUri(platform.webLoginUrl ?: "https://music.apple.com/cn/login") },
                            modifier = Modifier.fillMaxWidth(),
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = spec.primaryCtaBg,
                                contentColor = spec.primaryCtaFg,
                            ),
                        ) { Text("打开 Apple Music 官方登录页", fontWeight = FontWeight.SemiBold) }
                        OutlinedTextField(
                            value = cookieInput,
                            onValueChange = { cookieInput = it },
                            placeholder = { Text("粘贴 media-user-token 或完整 Cookie…") },
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(96.dp),
                            shape = IosSquircleShape(14.dp),
                            colors = fieldColors,
                        )
                        Button(
                            onClick = {
                                scope.launch {
                                    val nick = bridge.cookieLogin(platform.sourceId, cookieInput)
                                    if (nick != null) onLoggedIn(nick) else errorMsg = "Apple Music 令牌无效或已过期"
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = spec.primaryCtaBg,
                                contentColor = spec.primaryCtaFg,
                            ),
                        ) { Text("验证并同步 Apple 资料库", fontWeight = FontWeight.SemiBold) }
                    }

                    "qr" -> {
                        if (platform.qrChannels.size > 1) {
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                platform.qrChannels.forEach { ch ->
                                    ModeChip(ch.label, selectedChannel == ch.id, spec) { selectedChannel = ch.id }
                                }
                            }
                        }
                        Box(
                            modifier = Modifier
                                .size(196.dp)
                                .align(Alignment.CenterHorizontally)
                                .clip(IosSquircleShape(18.dp))
                                .background(Color.White)
                                .padding(10.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (qrBitmap != null) {
                                Image(bitmap = qrBitmap!!, contentDescription = "登录二维码", modifier = Modifier.size(176.dp))
                            } else {
                                CircularProgressIndicator(color = Color(0xFF141518))
                            }
                        }
                        Text(qrStatus, fontSize = 12.5.sp, color = spec.secondaryInk)
                        TextButton(onClick = { qrReloadToken++ }) {
                            Text("刷新二维码", color = spec.foregroundInk, fontWeight = FontWeight.SemiBold)
                        }
                    }

                    "sms" -> {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            OutlinedTextField(
                                value = countryCode,
                                onValueChange = { countryCode = it },
                                modifier = Modifier.width(66.dp),
                                singleLine = true,
                                shape = IosSquircleShape(14.dp),
                                colors = fieldColors,
                            )
                            OutlinedTextField(
                                value = phone,
                                onValueChange = { phone = it },
                                placeholder = { Text("手机号") },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                                shape = IosSquircleShape(14.dp),
                                colors = fieldColors,
                            )
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                            OutlinedTextField(
                                value = smsCode,
                                onValueChange = { smsCode = it },
                                placeholder = { Text("验证码") },
                                modifier = Modifier.weight(1f),
                                singleLine = true,
                                shape = IosSquircleShape(14.dp),
                                colors = fieldColors,
                            )
                            Button(
                                onClick = {
                                    scope.launch {
                                        val ok = bridge.sendSmsCode(platform.sourceId, phone, countryCode)
                                        errorMsg = if (ok) "验证码已发送" else "发送失败"
                                    }
                                },
                                shape = IosSquircleShape(99.dp),
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = spec.secondaryCtaBg,
                                    contentColor = spec.secondaryCtaFg,
                                ),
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
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = spec.primaryCtaBg,
                                contentColor = spec.primaryCtaFg,
                            ),
                        ) { Text("验证并登录", fontWeight = FontWeight.SemiBold) }
                    }

                    else -> {
                        OutlinedTextField(
                            value = cookieInput,
                            onValueChange = { cookieInput = it },
                            placeholder = { Text("粘贴完整 Cookie 字符串…") },
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(110.dp),
                            shape = IosSquircleShape(14.dp),
                            colors = fieldColors,
                        )
                        Button(
                            onClick = {
                                scope.launch {
                                    val nick = bridge.cookieLogin(platform.sourceId, cookieInput)
                                    if (nick != null) onLoggedIn(nick) else errorMsg = "Cookie 校验未通过"
                                }
                            },
                            modifier = Modifier.fillMaxWidth(),
                            shape = IosSquircleShape(99.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = spec.primaryCtaBg,
                                contentColor = spec.primaryCtaFg,
                            ),
                        ) { Text("保存凭据并登录", fontWeight = FontWeight.SemiBold) }
                    }
                }

                if (errorMsg.isNotBlank()) {
                    Spacer(modifier = Modifier.height(2.dp))
                    Text(errorMsg, color = Color(0xFFEF4444), fontSize = 12.sp)
                }
            }
        },
        confirmButton = {
            TextButton(onClick = onDismiss) { Text("关闭", color = spec.secondaryInk) }
        },
    )
}

@Composable
private fun ModeChip(
    label: String,
    active: Boolean,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    Button(
        onClick = onClick,
        shape = IosSquircleShape(99.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = if (active) spec.primaryCtaBg else spec.secondaryCtaBg,
            contentColor = if (active) spec.primaryCtaFg else spec.secondaryCtaFg,
        ),
    ) {
        Text(label, fontSize = 11.5.sp, fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal)
    }
}

private fun decodeBase64Image(base64: String): ImageBitmap? = runCatching {
    val bytes = Base64.decode(base64, Base64.DEFAULT)
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
}.getOrNull()
