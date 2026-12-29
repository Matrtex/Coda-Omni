// Android 通用两步 2FA 挑战、验证渠道切换与重发模型及桥接调用（完全平台无关，绝不误标已登录）。

package dev.codaomni.shared

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.URLEncoder

data class TwoFactorTargetModel(
    val id: String,
    val label: String,
    val selected: Boolean = false,
)

data class TwoFactorChannelModel(
    val id: String,
    val kind: String = "",
    val label: String,
    val actionLabel: String = "",
    val active: Boolean = false,
    val canSend: Boolean = false,
    val targets: List<TwoFactorTargetModel> = emptyList(),
) {
    fun resendCaption(): String = actionLabel.trim().ifEmpty { "重新发送验证码" }

    fun switchCaption(): String = actionLabel.trim().ifEmpty { label.trim().ifEmpty { "切换验证渠道" } }
}

data class TwoFactorChallengeModel(
    val pendingToken: String,
    val message: String = "请输入 4 至 8 位数字验证码完成登录。",
    val activeChannel: String = "",
    val activeTargetId: String = "",
    val deliveryState: String = "",
    val resendCooldownSec: Int = 0,
    val codeSent: Boolean? = null,
    val verificationChannels: List<TwoFactorChannelModel> = emptyList(),
    val isRetryError: Boolean = false,
) {
    val hasSendableChannels: Boolean
        get() = verificationChannels.any { it.canSend }

    val activeChannelRef: TwoFactorChannelModel?
        get() {
            if (activeChannel.isNotBlank()) {
                verificationChannels.firstOrNull { it.id == activeChannel }?.let { return it }
            }
            return verificationChannels.firstOrNull { it.active }
                ?: verificationChannels.firstOrNull { it.canSend }
        }

    val alternateSendableChannels: List<TwoFactorChannelModel>
        get() {
            val activeId = activeChannelRef?.id ?: activeChannel
            return verificationChannels.filter { it.canSend && it.id != activeId }
        }

    val activeTargets: List<TwoFactorTargetModel>
        get() = activeChannelRef?.targets.orEmpty()

    val shouldStartCooldown: Boolean
        get() = resendCooldownSec > 0 &&
            (codeSent == true || deliveryState.equals("sent", true) || deliveryState.equals("rate_limited", true))
}

data class AuthActionResult(
    val ok: Boolean,
    val nickname: String? = null,
    val message: String = "",
    val twoFactor: TwoFactorChallengeModel? = null,
    val resetTwoFactor: Boolean = false,
)

internal fun parseVerificationChannelsJson(root: JSONObject): List<TwoFactorChannelModel> {
    val arr = root.optJSONArray("verificationChannels") ?: return emptyList()
    return buildList {
        val count = minOf(arr.length(), 12)
        for (i in 0 until count) {
            val item = arr.optJSONObject(i) ?: continue
            val id = item.optCleanString("id")
            if (id.isBlank()) continue
            val targetsArr = item.optJSONArray("targets")
            val targets = buildList {
                if (targetsArr != null) {
                    val tCount = minOf(targetsArr.length(), 12)
                    for (j in 0 until tCount) {
                        val t = targetsArr.optJSONObject(j) ?: continue
                        val tid = t.optCleanString("id")
                        val tLabel = t.optCleanString("label")
                        if (tid.isNotBlank() && tLabel.isNotBlank()) {
                            add(TwoFactorTargetModel(tid, tLabel, t.optBoolean("selected", false)))
                        }
                    }
                }
            }
            add(
                TwoFactorChannelModel(
                    id = id,
                    kind = item.optCleanString("kind"),
                    label = item.optCleanString("label", id),
                    actionLabel = item.optCleanString("actionLabel"),
                    active = item.optBoolean("active", false),
                    canSend = item.optBoolean("canSend", false),
                    targets = targets,
                ),
            )
        }
    }
}

internal fun parseTwoFactorChallengeJson(
    root: JSONObject,
    isSendRoute: Boolean,
    isTwoFactorStep: Boolean,
): TwoFactorChallengeModel? {
    val needs = root.optBoolean("needsTwoFactor", false) || root.optBoolean("requiresTwoFactor", false)
    if (!needs) return null
    val token = listOf("pendingToken", "challengeId", "flowId")
        .firstNotNullOfOrNull { root.optCleanStringOrNull(it) }
        .orEmpty()
    if (token.isBlank()) return null
    val deliveryState = root.optCleanString("deliveryState").lowercase()
    val codeSent = if (root.has("codeSent") && !root.isNull("codeSent")) root.optBoolean("codeSent") else null
    val cooldown = root.optInt("resendCooldownSec", 0).coerceIn(0, 600)
    val msg = root.optCleanString("message").ifBlank { "请输入 4 至 8 位数字验证码完成登录。" }
    val isRetryErr = if (isSendRoute) {
        codeSent == false || deliveryState == "failed" || deliveryState == "rate_limited"
    } else {
        isTwoFactorStep
    }
    return TwoFactorChallengeModel(
        pendingToken = token,
        message = msg,
        activeChannel = root.optCleanString("activeChannel"),
        activeTargetId = root.optCleanString("activeTargetId"),
        deliveryState = deliveryState,
        resendCooldownSec = cooldown,
        codeSent = codeSent,
        verificationChannels = parseVerificationChannelsJson(root),
        isRetryError = isRetryErr,
    )
}

