// Android 液态玻璃全屏登录弹窗：零闪现固定高二维码舞台、相册保存、手机号短信、账号密码、官方网页与 Cookie 登录。

package dev.codaomni.android.ui.components

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import dev.codaomni.android.LocalPane
import dev.codaomni.shared.BridgeApiClient
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginWebAuthorization
import dev.codaomni.shared.TwoFactorChallengeModel
import dev.codaomni.shared.cancelQrLogin
import dev.codaomni.shared.cookieLogin
import dev.codaomni.shared.createQrLogin
import dev.codaomni.shared.passwordLogin
import dev.codaomni.shared.pollQrLogin
import dev.codaomni.shared.sendSmsCodeDetailed
import dev.codaomni.shared.sendTwoFactorCode
import dev.codaomni.shared.smsLoginDetailed
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private data class QrStageState(
    val loading: Boolean = true,
    val rendered: RenderedQrBitmap? = null,
    val qrUrl: String? = null,
    val status: String = "正在生成高清二维码…",
    val expired: Boolean = false,
)

@Composable
fun PlatformAuthDialog(
    bridge: BridgeApiClient,
    platform: PlatformAccountModel,
    isLight: Boolean = false,
    onDismiss: () -> Unit,
    onLoggedIn: (String) -> Unit,
) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val uriHandler = LocalUriHandler.current
    val scope = rememberCoroutineScope()
    val spec = LiquidGlassSpec.of(isLight)

    val modeOptions = remember(platform) {
        buildList {
            if (platform.supportsQr) add(AuthModeOption("qr", "扫码/快捷"))
            if (platform.supportsSms) add(AuthModeOption("sms", "手机号"))
            if (platform.supportsPassword) add(AuthModeOption("password", "账号密码"))
            if (platform.supportsWebLogin) {
                add(AuthModeOption("web", platform.webLoginTitle?.takeIf { it.isNotBlank() } ?: "官方登录"))
            }
            if (platform.supportsCookie && !platform.supportsWebLogin) {
                add(AuthModeOption("cookie", "Cookie"))
            }
        }.ifEmpty { listOf(AuthModeOption("cookie", "Cookie")) }
    }

    var mode by remember(platform) {
        mutableStateOf(if (platform.webLoginAuthorizeUrl != null && platform.supportsWebLogin) "web" else modeOptions.first().id)
    }
    var authorization by remember(platform) { mutableStateOf<PluginWebAuthorization?>(null) }
    var selectedChannel by remember(platform.sourceId) { mutableStateOf(platform.qrChannels.firstOrNull()?.id.orEmpty()) }
    var qrReloadToken by remember { mutableIntStateOf(0) }
    var qrStage by remember { mutableStateOf(QrStageState()) }

    var countryCode by remember { mutableStateOf("86") }
    var phone by remember { mutableStateOf("") }
    var smsCode by remember { mutableStateOf("") }
    var smsCooldown by remember { mutableIntStateOf(0) }
    var accountInput by remember { mutableStateOf("") }
    var passwordInput by remember { mutableStateOf("") }
    var passwordVisible by remember { mutableStateOf(false) }
    var twoFactorChallenge by remember(platform.sourceId) { mutableStateOf<TwoFactorChallengeModel?>(null) }
    var twoFactorCode by remember(platform.sourceId) { mutableStateOf("") }
    var twoFactorCooldown by remember(platform.sourceId) { mutableIntStateOf(0) }
    var cookieInput by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var noticeMsg by remember { mutableStateOf("") }
    var noticeIsError by remember { mutableStateOf(false) }

    fun verifyCredential(credential: String, request: PluginWebAuthorization? = null) {
        if (busy) return
        busy = true
        noticeMsg = ""
        scope.launch {
            try {
                val nick = bridge.cookieLogin(platform.sourceId, credential, request)
                if (nick != null) onLoggedIn(nick)
                else {
                    noticeMsg = "凭据校验未通过，请重新登录"
                    noticeIsError = true
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (_: Exception) {
                noticeMsg = "无法验证登录，请检查网络和插件状态"
                noticeIsError = true
            } finally {
                busy = false
            }
        }
    }

    LaunchedEffect(smsCooldown) {
        if (smsCooldown > 0) {
            delay(1000L)
            smsCooldown -= 1
        }
    }

    LaunchedEffect(twoFactorCooldown) {
        if (twoFactorCooldown > 0) {
            delay(1000L)
            twoFactorCooldown -= 1
        }
    }

    // 二维码生成与后台线程位图编码完全合批为单次原子状态切换，彻底杜绝加载瞬间白屏闪现
    LaunchedEffect(platform.sourceId, mode, selectedChannel, qrReloadToken) {
        if (mode != "qr") return@LaunchedEffect
        noticeMsg = ""
        noticeIsError = false
        qrStage = QrStageState(loading = true, status = "正在生成高清二维码…")
        val res = bridge.createQrLogin(platform.sourceId, selectedChannel.ifBlank { null })
        if (res == null || res.key.isBlank()) {
            qrStage = QrStageState(loading = false, status = "二维码获取失败，请检查网络后刷新", expired = true)
            return@LaunchedEffect
        }
        var confirmed = false
        try {
            val rendered = PlatformAuthHelpers.buildQrBitmap(res.imageBase64, res.url)
            qrStage = QrStageState(
                loading = false,
                rendered = rendered,
                qrUrl = res.url,
                status = res.prompt ?: "请使用对应平台手机 App 扫描二维码",
                expired = rendered == null,
            )
            while (true) {
                delay(1500L)
                val poll = bridge.pollQrLogin(platform.sourceId, res.key) ?: run {
                    qrStage = qrStage.copy(status = "确认失败，请检查连接后刷新", expired = true)
                    return@LaunchedEffect
                }
                when (poll.status) {
                    "scanned" -> qrStage = qrStage.copy(status = poll.message ?: "已扫码，请在手机端点击确认登录")
                    "expired" -> {
                        qrStage = qrStage.copy(status = poll.message ?: "二维码已过期，请点击刷新", expired = true)
                        break
                    }
                    "confirmed" -> {
                        confirmed = true
                        onLoggedIn(poll.nickname ?: "已认证听友")
                        return@LaunchedEffect
                    }
                    "error", "cancelled" -> {
                        qrStage = qrStage.copy(expired = true, status = "授权未完成，请刷新")
                        noticeMsg = poll.message ?: "扫码异常，请刷新重试"
                        noticeIsError = true
                        break
                    }
                }
            }
        } finally {
            if (!confirmed) withContext(NonCancellable) { bridge.cancelQrLogin(platform.sourceId, res.key) }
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

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = if (isLight) 0.36f else 0.62f))
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = onDismiss,
                )
                .windowInsetsPadding(LocalPane.current.margins)
                .safeDrawingPadding()
                .padding(horizontal = 16.dp, vertical = 20.dp),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                modifier = Modifier
                    .widthIn(max = 420.dp)
                    .fillMaxWidth()
                    .iosLiquidGlass(
                        cornerRadius = 28.dp,
                        tintAlpha = if (isLight) 0.94f else 0.88f,
                        elevation = 24.dp,
                        isLight = isLight,
                    )
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                        onClick = {},
                    )
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 20.dp, vertical = 20.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                // 1. 顶部平台身份头栏
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    PlatformLogoIcon(
                        sourceId = platform.sourceId,
                        name = platform.name,
                        size = 42.dp,
                        radius = 11.dp,
                        iconUrl = platform.iconUrl,
                        brandColorHex = platform.brandColor,
                        glyph = platform.glyph,
                    )
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = "登录 ${platform.name}",
                            color = spec.foregroundInk,
                            fontSize = 18.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = if (bridge.remoteBridgeOnline) "凭据将交给当前连接的 Bridge 验证" else "凭据由本机插件验证，用于同步个人歌单",
                            color = spec.secondaryInk,
                            fontSize = 12.sp,
                            lineHeight = 17.sp,
                        )
                    }
                    Box(
                        modifier = Modifier
                            .size(48.dp)
                            .clickable(onClick = onDismiss)
                            .padding(8.dp)
                            .clip(CircleShape)
                            .background(spec.secondaryCtaBg),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(Icons.Rounded.Close, contentDescription = "关闭", tint = spec.foregroundInk, modifier = Modifier.size(17.dp))
                    }
                }

                // 2. 液态玻璃紧凑分段切换栏
                if (modeOptions.size > 1) {
                    AuthSegmentedBar(
                        options = modeOptions,
                        selectedId = mode,
                        spec = spec,
                        onSelect = { next ->
                            mode = next
                            twoFactorChallenge = null
                            twoFactorCode = ""
                            twoFactorCooldown = 0
                            noticeMsg = ""
                            noticeIsError = false
                        },
                    )
                }

                // 3. 登录主体内容区
                when (mode) {
                    "qr" -> {
                        if (platform.qrChannels.size > 1) {
                            AuthSegmentedBar(
                                options = platform.qrChannels.map { AuthModeOption(it.id, it.label) },
                                selectedId = selectedChannel,
                                spec = spec,
                                onSelect = { selectedChannel = it },
                            )
                        }

                        // 固定尺寸零重排二维码卡片，彻底根除加载闪现
                        Box(
                            modifier = Modifier
                                .size(214.dp)
                                .align(Alignment.CenterHorizontally)
                                .clip(IosSquircleShape(22.dp))
                                .background(Color.White)
                                .border(1.dp, Color.Black.copy(alpha = 0.06f), IosSquircleShape(22.dp))
                                .padding(12.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Crossfade(
                                targetState = qrStage.rendered,
                                animationSpec = tween(180),
                                label = "qrFade",
                            ) { rendered ->
                                if (rendered != null) {
                                    Image(
                                        bitmap = rendered.compose,
                                        contentDescription = "登录二维码",
                                        filterQuality = FilterQuality.None,
                                        modifier = Modifier.size(190.dp),
                                    )
                                } else if (qrStage.loading) {
                                    CircularProgressIndicator(
                                        color = Color(0xFF141518),
                                        strokeWidth = 2.4.dp,
                                        modifier = Modifier.size(28.dp),
                                    )
                                } else {
                                    Text("二维码已失效", color = Color(0xFF6B7280), fontSize = 13.sp, fontWeight = FontWeight.Medium)
                                }
                            }
                        }

                        Text(
                            text = qrStage.status,
                            color = spec.secondaryInk,
                            fontSize = 12.5.sp,
                            textAlign = TextAlign.Center,
                            minLines = 2,
                            maxLines = 2,
                            modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                        )

                        // 一键保存二维码并打开官方授权链接
                        PrimaryAuthActionPill(
                            text = PlatformAuthHelpers.quickJumpButtonLabel(platform, !qrStage.qrUrl.isNullOrBlank()),
                            icon = Icons.AutoMirrored.Rounded.OpenInNew,
                            enabled = !qrStage.loading,
                            spec = spec,
                            onClick = {
                                scope.launch {
                                    val raw = qrStage.rendered?.raw
                                    if (raw != null) {
                                        PlatformAuthHelpers.saveQrToGallery(context, raw, platform.sourceId)
                                    }
                                    noticeMsg = PlatformAuthHelpers.launchOfficialUrl(
                                        context = context,
                                        qrUrl = qrStage.qrUrl,
                                        webLoginUrl = platform.webLoginUrl,
                                    )
                                    noticeIsError = false
                                }
                            },
                        )

                        Column(
                            modifier = Modifier.fillMaxWidth(),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            SecondaryAuthActionPill(
                                text = "保存二维码",
                                icon = Icons.Rounded.Download,
                                enabled = qrStage.rendered != null,
                                spec = spec,
                                modifier = Modifier.fillMaxWidth(),
                                onClick = {
                                    val raw = qrStage.rendered?.raw ?: return@SecondaryAuthActionPill
                                    scope.launch {
                                        val ok = PlatformAuthHelpers.saveQrToGallery(context, raw, platform.sourceId)
                                        noticeMsg = if (ok) "二维码已保存到系统相册（Pictures/CodaOmni）" else "保存二维码失败"
                                        noticeIsError = !ok
                                    }
                                },
                            )
                            SecondaryAuthActionPill(
                                text = if (qrStage.expired) "重新生成" else "刷新二维码",
                                icon = Icons.Rounded.Refresh,
                                enabled = true,
                                spec = spec,
                                modifier = Modifier.fillMaxWidth(),
                                onClick = { qrReloadToken += 1 },
                            )
                        }
                    }

                    "sms" -> SmsLoginTabContent(
                        phone = phone,
                        onPhoneChange = { phone = it },
                        smsCode = smsCode,
                        onSmsCodeChange = { smsCode = it },
                        smsCooldown = smsCooldown,
                        busy = busy,
                        spec = spec,
                        fieldColors = fieldColors,
                        onSendCode = {
                            scope.launch {
                                busy = true
                                val res = bridge.sendSmsCodeDetailed(platform.sourceId, phone, countryCode = "86")
                                noticeMsg = res.message
                                noticeIsError = !res.ok
                                if (res.ok) smsCooldown = 60
                                busy = false
                            }
                        },
                        onSubmit = {
                            scope.launch {
                                busy = true
                                val res = bridge.smsLoginDetailed(platform.sourceId, phone, smsCode, countryCode = "86")
                                busy = false
                                if (res.ok) onLoggedIn(res.nickname ?: "已认证听友")
                                else {
                                    noticeMsg = res.message
                                    noticeIsError = true
                                }
                            }
                        },
                    )

                    "password" -> PasswordLoginTabContent(
                        platform = platform,
                        countryCode = countryCode,
                        onCountryCodeChange = { countryCode = it },
                        accountInput = accountInput,
                        onAccountChange = { accountInput = it },
                        passwordInput = passwordInput,
                        onPasswordChange = { passwordInput = it },
                        passwordVisible = passwordVisible,
                        onTogglePasswordVisible = { passwordVisible = !passwordVisible },
                        twoFactorChallenge = twoFactorChallenge,
                        twoFactorCode = twoFactorCode,
                        onTwoFactorCodeChange = { twoFactorCode = it },
                        twoFactorCooldown = twoFactorCooldown,
                        onSendTwoFactorCode = { channel, targetId, action ->
                            val ch = twoFactorChallenge ?: return@PasswordLoginTabContent
                            scope.launch {
                                busy = true
                                val res = bridge.sendTwoFactorCode(platform.sourceId, ch.pendingToken, channel, targetId, action)
                                busy = false
                                val upd = reduceTwoFactorResult(twoFactorChallenge, twoFactorCode, twoFactorCooldown, res, false)
                                twoFactorChallenge = upd.challenge
                                twoFactorCode = upd.code
                                twoFactorCooldown = upd.cooldownSec
                                noticeMsg = upd.noticeMsg
                                noticeIsError = upd.noticeIsError
                            }
                        },
                        onResetTwoFactor = {
                            twoFactorChallenge = null; twoFactorCode = ""; twoFactorCooldown = 0
                            noticeMsg = ""; noticeIsError = false
                        },
                        busy = busy,
                        spec = spec,
                        fieldColors = fieldColors,
                        onSubmit = {
                            scope.launch {
                                busy = true
                                val active = twoFactorChallenge
                                val res = bridge.passwordLogin(
                                    platform.sourceId, accountInput, passwordInput, countryCode,
                                    pendingToken = active?.pendingToken, twoFactorCode = if (active != null) twoFactorCode else null,
                                )
                                busy = false
                                val upd = reduceTwoFactorResult(twoFactorChallenge, twoFactorCode, twoFactorCooldown, res, true)
                                if (upd.loggedInNickname != null) onLoggedIn(upd.loggedInNickname)
                                else {
                                    twoFactorChallenge = upd.challenge
                                    twoFactorCode = upd.code
                                    twoFactorCooldown = upd.cooldownSec
                                    noticeMsg = upd.noticeMsg
                                    noticeIsError = upd.noticeIsError
                                }
                            }
                        },
                    )

                    else -> WebOrCookieLoginTabContent(
                        platform = platform,
                        isWebMode = mode == "web",
                        cookieInput = cookieInput,
                        onCookieChange = { cookieInput = it },
                        busy = busy,
                        spec = spec,
                        fieldColors = fieldColors,
                        onQuickJump = {
                            val targetUrl = platform.webLoginUrl
                            if (targetUrl == null || PluginWebAuthorization.originOf(targetUrl) == null ||
                                runCatching { uriHandler.openUri(targetUrl) }.isFailure
                            ) {
                                noticeMsg = "无法打开插件提供的登录页，请检查网页地址或浏览器"
                                noticeIsError = true
                            }
                        },
                        onAuthorize = {
                            authorization = PluginWebAuthorization.open(bridge, platform)
                            noticeIsError = authorization == null
                            noticeMsg = if (noticeIsError) "授权地址无效，请检查插件配置" else ""
                        },
                        onPasteClipboard = {
                            clipboard.getText()?.text?.takeIf { it.isNotBlank() }?.let { cookieInput = it }
                        },
                        onSubmitCookie = { verifyCredential(cookieInput) },
                    )
                }

                if (noticeMsg.isNotBlank()) {
                    Text(
                        text = noticeMsg,
                        color = if (noticeIsError) Color(0xFFEF4444) else if (isLight) Color(0xFF15803D) else Color(0xFF4ADE80),
                        fontSize = 12.sp,
                        lineHeight = 17.sp,
                        textAlign = TextAlign.Center,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(IosSquircleShape(12.dp))
                            .background(
                                if (noticeIsError) Color(0x18EF4444) else Color(0x1822C55E),
                            )
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                    )
                }
            }
        }
    }

    authorization?.let { session ->
        PluginWebAuthDialog(session) { credential, error ->
            if (authorization !== session) return@PluginWebAuthDialog
            authorization = null
            noticeIsError = error != null
            noticeMsg = error.orEmpty()
            if (credential != null) verifyCredential(credential, session)
        }
    }
}
