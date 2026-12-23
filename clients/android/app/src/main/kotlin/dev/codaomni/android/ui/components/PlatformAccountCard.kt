// Android 平台账号状态卡片组件：展示官方平台 Logo、已登录用户真实圆形头像、会员标签与快捷同步/退出按钮。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.PlatformAccountModel

internal fun resolvePlatformLoginLabel(pf: PlatformAccountModel): String {
    val custom = pf.loginButtonLabel?.trim()?.takeIf { it.isNotEmpty() && !it.equals("null", ignoreCase = true) }
    if (custom != null) return custom
    val webTitle = pf.webLoginTitle?.trim()?.takeIf { it.isNotEmpty() && !it.equals("null", ignoreCase = true) }
    return when {
        pf.supportsWebLogin && !pf.supportsQr && !pf.supportsSms -> webTitle ?: "官方页面登录"
        pf.supportsQr && (pf.supportsSms || pf.supportsPassword) -> "扫码 / 手机号登录"
        pf.supportsQr -> "扫码登录"
        pf.supportsSms -> "手机号登录"
        else -> "登录账号"
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PlatformAccountCard(
    pf: PlatformAccountModel,
    spec: LiquidGlassSpec,
    primaryBtnColors: ButtonColors,
    secondaryBtnColors: ButtonColors,
    onLoginClick: () -> Unit,
    onSyncLikedClick: () -> Unit,
    onLogoutClick: () -> Unit,
    onUninstallClick: () -> Unit = {},
) {
    var userAvatarBmp by remember(pf.avatarUrl) { mutableStateOf<ImageBitmap?>(null) }
    LaunchedEffect(pf.avatarUrl, pf.loggedIn) {
        if (pf.loggedIn && !pf.avatarUrl.isNullOrBlank()) {
            userAvatarBmp = ArtworkCache.loadBitmapAndPalette(pf.avatarUrl, "pf-${pf.sourceId}").first
        } else {
            userAvatarBmp = null
        }
    }
    val cardShape = IosSquircleShape(14.dp)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(cardShape)
            .background(spec.surfaceCardBg)
            .then(
                if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, cardShape) else Modifier,
            )
            .padding(11.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            PlatformLogoIcon(
                sourceId = pf.sourceId,
                name = pf.name,
                size = 36.dp,
                radius = 9.dp,
                iconUrl = pf.iconUrl,
                brandColorHex = pf.brandColor,
                glyph = pf.glyph,
            )
            Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = pf.name,
                    color = spec.foregroundInk,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 13.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = if (pf.loggedIn) {
                        val badge = if (pf.membershipLabel.isNotBlank()) " · ${pf.membershipLabel}" else ""
                        "已登录：${pf.nickname.ifBlank { "已认证听友" }}$badge"
                    } else {
                        "访客音源已就绪 · 无需登录即可浏览与播放"
                    },
                    color = if (pf.loggedIn) {
                        if (spec.isLight) Color(0xFF15803D) else Color(0xFF4ADE80)
                    } else {
                        spec.secondaryInk
                    },
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (pf.loggedIn) {
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clip(CircleShape)
                        .background(spec.activePillBg)
                        .then(
                            if (!spec.isLight) Modifier.border(0.75.dp, spec.surfaceBorder, CircleShape) else Modifier,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    if (userAvatarBmp != null) {
                        Image(
                            bitmap = userAvatarBmp!!,
                            contentDescription = pf.nickname,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Text(
                            text = pf.nickname.take(1).uppercase().ifEmpty { "友" },
                            color = spec.foregroundInk,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
        }
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (pf.supported && !pf.loggedIn) {
                Button(
                    onClick = onLoginClick,
                    shape = IosSquircleShape(99.dp),
                    colors = primaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) {
                    Text(
                        text = resolvePlatformLoginLabel(pf),
                        fontSize = 11.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            if (pf.loggedIn && pf.hasLibrary) {
                Button(
                    onClick = onSyncLikedClick,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) { Text("同步喜欢", fontSize = 11.5.sp, maxLines = 1, softWrap = false) }
            }
            if (pf.loggedIn) {
                Button(
                    onClick = onLogoutClick,
                    shape = IosSquircleShape(99.dp),
                    colors = secondaryBtnColors,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                    modifier = Modifier.height(34.dp),
                ) { Text("退出", fontSize = 11.5.sp, maxLines = 1, softWrap = false) }
            }
            Button(
                onClick = onUninstallClick,
                shape = IosSquircleShape(99.dp),
                colors = secondaryBtnColors,
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                modifier = Modifier.height(34.dp),
            ) { Text("卸载", fontSize = 11.5.sp, maxLines = 1, softWrap = false) }
        }
    }
}
