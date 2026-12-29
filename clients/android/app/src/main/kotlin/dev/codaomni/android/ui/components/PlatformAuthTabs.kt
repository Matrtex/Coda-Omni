// Android 平台账号弹窗表单分页组件：手机号验证码登录、账号密码登录、一键快捷跳转与 Cookie 导入按钮封装。

package dev.codaomni.android.ui.components

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel
import dev.codaomni.shared.PluginWebAuthorization
import dev.codaomni.shared.TwoFactorChallengeModel

internal data class AuthModeOption(val id: String, val label: String)

private val unsupportedLoginHint = Regex(
    """F\s*12|控制台|开发者工具|执行命令|提取命令|脚本|console|devtools|document\s*\.\s*cookie|javascript:""",
    RegexOption.IGNORE_CASE,
)

private val domesticSmsNumber = Regex("1[3-9][0-9]{9}")
private val smsCodePattern = Regex("[0-9]{4,6}")
private val twoFactorCodePattern = Regex("[0-9]{4,8}")

internal fun normalizeSmsPhone(input: String): String {
    val cleaned = input.filterNot { it.isWhitespace() || it == '-' || it == '(' || it == ')' }
    val stripped = Regex("""^(?:\+86|0086|86)(?=1[0-9]{10}$)""").replace(cleaned, "")
    return stripped
}

@Composable
internal fun SmsLoginTabContent(
    phone: String,
    onPhoneChange: (String) -> Unit,
    smsCode: String,
    onSmsCodeChange: (String) -> Unit,
    smsCooldown: Int,
    busy: Boolean,
    spec: LiquidGlassSpec,
    fieldColors: TextFieldColors,
    onSendCode: () -> Unit,
    onSubmit: () -> Unit,
) {
    val validNumber = domesticSmsNumber.matches(normalizeSmsPhone(phone))
    val validCode = smsCodePattern.matches(smsCode.trim())
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        OutlinedTextField(
            value = phone,
            onValueChange = { raw ->
                val compact = raw.filterNot { it.isWhitespace() || it == '-' || it == '(' || it == ')' }
                val next = if (compact.length > 11) normalizeSmsPhone(compact) else compact
                if (next.length <= 15 && next.all { it.isDigit() || it == '+' }) {
                    onPhoneChange(next)
                }
            },
            placeholder = { Text("输入中国大陆手机号") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Phone),
            modifier = Modifier.fillMaxWidth(),
            shape = IosSquircleShape(14.dp),
            colors = fieldColors,
        )

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = smsCode,
                onValueChange = { onSmsCodeChange(it.trim().take(8)) },
                placeholder = { Text("输入短信验证码") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )
            SecondaryAuthActionPill(
                text = if (smsCooldown > 0) "%02d:%02d".format(smsCooldown / 60, smsCooldown % 60) else "获取验证码",
                enabled = smsCooldown == 0 && validNumber && !busy,
                spec = spec,
                modifier = Modifier.fillMaxWidth(),
                onClick = onSendCode,
            )
        }

        PrimaryAuthActionPill(
            text = if (busy) "正在验证…" else "验证并登录",
            enabled = !busy && validNumber && validCode,
            spec = spec,
            onClick = onSubmit,
        )
    }
}

