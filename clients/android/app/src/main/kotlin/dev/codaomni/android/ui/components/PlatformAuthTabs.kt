// Android 平台账号弹窗表单分页组件：手机号验证码登录、账号密码登录、一键快捷跳转与 Cookie 导入按钮封装。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextFieldColors
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel

internal data class AuthModeOption(val id: String, val label: String)

@Composable
internal fun SmsLoginTabContent(
    countryCode: String,
    onCountryCodeChange: (String) -> Unit,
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
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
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
            OutlinedTextField(
                value = phone,
                onValueChange = { onPhoneChange(it.filter(Char::isDigit).take(15)) },
                placeholder = { Text("输入手机号") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Phone),
                modifier = Modifier.weight(1f),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )
        }

        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = smsCode,
                onValueChange = { onSmsCodeChange(it.trim().take(8)) },
                placeholder = { Text("输入短信验证码") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.weight(1f),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )
            SecondaryAuthActionPill(
                text = if (smsCooldown > 0) "${smsCooldown}s" else "获取验证码",
                enabled = smsCooldown == 0 && phone.length >= 6 && !busy,
                spec = spec,
                modifier = Modifier.height(54.dp),
                onClick = onSendCode,
            )
        }

        PrimaryAuthActionPill(
            text = if (busy) "正在验证…" else "验证并登录",
            enabled = !busy && phone.length >= 6 && smsCode.isNotBlank(),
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
    busy: Boolean,
    spec: LiquidGlassSpec,
    fieldColors: TextFieldColors,
    onSubmit: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!accountInput.contains('@')) {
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
                placeholder = { Text("手机号 / 账号") },
                singleLine = true,
                modifier = Modifier.weight(1f),
                shape = IosSquircleShape(14.dp),
                colors = fieldColors,
            )
        }

        OutlinedTextField(
            value = passwordInput,
            onValueChange = onPasswordChange,
            placeholder = { Text("输入账号密码") },
            singleLine = true,
            visualTransformation = if (passwordVisible) VisualTransformation.None else PasswordVisualTransformation(),
            trailingIcon = {
                IconButton(onClick = onTogglePasswordVisible) {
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
            text = "密码在本地 MD5 摘要后直连官方接口校验，Coda-Omni 绝不保存您的明文密码。",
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
    onOpenOfficialWeb: () -> Unit,
    onPasteClipboard: () -> Unit,
    onSubmitCookie: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (isWebMode) {
            Text(
                text = platform.webLoginHint?.takeIf { it.isNotBlank() }
                    ?: "在系统浏览器打开「${platform.name}」官方页面完成登录，然后粘贴返回的登录凭据同步个人歌单与权限内音质。",
                color = spec.secondaryInk,
                fontSize = 12.sp,
                lineHeight = 18.sp,
            )

            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PrimaryAuthActionPill(
                    text = PlatformAuthHelpers.quickJumpButtonLabel(platform, hasQrUrl = false),
                    icon = Icons.AutoMirrored.Rounded.OpenInNew,
                    enabled = !platform.webLoginUrl.isNullOrBlank(),
                    spec = spec,
                    modifier = Modifier.weight(1f),
                    onClick = onQuickJump,
                )
            }
        } else {
            Text(
                text = "可从浏览器开发者工具复制该平台的完整 Cookie 字符串并粘贴导入：",
                color = spec.secondaryInk,
                fontSize = 12.sp,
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

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SecondaryAuthActionPill(
                text = "粘贴剪贴板",
                icon = Icons.Rounded.ContentPaste,
                enabled = true,
                spec = spec,
                onClick = onPasteClipboard,
            )
            PrimaryAuthActionPill(
                text = if (busy) "校验中…" else "验证并登录",
                enabled = !busy && cookieInput.isNotBlank(),
                spec = spec,
                modifier = Modifier.weight(1f),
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
    val barShape = IosSquircleShape(14.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(barShape)
            .background(spec.inputBg)
            .then(if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, barShape) else Modifier)
            .padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        options.forEach { opt ->
            val active = selectedId == opt.id
            Box(
                modifier = Modifier
                    .weight(1f)
                    .height(34.dp)
                    .clip(IosSquircleShape(11.dp))
                    .background(if (active) spec.primaryCtaBg else Color.Transparent)
                    .clickable { onSelect(opt.id) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = opt.label,
                    color = if (active) spec.primaryCtaFg else spec.secondaryInk,
                    fontSize = 12.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    maxLines = 1,
                )
            }
        }
    }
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
            .height(44.dp)
            .clip(IosSquircleShape(99.dp))
            .background(if (enabled) spec.primaryCtaBg else spec.primaryCtaBg.copy(alpha = 0.42f))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = spec.primaryCtaFg, modifier = Modifier.size(16.dp))
            Spacer(modifier = Modifier.width(6.dp))
        }
        Text(
            text = text,
            color = spec.primaryCtaFg,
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
            .height(40.dp)
            .clip(IosSquircleShape(99.dp))
            .background(if (enabled) spec.secondaryCtaBg else spec.secondaryCtaBg.copy(alpha = 0.45f))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = spec.secondaryCtaFg, modifier = Modifier.size(15.dp))
            Spacer(modifier = Modifier.width(5.dp))
        }
        Text(
            text = text,
            color = spec.secondaryCtaFg,
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