internal fun interpretRemotePasswordReply(
    httpCode: Int,
    root: JSONObject,
    isTwoFactorStep: Boolean,
): AuthActionResult {
    parseTwoFactorChallengeJson(root, isSendRoute = false, isTwoFactorStep = isTwoFactorStep)?.let { challenge ->
        return AuthActionResult(ok = false, message = challenge.message, twoFactor = challenge)
    }
    if (httpCode in 200..299 && root.opt("ok") == true && root.opt("loggedIn") == true) {
        val nick = root.optJSONObject("profile")?.optCleanStringOrNull("nickname")
            ?: root.optCleanStringOrNull("nickname")
            ?: "已认证听友"
        return AuthActionResult(ok = true, nickname = nick, message = "登录成功")
    }
    val msg = root.optCleanStringOrNull("message")
        ?: root.optCleanStringOrNull("error")
        ?: "密码登录失败"
    val reset = isTwoFactorStep && (
        root.opt("needsTwoFactor") == false ||
            root.optCleanString("code").equals("login_required", ignoreCase = true)
        )
    return AuthActionResult(ok = false, message = msg, resetTwoFactor = reset)
}

internal fun interpretRemoteTwoFactorSendReply(root: JSONObject): AuthActionResult {
    parseTwoFactorChallengeJson(root, isSendRoute = true, isTwoFactorStep = true)?.let { challenge ->
        return AuthActionResult(ok = false, message = challenge.message, twoFactor = challenge)
    }
    val msg = root.optCleanStringOrNull("message")
        ?: root.optCleanStringOrNull("error")
        ?: if (root.opt("ok") == true) "验证码发送接口不可直接完成登录" else "发送验证码失败"
    val reset = root.opt("needsTwoFactor") == false ||
        root.optCleanString("code").equals("login_required", ignoreCase = true)
    return AuthActionResult(ok = false, message = msg, resetTwoFactor = reset)
}

suspend fun BridgeApiClient.passwordLogin(
    sourceId: String,
    account: String,
    password: String,
    countryCode: String = "86",
    pendingToken: String? = null,
    twoFactorCode: String? = null,
    preferTwoStep: Boolean = true,
): AuthActionResult = withContext(Dispatchers.IO) {
    LocalDiagnostics.record(DiagnosticEvent.PASSWORD, remoteBridgeOnline)
    val cleanAccount = account.trim()
    val cleanToken = pendingToken?.trim().orEmpty()
    val cleanCode = twoFactorCode?.trim().orEmpty()
    val isTwoFactorStep = cleanToken.isNotEmpty()
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject()
                .put("phone", cleanAccount)
                .put("account", cleanAccount)
                .put("countryCode", countryCode.trim())
                .put("preferTwoStep", preferTwoStep)
            if (cleanAccount.contains('@')) body.put("email", cleanAccount)
            if (isTwoFactorStep) {
                body.put("pendingToken", cleanToken)
                if (cleanCode.isNotEmpty()) {
                    body.put("twoFactor", cleanCode)
                    body.put("code", cleanCode)
                }
            } else {
                body.put("password", password)
            }
            val (code, root) = requestRaw("POST", "/api/sources/$enc/auth/password", body.toString())
            interpretRemotePasswordReply(code, root, isTwoFactorStep)
        }.getOrElse { AuthActionResult(false, message = it.message ?: "密码登录失败") }
    }
    pluginEngine.passwordLogin(
        sourceId = sourceId,
        account = cleanAccount,
        password = password,
        countryCode = countryCode,
        pendingToken = cleanToken.ifEmpty { null },
        twoFactorCode = cleanCode.ifEmpty { null },
        preferTwoStep = preferTwoStep,
    )
}.also { if (it.ok) accountVersion.incrementAndGet() }

suspend fun BridgeApiClient.sendTwoFactorCode(
    sourceId: String,
    pendingToken: String,
    channel: String? = null,
    targetId: String? = null,
    challengeAction: String? = null,
): AuthActionResult = withContext(Dispatchers.IO) {
    val cleanToken = pendingToken.trim()
    if (cleanToken.isEmpty()) {
        return@withContext AuthActionResult(false, message = "缺少双重认证挑战标识")
    }
    if (remoteBridgeOnline) {
        return@withContext runCatching {
            val enc = URLEncoder.encode(sourceId, "UTF-8")
            val body = JSONObject().put("pendingToken", cleanToken)
            channel?.trim()?.takeIf { it.isNotEmpty() }?.let { body.put("channel", it) }
            targetId?.trim()?.takeIf { it.isNotEmpty() }?.let { body.put("targetId", it) }
            challengeAction?.trim()?.takeIf { it.isNotEmpty() }?.let { body.put("challengeAction", it) }
            val (_, root) = requestRaw("POST", "/api/sources/$enc/auth/two-factor/send", body.toString())
            interpretRemoteTwoFactorSendReply(root)
        }.getOrElse { AuthActionResult(false, message = it.message ?: "发送验证码失败") }
    }
    pluginEngine.sendTwoFactorCode(sourceId, cleanToken, channel, targetId, challengeAction)
}