@Composable
internal fun PasswordLoginTabContent(
    platform: PlatformAccountModel,
    countryCode: String,
    onCountryCodeChange: (String) -> Unit,
    accountInput: String,
    onAccountChange: (String) -> Unit,
    passwordInput: String,
    onPasswordChange: (String) -> Unit,
    passwordVisible: Boolean,
    onTogglePasswordVisible: () -> Unit,
    twoFactorChallenge: TwoFactorChallengeModel? = null,
    twoFactorCode: String = "",
    onTwoFactorCodeChange: (String) -> Unit = {},
    twoFactorCooldown: Int = 0,
    onSendTwoFactorCode: (channel: String?, targetId: String?, action: String) -> Unit = { _, _, _ -> },
    onResetTwoFactor: () -> Unit = {},
    busy: Boolean,
    spec: LiquidGlassSpec,
    fieldColors: TextFieldColors,
    onSubmit: () -> Unit,
) {
    val inTwoFactor = twoFactorChallenge != null
    val accountKind = platform.passwordAccountKind?.lowercase()
    val showCountryCode = !inTwoFactor && !accountInput.contains('@') && when {
        platform.requiresCountryCode == false -> false
        accountKind == "email" || accountKind == "account" -> false
        platform.requiresCountryCode == true || accountKind == "phone" -> true
        platform.supportsTwoStep && !platform.supportsSms -> false
        else -> true
    }
    val accountPlaceholder = when (accountKind) {
        "email" -> "邮箱"
        "account" -> "邮箱 / 账号"
        else -> if (!showCountryCode && !inTwoFactor) "邮箱 / 账号" else "手机号 / 邮箱"
    }
    val validTwoFactorCode = twoFactorCodePattern.matches(twoFactorCode.trim())
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (showCountryCode) {
                OutlinedTextField(
                    value = countryCode,
                    onValueChange = { onCountryCodeChange(it.filter(Char::isDigit).take(4)) },
                    prefix = { Text("+", color = spec.mutedInk) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier = Modifier.width(82.dp),
                    shape = IosSquircleShape(14.dp),
                    colors = fieldColors,
                )
            }
            OutlinedTextField(
                value = accountInput,
                onValueChange = onAccountChange,
                enabled = !inTwoFactor && !busy,
                placeholder = { Text(accountPlaceholder) },
                singleLine = true,
                modifier = Modifier.weight(1f),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )
        }

        if (inTwoFactor) {
            OutlinedTextField(
                value = twoFactorCode,
                onValueChange = { onTwoFactorCodeChange(it.filter(Char::isDigit).take(8)) },
                enabled = !busy,
                placeholder = { Text("输入 4 至 8 位双重认证验证码") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )

            TwoFactorChannelControls(
                challenge = twoFactorChallenge,
                cooldownSec = twoFactorCooldown,
                busy = busy,
                spec = spec,
                onSendCode = onSendTwoFactorCode,
                onResetTwoFactor = onResetTwoFactor,
            )

            PrimaryAuthActionPill(
                text = if (busy) "正在验证…" else "验证并登录",
                enabled = !busy && validTwoFactorCode,
                spec = spec,
                onClick = onSubmit,
            )
        } else {
            OutlinedTextField(
                value = passwordInput,
                onValueChange = onPasswordChange,
                enabled = !busy,
                placeholder = { Text("输入账号密码") },
                singleLine = true,
                visualTransformation = if (passwordVisible) VisualTransformation.None else PasswordVisualTransformation(),
                trailingIcon = {
                    LiquidGlassOrbButton(32.dp, onTogglePasswordVisible, isLight = spec.isLight, touchSize = 48.dp) {
                        Icon(
                            imageVector = if (passwordVisible) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                            contentDescription = "显示密码",
                            tint = spec.mutedInk,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                },
                modifier = Modifier.fillMaxWidth(),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )

            Text(
                text = "仅在信任当前验证来源时提交账号密码。",
                color = spec.mutedInk,
                fontSize = 11.sp,
            )

            PrimaryAuthActionPill(
                text = if (busy) "正在登录…" else "账号密码登录",
                enabled = !busy && accountInput.isNotBlank() && passwordInput.isNotEmpty(),
                spec = spec,
                onClick = onSubmit,
            )
        }
    }
}

@Composable
internal fun WebOrCookieLoginTabContent(
    platform: PlatformAccountModel,
    isWebMode: Boolean,
    cookieInput: String,
    onCookieChange: (String) -> Unit,
    busy: Boolean,
    spec: LiquidGlassSpec,
    fieldColors: TextFieldColors,
    onQuickJump: () -> Unit,
    onAuthorize: () -> Unit,
    onPasteClipboard: () -> Unit,
    onSubmitCookie: () -> Unit,
) {
    val authorizationUrl = platform.webLoginAuthorizeUrl.takeIf { isWebMode }
    val origin = remember(authorizationUrl) { PluginWebAuthorization.originOf(authorizationUrl) }
    val manualHint = remember(platform, isWebMode) {
        platform.webLoginHint?.trim()?.takeIf { isWebMode && it.isNotEmpty() && !unsupportedLoginHint.containsMatchIn(it) }
    }
    var manual by remember(platform, authorizationUrl) { mutableStateOf(authorizationUrl == null) }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (authorizationUrl != null) {
            Text(
                text = if (origin == null) "插件授权地址无效，请检查插件配置" else
                    "请确认信任插件的授权页 $origin。完成登录并同意授权后，窗口将自动关闭并验证账号。",
                color = spec.secondaryInk,
                fontSize = 12.sp,
                lineHeight = 18.sp,
            )
            PrimaryAuthActionPill(
                text = if (busy) "验证中…" else platform.loginButtonLabel ?: "授权登录 ${platform.name}",
                enabled = origin != null && !busy,
                spec = spec,
                onClick = onAuthorize,
            )
            SecondaryAuthActionPill(
                text = if (manual) "收起手动登录" else "已有凭据？手动登录",
                spec = spec,
                enabled = !busy,
                onClick = { manual = !manual },
            )
            if (!manual) return@Column
        }
        if (authorizationUrl == null || manualHint != null) {
            Text(
                text = manualHint ?: "如已获得登录凭据，可在下方粘贴并验证。请仅向信任的插件授权。",
                color = spec.secondaryInk,
                fontSize = 12.sp,
                lineHeight = 18.sp,
            )
        }
        if (isWebMode && PluginWebAuthorization.originOf(platform.webLoginUrl) != null) {
            SecondaryAuthActionPill(
                text = PlatformAuthHelpers.quickJumpButtonLabel(platform, hasQrUrl = false),
                icon = Icons.AutoMirrored.Rounded.OpenInNew,
                enabled = !busy,
                spec = spec,
                onClick = onQuickJump,
            )
        }
        val tokenPlaceholder = platform.webLoginTokenLabel?.takeIf { it.isNotBlank() }?.let { "粘贴 $it…" }
            ?: "粘贴完整 Cookie 或令牌凭据…"
        OutlinedTextField(
            value = cookieInput,
            onValueChange = onCookieChange,
            placeholder = { Text(tokenPlaceholder) },
            modifier = Modifier.fillMaxWidth().height(98.dp),
            shape = IosSquircleShape(14.dp),
            colors = fieldColors,
        )

        Column(modifier = Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            SecondaryAuthActionPill(
                modifier = Modifier.fillMaxWidth(),
                text = "粘贴剪贴板",
                icon = Icons.Rounded.ContentPaste,
                enabled = !busy,
                spec = spec,
                onClick = onPasteClipboard,
            )
            PrimaryAuthActionPill(
                text = if (busy) "校验中…" else "验证并登录",
                enabled = !busy && cookieInput.isNotBlank(),
                spec = spec,
                onClick = onSubmitCookie,
            )
        }
    }
}

@Composable
internal fun AuthSegmentedBar(
    options: List<AuthModeOption>,
    selectedId: String,
    spec: LiquidGlassSpec,
    onSelect: (String) -> Unit,
) {
    IndexSegments(options.map { it.label }, options.indexOfFirst { it.id == selectedId }, spec,
        Modifier.fillMaxWidth()) { onSelect(options[it].id) }
}

@Composable
internal fun PrimaryAuthActionPill(
    text: String,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    onClick: () -> Unit,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .iosTactileClickable(enabled = enabled, onClick = onClick)
            .clip(IosSquircleShape(13.dp))
            .background(spec.platformAccent.copy(alpha = if (enabled) 1f else .45f))
            .drawWithContent {
                drawContent()
                drawLine(Color.White.copy(.32f), Offset.Zero, Offset(size.width, 0f), 1.4.dp.toPx())
            }
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = Color.White, modifier = Modifier.size(16.dp))
            Spacer(modifier = Modifier.width(6.dp))
        }
        Text(
            text = text,
            color = Color.White,
            fontSize = 13.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
internal fun SecondaryAuthActionPill(
    text: String,
    spec: LiquidGlassSpec,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    onClick: () -> Unit,
) {
    Row(
        modifier = modifier
            .heightIn(min = 48.dp)
            .iosTactileClickable(enabled = enabled, onClick = onClick)
            .clip(IosSquircleShape(13.dp))
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = if (enabled) spec.foregroundInk else spec.mutedInk, modifier = Modifier.size(15.dp))
            Spacer(modifier = Modifier.width(5.dp))
        }
        Text(
            text = text,
            color = if (enabled) spec.foregroundInk else spec.mutedInk,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
