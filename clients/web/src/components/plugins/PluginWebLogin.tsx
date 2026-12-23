// 插件网页授权面板，直接授权与旧版手动凭据在同一音源内互斥。

import React, { useLayoutEffect, useRef, useState } from 'react';
import { ExternalLink, ShieldCheck } from 'lucide-react';
import { bridgeApi, type ActiveSourceSummary, type SourceAuthState } from '../../services/bridgeApi';
import {
  bindWebAuthorization,
  loginEndpoint,
  manualLoginHint,
  openWebAuthorization,
} from '../../services/pluginAuthorization';
import { GlassButton } from '../common/LiquidGlassUI';

const messages = {
  cancelled: '已取消授权，可以重新登录。',
  expired: '本次授权已超时，请重新登录。',
  invalid: '授权结果无效，请检查插件版本后重试。',
  blocked: '浏览器拦截了授权窗口，请允许本站打开弹窗后重试。',
  insecure: '请使用 HTTPS 或本机地址打开播放器后再授权。',
};

interface PluginWebLoginProps {
  source: ActiveSourceSummary;
  auth: SourceAuthState;
  onSuccess: (nickname?: string) => void;
}

export function PluginWebLogin({ source, auth, onSuccess }: PluginWebLoginProps) {
  const address = auth.webLoginAuthorizeUrl;
  const grantPage = loginEndpoint(address);
  const manualPage = loginEndpoint(auth.webLoginUrl);
  const hint = manualLoginHint(auth.webLoginHint);
  const [manualInput, setManualInput] = useState('');
  const [phase, setPhase] = useState<'idle' | 'waiting' | 'binding'>('idle');
  const [notice, setNotice] = useState('');
  const active = useRef<AbortController | null>(null);
  const busy = phase !== 'idle';

  useLayoutEffect(() => {
    return () => active.current?.abort();
  }, []);

  const login = async (manual: boolean) => {
    if (active.current) return;
    const controller = new AbortController();
    active.current = controller;
    const { signal } = controller;
    setNotice('');
    try {
      let result;
      if (manual) {
        setPhase('binding');
        result = await bridgeApi.cookieLogin(source.id, manualInput.trim(), undefined, signal);
      } else {
        if (!address || !grantPage) return;
        setPhase('waiting');
        const grant = await openWebAuthorization(address, signal);
        if (signal.aborted) return;
        if ('error' in grant) {
          setNotice(messages[grant.error]);
          return;
        }
        setPhase('binding');
        result = await bindWebAuthorization(bridgeApi, source, address, grant.credential, signal);
      }
      if (signal.aborted) return;
      if (!result) {
        setNotice('插件或账号状态已改变，请重新打开登录窗口。');
      } else if (result.ok && result.loggedIn) {
        onSuccess(result.profile?.nickname);
      } else {
        setNotice('平台未确认登录，请重试。');
      }
    } catch {
      if (!signal.aborted) setNotice('登录验证失败，请检查网络和授权状态后重试。');
    } finally {
      if (active.current === controller) {
        active.current = null;
        if (!signal.aborted) setPhase('idle');
      }
    }
  };

  const cancel = () => {
    active.current?.abort();
    active.current = null;
    setPhase('idle');
    setNotice(messages.cancelled);
  };

  const manualLogin = (
    <div className="flex flex-col gap-3">
      {hint && <p className="text-xs leading-relaxed text-[var(--text-secondary)]">{hint}</p>}
      {manualPage && (
        <GlassButton
          icon={<ExternalLink size={14} />}
          iconPosition="start"
          disabled={busy}
          onClick={() => window.open(manualPage.href, '_blank', 'noopener,noreferrer')}
        >
          打开 {manualPage.host}
        </GlassButton>
      )}
      <label className="flex flex-col gap-2 text-xs text-[var(--text-secondary)]">
        仅粘贴已有的登录凭据，请勿输入密码或验证码。
        <textarea
          value={manualInput}
          disabled={busy}
          onChange={(event) => setManualInput(event.target.value)}
          rows={3}
          autoComplete="off"
          spellCheck={false}
          placeholder={auth.webLoginTokenLabel || '登录凭据'}
          className="w-full resize-y rounded-[14px] border border-[var(--border-subtle)] bg-black/5 p-3
            text-[var(--text-primary)]"
        />
      </label>
      <GlassButton
        material="tinted"
        className="bg-[#3f82f8] text-white w-full justify-center"
        disabled={busy || !manualInput.trim()}
        onClick={() => void login(true)}
      >
        验证并登录 {source.name}
      </GlassButton>
    </div>
  );

  return (
    <div className="flex flex-col gap-3">
      {grantPage ? (
        <>
          <p className="text-[13px] leading-relaxed text-[var(--text-secondary)]">
            请在授权窗口中确认登录。完成后会自动返回，并由 {source.name} 插件验证。
          </p>
          <bdi className="break-all text-sm font-semibold">{grantPage.origin}</bdi>
          <GlassButton
            material="tinted"
            className="bg-[#3f82f8] text-white w-full justify-center"
            icon={<ShieldCheck size={15} />}
            iconPosition="start"
            disabled={busy}
            onClick={() => void login(false)}
          >
            {auth.loginButtonLabel || `授权登录 ${source.name}`}
          </GlassButton>
          {phase === 'waiting' && <GlassButton onClick={cancel}>取消授权</GlassButton>}
        </>
      ) : address ? (
        <p role="alert">插件提供的授权地址无效，请更新插件。</p>
      ) : null}
      {grantPage ? (
        (manualPage || auth.cookie) && (
          <details>
            <summary className="cursor-pointer text-xs text-[var(--text-secondary)] mb-3">手动登录</summary>
            {manualLogin}
          </details>
        )
      ) : (
        manualLogin
      )}
      <div role="status" className="text-center text-[13px] text-[var(--text-secondary)]">
        {phase === 'waiting' ? '等待确认授权…' : phase === 'binding' ? '正在验证账号…' : notice}
      </div>
    </div>
  );
}
