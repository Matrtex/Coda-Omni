// Android 两步 2FA 通用验证渠道重发、切渠道与脱敏目标选择器组件（零商业平台硬编码）。

package dev.codaomni.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.codaomni.shared.AuthActionResult
import dev.codaomni.shared.TwoFactorChallengeModel

internal data class TwoFactorUiUpdate(
    val challenge: TwoFactorChallengeModel?,
    val code: String,
    val cooldownSec: Int,
    val noticeMsg: String,
    val noticeIsError: Boolean,
    val loggedInNickname: String? = null,
)

internal fun reduceTwoFactorResult(
    currentChallenge: TwoFactorChallengeModel?,
    currentCode: String,
    currentCooldown: Int,
    result: AuthActionResult,
    clearCodeOnChallenge: Boolean,
): TwoFactorUiUpdate {
    if (result.ok) {
        return TwoFactorUiUpdate(
            challenge = null,
            code = "",
            cooldownSec = 0,
            noticeMsg = "",
            noticeIsError = false,
            loggedInNickname = result.nickname ?: "已认证听友",
        )
    }
    val next = result.twoFactor
    if (next != null) {
        return TwoFactorUiUpdate(
            challenge = next,
            code = if (clearCodeOnChallenge) "" else currentCode,
            cooldownSec = if (next.shouldStartCooldown) next.resendCooldownSec else currentCooldown,
            noticeMsg = next.message,
            noticeIsError = next.isRetryError,
        )
    }
    val reset = result.resetTwoFactor
    return TwoFactorUiUpdate(
        challenge = if (reset) null else currentChallenge,
        code = if (reset) "" else currentCode,
        cooldownSec = if (reset) 0 else currentCooldown,
        noticeMsg = result.message,
        noticeIsError = true,
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun TwoFactorChannelControls(
    challenge: TwoFactorChallengeModel,
    cooldownSec: Int,
    busy: Boolean,
    spec: LiquidGlassSpec,
    onSendCode: (channel: String?, targetId: String?, action: String) -> Unit,
    onResetTwoFactor: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (challenge.hasSendableChannels) {
            val activeChannel = challenge.activeChannelRef
            val alternates = challenge.alternateSendableChannels
            FlowRow(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (activeChannel != null && activeChannel.canSend) {
                    val canResend = !busy && cooldownSec <= 0
                    val label = if (cooldownSec > 0) "${cooldownSec}s 后重发" else activeChannel.resendCaption()
                    RestrainedTwoFactorLink(
                        text = label,
                        enabled = canResend,
                        spec = spec,
                        onClick = {
                            onSendCode(
                                activeChannel.id,
                                challenge.activeTargetId.ifBlank { null },
                                "resend",
                            )
                        },
                    )
                }
                alternates.forEach { alt ->
                    val defaultTarget = alt.targets.firstOrNull { it.selected }?.id
                        ?: alt.targets.firstOrNull()?.id
                    RestrainedTwoFactorLink(
                        text = alt.switchCaption(),
                        enabled = !busy,
                        spec = spec,
                        onClick = { onSendCode(alt.id, defaultTarget, "switch_channel") },
                    )
                }
            }

            val targets = challenge.activeTargets
            if (targets.isNotEmpty() && activeChannel != null) {
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    targets.forEachIndexed { idx, target ->
                        val selected = if (challenge.activeTargetId.isNotBlank()) {
                            target.id == challenge.activeTargetId
                        } else {
                            target.selected || idx == 0
                        }
                        val clickable = !busy && (!selected || cooldownSec <= 0)
                        Box(
                            modifier = Modifier
                                .heightIn(min = 36.dp)
                                .clip(IosSquircleShape(10.dp))
                                .background(
                                    if (selected) spec.secondaryCtaBg else spec.inputBg,
                                )
                                .border(
                                    width = if (selected) 1.2.dp else 0.75.dp,
                                    color = if (selected) spec.inputFocusBorder else spec.inputBorder,
                                    shape = IosSquircleShape(10.dp),
                                )
                                .clickable(enabled = clickable) {
                                    onSendCode(activeChannel.id, target.id, "switch_channel")
                                }
                                .padding(horizontal = 12.dp, vertical = 7.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = target.label,
                                color = if (selected) spec.foregroundInk else spec.secondaryInk,
                                fontSize = 12.sp,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            RestrainedTwoFactorLink(
                text = "返回修改账号密码",
                enabled = !busy,
                spec = spec,
                onClick = onResetTwoFactor,
            )
        }
    }
}

@Composable
private fun RestrainedTwoFactorLink(
    text: String,
    enabled: Boolean,
    spec: LiquidGlassSpec,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .heightIn(min = 34.dp)
            .clip(IosSquircleShape(9.dp))
            .background(Color.Transparent)
            .clickable(enabled = enabled, onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = if (enabled) spec.secondaryInk else spec.mutedInk.copy(alpha = 0.55f),
            fontSize = 12.5.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
