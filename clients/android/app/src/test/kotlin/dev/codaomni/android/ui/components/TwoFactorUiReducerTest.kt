// Android 2FA 登录弹窗状态归约器单元测试（验证冷却启动、错误保留挑战与过期复位）。

package dev.codaomni.android.ui.components

import dev.codaomni.shared.AuthActionResult
import dev.codaomni.shared.TwoFactorChallengeModel
import dev.codaomni.shared.TwoFactorChannelModel
import dev.codaomni.shared.TwoFactorTargetModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TwoFactorUiReducerTest {
    @Test
    fun reducesChallengeCooldownSwitchAndReset() {
        val initial = TwoFactorChallengeModel(
            pendingToken = "tok-ui-1",
            message = "已向受信任设备发送验证码",
            activeChannel = "trusted_device",
            deliveryState = "sent",
            resendCooldownSec = 60,
            codeSent = true,
            verificationChannels = listOf(
                TwoFactorChannelModel("trusted_device", "device_push", "受信任设备推送", "重新发送至设备", true, true),
                TwoFactorChannelModel(
                    "sms", "sms", "手机短信验证码", "发送短信验证码", false, true,
                    listOf(TwoFactorTargetModel("1", "+86 ••• •••• ••11", false)),
                ),
            ),
        )
        val entered = reduceTwoFactorResult(
            currentChallenge = null,
            currentCode = "999999",
            currentCooldown = 0,
            result = AuthActionResult(ok = false, message = initial.message, twoFactor = initial),
            clearCodeOnChallenge = true,
        )
        assertNotNull(entered.challenge)
        assertEquals("", entered.code)
        assertEquals(60, entered.cooldownSec)
        assertFalse(entered.noticeIsError)

        // 普通错误保留挑战，不清空待验证状态。
        val failed = reduceTwoFactorResult(
            currentChallenge = entered.challenge,
            currentCode = "123456",
            currentCooldown = 42,
            result = AuthActionResult(ok = false, message = "验证码错误", resetTwoFactor = false),
            clearCodeOnChallenge = true,
        )
        assertNotNull(failed.challenge)
        assertEquals(42, failed.cooldownSec)
        assertTrue(failed.noticeIsError)

        // 挑战失效复位回密码态。
        val expired = reduceTwoFactorResult(
            currentChallenge = entered.challenge,
            currentCode = "123456",
            currentCooldown = 42,
            result = AuthActionResult(ok = false, message = "挑战已失效", resetTwoFactor = true),
            clearCodeOnChallenge = true,
        )
        assertNull(expired.challenge)
        assertEquals("", expired.code)
        assertEquals(0, expired.cooldownSec)
        assertTrue(expired.noticeIsError)
    }
}
