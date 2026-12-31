// Android 端 QuickJS 插件 auth@1 能力探测垫片（与 server/bridge-rs base_coda.rs 严格对齐）。

package dev.codaomni.shared

internal object PluginShimAuthJs {
    val INSPECT_AUTH_JS = """
  globalThis.__codaInspectAuth = async function (sourceId) {
    var src = sources[sourceId];
    if (!src || !src.capabilities || !src.capabilities['auth@1']) {
      return JSON.stringify({ ok: { supported: false } });
    }
    var auth = src.capabilities['auth@1'];
    var authorizeUrl = typeof auth.webLoginAuthorizeUrl === 'string' ? auth.webLoginAuthorizeUrl.trim() : '';
    var tf = auth.twoFactorChallenge && typeof auth.twoFactorChallenge === 'object' ? auth.twoFactorChallenge : null;
    var twoStepBeginMethod = typeof auth.beginTwoStepLogin === 'function' ? 'beginTwoStepLogin'
      : (typeof auth.storeLoginBegin === 'function' ? 'storeLoginBegin' : null);
    var twoStepVerifyMethod = (tf && typeof tf.verifyMethod === 'string' && typeof auth[tf.verifyMethod] === 'function') ? tf.verifyMethod
      : (typeof auth.verifyTwoStepLogin === 'function' ? 'verifyTwoStepLogin'
        : (typeof auth.storeLoginVerify === 'function' ? 'storeLoginVerify' : null));
    var twoStepSendMethod = (tf && typeof tf.sendMethod === 'string' && typeof auth[tf.sendMethod] === 'function') ? tf.sendMethod
      : (typeof auth.sendTwoFactorCode === 'function' ? 'sendTwoFactorCode'
        : (typeof auth.storeLoginSendCode === 'function' ? 'storeLoginSendCode' : null));
    var hasTwoStep = !!(twoStepBeginMethod && twoStepVerifyMethod);
    var hasPasswordLogin = typeof auth.passwordLogin === 'function';
    var hasSms = typeof auth.sendSmsCode === 'function' && typeof auth.smsLogin === 'function';
    var rawKind = String(auth.passwordAccountKind || auth.accountKind || '').trim().toLowerCase();
    var passwordAccountKind = (rawKind === 'email' || rawKind === 'phone' || rawKind === 'account') ? rawKind
      : (hasTwoStep && !hasSms ? 'email' : (hasSms ? 'phone' : 'account'));
    var requiresCountryCode = typeof auth.requiresCountryCode === 'boolean' ? auth.requiresCountryCode
      : (typeof auth.passwordRequiresCountryCode === 'boolean' ? auth.passwordRequiresCountryCode : passwordAccountKind === 'phone');
    return JSON.stringify({
      ok: {
        supported: true,
        qr: typeof auth.createQr === 'function' && typeof auth.checkLogin === 'function',
        sms: hasSms,
        password: hasPasswordLogin || hasTwoStep,
        hasPasswordLogin: hasPasswordLogin,
        twoStep: hasTwoStep,
        twoStepBeginMethod: twoStepBeginMethod,
        twoStepVerifyMethod: twoStepVerifyMethod,
        twoStepSendMethod: twoStepSendMethod,
        passwordAccountKind: passwordAccountKind,
        requiresCountryCode: requiresCountryCode,
        localQuick: typeof auth.detectLocalAccounts === 'function' && typeof auth.localQuickLogin === 'function',
        cookie: typeof auth.restoreSession === 'function' || typeof auth.credentialLogin === 'function',
        webLogin: !!(authorizeUrl || auth.webLoginUrl),
        webLoginAuthorizeUrl: authorizeUrl || null,
        webLoginUrl: auth.webLoginUrl || null,
        webLoginTitle: auth.webLoginTitle || null,
        webLoginHint: auth.webLoginHint || null,
        webLoginExtractScript: auth.webLoginExtractScript || null,
        webLoginTokenLabel: auth.webLoginTokenLabel || null,
        loginButtonLabel: auth.loginButtonLabel || null,
        qrChannels: Array.isArray(auth.qrChannels) ? auth.qrChannels : [],
        hasProfile: typeof auth.getProfile === 'function',
        hasMembership: typeof auth.getMembership === 'function',
        hasValidate: typeof auth.validate === 'function',
        hasRestoreSession: typeof auth.restoreSession === 'function',
        hasCredentialLogin: typeof auth.credentialLogin === 'function',
        hasLogout: typeof auth.logout === 'function',
        hasRevoke: typeof auth.revoke === 'function',
        hasLibrary: !!(src.capabilities['library@1']),
        supportsSetLiked: typeof (src.capabilities['library@1'] || {}).setLiked === 'function'
      }
    });
  };
""".trimIndent()
}
