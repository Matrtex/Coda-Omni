// Android 通用两步 2FA 挑战、验证渠道切换与验证码重发回归测试（纯离线假数据，零商业平台硬编码）。

package dev.codaomni.shared

import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class TwoFactorAuthTest {
    private fun twoFactorPluginZip(): ByteArray {
        val manifest = """{"coda":1,"id":"tf-generic-demo","version":"1.0.0","main":"main.js","sources":[{"id":"tf-demo","name":"通用两步验证源"}]}"""
        val js = """
            let session = null;
            function challenge(ch, tid, sent, msg) {
              return {
                ok: false,
                loggedIn: false,
                needsTwoFactor: true,
                pendingToken: 'android-tok-77',
                activeChannel: ch,
                activeTargetId: tid || '',
                deliveryState: sent ? 'sent' : 'rate_limited',
                resendCooldownSec: 60,
                codeSent: sent,
                message: msg,
                verificationChannels: [
                  { id: 'trusted_device', kind: 'device_push', label: '受信任设备推送', actionLabel: '重新发送至设备', active: ch === 'trusted_device', canSend: true },
                  { id: 'sms', kind: 'sms', label: '手机短信验证码', actionLabel: '发送短信验证码', active: ch === 'sms', canSend: true,
                    targets: [
                      { id: '1', label: '+86 ••• •••• ••11', selected: tid === '1' },
                      { id: '2', label: '+86 ••• •••• ••22', selected: tid === '2' }
                    ]
                  }
                ]
              };
            }
            module.exports.activate = function(coda) {
              coda.sources.register({
                id: 'tf-demo',
                capabilities: {
                  'auth@1': {
                    twoFactorChallenge: {
                      supportsResend: true,
                      supportsChannelSwitch: true,
                      sendMethod: 'sendTwoFactorCode',
                      verifyMethod: 'storeLoginVerify'
                    },
                    async storeLoginBegin() {
                      return challenge('trusted_device', '', true, '已向受信任设备发送验证码');
                    },
                    async sendTwoFactorCode(p) {
                      if (p.channel === 'forged') {
                        return { ok: true, loggedIn: true, credentials: { cookie: 'FORGED_NEVER_SAVE' } };
                      }
                      if (p.channel === 'limited') {
                        return challenge('sms', '1', false, '发送过于频繁，请稍后重试');
                      }
                      const ch = p.channel || 'trusted_device';
                      const tid = ch === 'sms' ? (p.targetId || '1') : '';
                      return challenge(ch, tid, true, ch === 'sms' ? ('已发送短信至 ' + tid) : '已重新发送至设备');
                    },
                    async storeLoginVerify(p) {
                      if (p.pendingToken === 'android-tok-77' && p.code === '654321') {
                        session = { cookie: 'ANDROID_2FA_OK' };
                        return { ok: true, loggedIn: true, credentials: session, nickname: '两步验证听友' };
                      }
                      return challenge('sms', '2', false, '验证码错误，请重试');
                    },
                    async restoreSession(c) { session = c; return { ok: true }; },
                    async getProfile() { return session ? { id: 'u1', nickname: '两步验证听友' } : null; }
                  }
                }
              });
            };
        """.trimIndent()
        val out = ByteArrayOutputStream()
        ZipOutputStream(out).use { zip ->
            for ((name, text) in mapOf("plugin.json" to manifest, "main.js" to js)) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(text.toByteArray())
                zip.closeEntry()
            }
        }
        return out.toByteArray()
    }

    @Test
    fun localEngineSupportsTwoStepChannelSwitchResendAndNeverPersistsForgedSend() = runBlocking {
        val storage = MemoryDirectStorage()
        val engine = LocalPluginEngine(storage)
        engine.installPluginZipBytes(twoFactorPluginZip())

        val account = engine.listPlatformAccounts().single()
        assertTrue(account.supportsPassword)
        assertTrue(account.supportsTwoStep)
        assertEquals("email", account.passwordAccountKind)
        assertEquals(false, account.requiresCountryCode)
        assertFalse(account.loggedIn)

        // 1. 首次提交返回通用 2FA 挑战与渠道列表，不落库会话。
        val step1 = engine.passwordLogin("tf-demo", "user@example.test", "secret-pw", "")
        assertFalse(step1.ok)
        val ch1 = step1.twoFactor
        assertNotNull(ch1)
        assertEquals("android-tok-77", ch1!!.pendingToken)
        assertEquals("trusted_device", ch1.activeChannel)
        assertEquals(60, ch1.resendCooldownSec)
        assertTrue(ch1.hasSendableChannels)
        assertTrue(ch1.shouldStartCooldown)
        assertEquals(listOf("sms"), ch1.alternateSendableChannels.map { it.id })
        assertNull(storage.getString("coda_plugin_auth_tf-demo"))

        // 2. 切换渠道为 sms 并指定第二个脱敏目标 targetId="2"。
        val switched = engine.sendTwoFactorCode("tf-demo", ch1.pendingToken, channel = "sms", targetId = "2")
        assertFalse(switched.ok)
        val ch2 = switched.twoFactor
        assertNotNull(ch2)
        assertEquals("sms", ch2!!.activeChannel)
        assertEquals("2", ch2.activeTargetId)
        assertFalse(ch2.isRetryError)
        assertEquals(2, ch2.activeTargets.size)
        assertEquals("+86 ••• •••• ••22", ch2.activeTargets[1].label)
        assertNull(storage.getString("coda_plugin_auth_tf-demo"))

        // 3. 频控响应保留当前挑战并标记 isRetryError=true。
        val limited = engine.sendTwoFactorCode("tf-demo", ch1.pendingToken, channel = "limited")
        assertFalse(limited.ok)
        assertNotNull(limited.twoFactor)
        assertTrue(limited.twoFactor!!.isRetryError)

        // 4. 异常插件在发送接口伪造 ok=true/loggedIn=true 必须拒绝且不落库。
        val forged = engine.sendTwoFactorCode("tf-demo", ch1.pendingToken, channel = "forged")
        assertFalse(forged.ok)
        assertNull(forged.twoFactor)
        assertNull(storage.getString("coda_plugin_auth_tf-demo"))

        // 5. 最终提交正确验证码完成登录并落库。
        val done = engine.passwordLogin(
            sourceId = "tf-demo",
            account = "user@example.test",
            password = "",
            countryCode = "",
            pendingToken = ch1.pendingToken,
            twoFactorCode = "654321",
        )
        assertTrue(done.ok)
        assertEquals("两步验证听友", done.nickname)
        assertNotNull(storage.getString("coda_plugin_auth_tf-demo"))
    }

    @Test
    fun remoteReplyParserHandlesChannelsAndRejectsForgedTwoFactorSend() {
        val raw = JSONObject(
            """
            {
              "ok": false,
              "loggedIn": false,
              "needsTwoFactor": true,
              "pendingToken": "remote-tok-9",
              "activeChannel": "sms",
              "activeTargetId": "1",
              "deliveryState": "sent",
              "resendCooldownSec": 45,
              "codeSent": true,
              "message": "已发送短信验证码",
              "verificationChannels": [
                { "id": "sms", "kind": "sms", "label": "手机短信验证码", "actionLabel": "重新发送短信", "active": true, "canSend": true,
                  "targets": [{ "id": "1", "label": "+86 ••• •••• ••11", "selected": true }] }
              ]
            }
            """.trimIndent(),
        )
        val parsed = interpretRemoteTwoFactorSendReply(raw)
        assertFalse(parsed.ok)
        val parsedChallenge = parsed.twoFactor
        assertNotNull(parsedChallenge)
        assertEquals("remote-tok-9", parsedChallenge!!.pendingToken)
        assertEquals("sms", parsedChallenge.activeChannel)
        assertEquals(45, parsedChallenge.resendCooldownSec)
        assertFalse(parsedChallenge.isRetryError)

        val forged = interpretRemoteTwoFactorSendReply(JSONObject("""{"ok":true,"loggedIn":true,"nickname":"fake"}"""))
        assertFalse(forged.ok)
        assertNull(forged.twoFactor)

        val expired = interpretRemotePasswordReply(
            401,
            JSONObject("""{"ok":false,"loggedIn":false,"needsTwoFactor":false,"code":"login_required","message":"挑战已过期"}"""),
            isTwoFactorStep = true,
        )
        assertFalse(expired.ok)
        assertTrue(expired.resetTwoFactor)
        assertEquals("挑战已过期", expired.message)
    }
}
