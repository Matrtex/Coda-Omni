// Android 本地 QuickJS 插件引擎通用两步 2FA 密码登录、渠道切换与验证码重发实现。

package dev.codaomni.shared

import org.json.JSONArray
import org.json.JSONObject

private fun selectPasswordMethod(
    inspect: JSONObject,
    hasToken: Boolean,
    hasCode: Boolean,
    preferTwoStep: Boolean,
): String {
    val hasPassword = inspect.optBoolean("hasPasswordLogin", true)
    val beginMethod = inspect.optCleanStringOrNull("twoStepBeginMethod")
    val verifyMethod = inspect.optCleanStringOrNull("twoStepVerifyMethod")
    if (hasToken && verifyMethod != null && (!hasPassword || preferTwoStep)) {
        return verifyMethod
    }
    if (!hasToken && !hasCode && beginMethod != null && (!hasPassword || preferTwoStep)) {
        return beginMethod
    }
    return "passwordLogin"
}

internal suspend fun LocalPluginEngine.passwordLoginDirect(
    sourceId: String,
    account: String,
    password: String,
    countryCode: String,
    pendingToken: String?,
    twoFactorCode: String?,
    preferTwoStep: Boolean,
): AuthActionResult {
    val (rec, host) = findHostForSource(sourceId, signingIn = true)
        ?: return AuthActionResult(false, message = "未安装该平台插件")
    val cleanAccount = account.trim()
    val cleanToken = pendingToken?.trim().orEmpty()
    val cleanCode = twoFactorCode?.trim().orEmpty()
    val isTwoFactorStep = cleanToken.isNotEmpty()
    return runCatching {
        val inspect = host.inspectAuth(rec.sourceId)
        val method = selectPasswordMethod(inspect, isTwoFactorStep, cleanCode.isNotEmpty(), preferTwoStep)
        val payload = JSONObject()
            .put("phone", cleanAccount)
            .put("account", cleanAccount)
            .put("countryCode", countryCode.trim())
            .put("preferTwoStep", preferTwoStep)
        if (cleanAccount.contains('@')) payload.put("email", cleanAccount)
        if (isTwoFactorStep) {
            payload.put("pendingToken", cleanToken)
            if (cleanCode.isNotEmpty()) {
                payload.put("twoFactor", cleanCode)
                payload.put("code", cleanCode)
            }
        } else {
            payload.put("password", password)
        }
        val res = host.invoke(rec.sourceId, "auth@1", method, JSONArray().put(payload)) as? JSONObject
            ?: return@runCatching AuthActionResult(false, message = "登录验证未通过")

        parseTwoFactorChallengeJson(res, isSendRoute = false, isTwoFactorStep = isTwoFactorStep)?.let { challenge ->
            return@runCatching AuthActionResult(ok = false, message = challenge.message, twoFactor = challenge)
        }
        if (res.optBoolean("needsTwoFactor", false) || res.optBoolean("requiresTwoFactor", false)) {
            return@runCatching AuthActionResult(false, message = "插件要求双重认证但未返回有效挑战标识")
        }
        if (res.opt("ok") == false || res.opt("loggedIn") == false) {
            val msg = res.optCleanStringOrNull("message") ?: res.optCleanStringOrNull("error") ?: "登录验证未通过"
            val reset = isTwoFactorStep && (
                res.opt("needsTwoFactor") == false ||
                    res.optCleanString("code").equals("login_required", ignoreCase = true)
                )
            return@runCatching AuthActionResult(false, message = msg, resetTwoFactor = reset)
        }
        val hasCreds = res.optJSONObject("credentials") != null ||
            res.optCleanStringOrNull("cookie") != null ||
            res.optCleanStringOrNull("credential") != null ||
            res.optCleanStringOrNull("token") != null
        if (res.opt("ok") != true && !hasCreds) {
            val msg = res.optCleanStringOrNull("message") ?: res.optCleanStringOrNull("error") ?: "登录验证未通过"
            return@runCatching AuthActionResult(false, message = msg)
        }
        finalizeCredentialLogin(host, rec.sourceId, res)
    }.getOrElse { AuthActionResult(false, message = it.message ?: "密码登录失败") }
}

internal suspend fun LocalPluginEngine.sendTwoFactorCodeDirect(
    sourceId: String,
    pendingToken: String,
    channel: String?,
    targetId: String?,
    challengeAction: String?,
): AuthActionResult {
    val cleanToken = pendingToken.trim()
    if (cleanToken.isEmpty()) {
        return AuthActionResult(false, message = "缺少双重认证挑战标识")
    }
    val (rec, host) = findHostForSource(sourceId, signingIn = true)
        ?: return AuthActionResult(false, message = "未安装该平台插件")
    return runCatching {
        val inspect = host.inspectAuth(rec.sourceId)
        val method = inspect.optCleanStringOrNull("twoStepSendMethod") ?: "passwordLogin"
        val cleanChannel = channel?.trim().orEmpty()
        val cleanTarget = targetId?.trim().orEmpty()
        val action = challengeAction?.trim().orEmpty().ifEmpty {
            if (cleanChannel.isNotEmpty() || cleanTarget.isNotEmpty()) "switch_channel" else "resend"
        }
        val payload = JSONObject()
            .put("pendingToken", cleanToken)
            .put("challengeAction", action)
            .put("preferTwoStep", true)
        if (cleanChannel.isNotEmpty()) payload.put("channel", cleanChannel)
        if (cleanTarget.isNotEmpty()) payload.put("targetId", cleanTarget)
        val res = host.invoke(rec.sourceId, "auth@1", method, JSONArray().put(payload)) as? JSONObject
            ?: return@runCatching AuthActionResult(false, message = "发送验证码失败")
        // 重发或切渠道绝不允许落库会话或标记已登录。
        interpretRemoteTwoFactorSendReply(res)
    }.getOrElse { AuthActionResult(false, message = it.message ?: "发送验证码失败") }
}
