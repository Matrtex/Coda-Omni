// 平台账号登录液态玻璃弹窗：支持扫码登录（多渠道自动轮询）、手机验证码与 Cookie 凭据导入。

import React, { useEffect, useRef, useState } from 'react';
import { CheckCircle2, Copy, ExternalLink, KeyRound, Loader2, QrCode, RefreshCw, Smartphone, X } from 'lucide-react';
import {
  bridgeApi,
  type ActiveSourceSummary,
  type QrCreateResult,
  type SourceAuthState,
} from '../../services/bridgeApi';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../common/LiquidGlassUI';

type LoginMode = 'web' | 'qr' | 'sms' | 'password' | 'cookie';

interface PlatformAuthModalProps {
  source: ActiveSourceSummary;
  auth: SourceAuthState;
  onClose: () => void;
  onSuccess: (nickname?: string) => void;
}

export const PlatformAuthModal: React.FC<PlatformAuthModalProps> = ({
  source,
  auth,
  onClose,
  onSuccess,
}) => {
  const availableModes: Array<{ value: LoginMode; label: string }> = [
    ...(auth.qr ? [{ value: 'qr' as const, label: '扫码登录' }] : []),
    ...(auth.sms ? [{ value: 'sms' as const, label: '手机验证码' }] : []),
    ...(auth.password ? [{ value: 'password' as const, label: '密码登录' }] : []),
    ...(auth.webLogin
      ? [{ value: 'web' as const, label: auth.webLoginTitle || '官方登录页' }]
      : []),
    ...(auth.cookie || (!auth.qr && !auth.sms && !auth.password && !auth.webLogin)
      ? [{ value: 'cookie' as const, label: 'Cookie 凭据' }]
      : []),
  ];

  const [mode, setMode] = useState<LoginMode>(availableModes[0]?.value ?? 'cookie');
  const [copiedSnippet, setCopiedSnippet] = useState(false);
  const [channel, setChannel] = useState<string>(auth.qrChannels[0]?.id ?? '');
  const [qrData, setQrData] = useState<QrCreateResult | null>(null);
  const [qrStatus, setQrStatus] = useState<string>('正在生成二维码…');
  const [qrExpired, setQrExpired] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [countryCode, setCountryCode] = useState('86');
  const [phone, setPhone] = useState('');
  const [smsCode, setSmsCode] = useState('');
  const [password, setPassword] = useState('');
  const [cooldown, setCooldown] = useState(0);
  const [cookieInput, setCookieInput] = useState('');

  const activeKeyRef = useRef<string>('');

  const startQr = async (selectedChannel?: string) => {
    setBusy(true);
    setError(null);
    setQrExpired(false);
    setQrStatus('正在生成二维码…');
    try {
      const ch = selectedChannel ?? channel;
      const res = await bridgeApi.createQrLogin(source.id, ch || undefined);
      activeKeyRef.current = res.key;
      setQrData(res);
      setQrStatus(res.prompt || '请使用对应平台手机 App 扫描二维码');
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setQrStatus('生成二维码失败');
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (mode !== 'qr') return;
    void startQr(channel);
    return () => {
      if (activeKeyRef.current) {
        void bridgeApi.cancelQrLogin(source.id, activeKeyRef.current).catch(() => undefined);
        activeKeyRef.current = '';
      }
    };
  }, [mode, channel, source.id]);

  useEffect(() => {
    if (mode !== 'qr' || !qrData?.key || qrExpired) return;
    let alive = true;
    const timer = window.setInterval(async () => {
      try {
        const res = await bridgeApi.pollQrLogin(source.id, qrData.key);
        if (!alive) return;
        if (res.status === 'scanned') {
          setQrStatus(res.message || '已扫码，请在手机端确认登录');
        } else if (res.status === 'expired') {
          setQrExpired(true);
          setQrStatus('二维码已过期，请点击刷新');
        } else if (res.status === 'confirmed') {
          activeKeyRef.current = '';
          setQrStatus('登录成功，正在同步账号信息…');
          window.clearInterval(timer);
          onSuccess(res.profile?.nickname || res.nickname || undefined);
        } else if (res.status === 'error') {
          setError(res.message || '扫码状态异常');
        }
      } catch {
        // 轮询网络抖动忽略单次错误
      }
    }, 1500);

    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [mode, qrData?.key, qrExpired, source.id, onSuccess]);

  useEffect(() => {
    if (cooldown <= 0) return;
    const id = window.setInterval(() => setCooldown((c) => Math.max(0, c - 1)), 1000);
    return () => window.clearInterval(id);
  }, [cooldown]);

  const handleSendSms = async () => {
    if (!phone.trim()) return;
    setBusy(true);
    setError(null);
    try {
      await bridgeApi.sendSmsCode(source.id, phone.trim(), countryCode.trim() || '86');
      setCooldown(60);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleSmsLogin = async () => {
    if (!phone.trim() || !smsCode.trim()) return;
    setBusy(true);
    setError(null);
    try {
      const res = await bridgeApi.smsLogin(source.id, phone.trim(), smsCode.trim(), countryCode.trim() || '86');
      onSuccess(res.profile?.nickname);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePasswordLogin = async () => {
    if (!phone.trim() || !password) return;
    setBusy(true);
    setError(null);
    try {
      const res = await bridgeApi.passwordLogin(source.id, phone.trim(), password, countryCode.trim() || '86');
      onSuccess(res.profile?.nickname);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCookieLogin = async () => {
    if (!cookieInput.trim()) return;
    setBusy(true);
    setError(null);
    try {
      const res = await bridgeApi.cookieLogin(source.id, cookieInput.trim());
      onSuccess(res.profile?.nickname);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 120,
        background: 'rgba(8, 10, 16, 0.56)',
        backdropFilter: 'blur(12px)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: 20,
      }}
      onClick={onClose}
    >
      <GlassCard
        className="w-full max-w-[440px] p-6 rounded-[26px]"
        onClick={(e) => e.stopPropagation()}
      >
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 16 }}>
          <div>
            <div style={{ fontSize: 18, fontWeight: 700 }}>登录 {source.name}</div>
            <div style={{ fontSize: 12.5, color: 'var(--text-secondary)', marginTop: 2 }}>
              凭据仅保存在本地 Bridge 沙盒中，登录后可解锁无损音质与歌单同步
            </div>
          </div>
          <button className="btn-icon" aria-label="关闭" onClick={onClose}>
            <X size={18} />
          </button>
        </div>

        {availableModes.length > 1 && (
          <div style={{ marginBottom: 18 }}>
            <LiquidSegmentTabs<LoginMode>
              value={mode}
              onChange={(next) => {
                setError(null);
                setMode(next);
              }}
              options={availableModes}
              ariaLabel="选择登录方式"
            />
          </div>
        )}

        {mode === 'web' && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div
              style={{
                borderRadius: 16,
                padding: '12px 14px',
                background: 'rgba(127, 134, 152, 0.08)',
                border: '1px solid var(--border-subtle)',
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
              }}
            >
              <div style={{ fontSize: 13, fontWeight: 600 }}>
                1. 在官方页面登录您的 {source.name} 账号
              </div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', lineHeight: 1.5 }}>
                {auth.webLoginHint ||
                  `点击下方按钮直达 ${source.name} 官方登录页，支持手机号、通行密钥与扫码登录，凭据仅保存于本地沙盒。`}
              </div>
              <GlassButton
                material="tinted"
                className="bg-[#3f82f8] text-white w-full justify-center"
                icon={<ExternalLink size={14} />}
                iconPosition="start"
                disabled={!auth.webLoginUrl}
                onClick={() => {
                  if (auth.webLoginUrl) window.open(auth.webLoginUrl, '_blank', 'noopener,noreferrer');
                }}
              >
                打开 {source.name} 官方登录页
              </GlassButton>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
              <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                2. 登录后在页面控制台执行提取命令并粘贴 {auth.webLoginTokenLabel || '登录凭据'}
              </span>
              <GlassButton
                size="sm"
                icon={<Copy size={12} />}
                iconPosition="start"
                onClick={() => {
                  const cmd = auth.webLoginExtractScript || 'copy(document.cookie)';
                  void navigator.clipboard?.writeText(cmd).then(() => setCopiedSnippet(true));
                }}
              >
                {copiedSnippet ? '已复制命令' : '复制命令'}
              </GlassButton>
            </div>
            <textarea
              value={cookieInput}
              onChange={(e) => setCookieInput(e.target.value)}
              rows={3}
              placeholder={`在此粘贴 ${auth.webLoginTokenLabel || '登录令牌或 Cookie 凭据'}...`}
              style={{
                width: '100%',
                borderRadius: 14,
                padding: '10px 12px',
                border: '1px solid var(--border-subtle)',
                background: 'rgba(127, 134, 152, 0.08)',
                color: 'var(--text-primary)',
                fontSize: 12.5,
                resize: 'vertical',
                outline: 'none',
              }}
            />
            <GlassButton
              material="tinted"
              className="bg-[#3f82f8] text-white w-full justify-center"
              icon={<CheckCircle2 size={15} />}
              iconPosition="start"
              disabled={busy || !cookieInput.trim()}
              onClick={() => void handleCookieLogin()}
            >
              验证并登录 {source.name}
            </GlassButton>
          </div>
        )}

        {mode === 'qr' && (
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 14 }}>
            {auth.qrChannels.length > 1 && (
              <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', justifyContent: 'center' }}>
                {auth.qrChannels.map((ch) => (
                  <GlassButton
                    key={ch.id}
                    size="sm"
                    material={channel === ch.id ? 'tinted' : 'clear'}
                    className={channel === ch.id ? 'bg-[#3f82f8] text-white' : ''}
                    onClick={() => setChannel(ch.id)}
                  >
                    {ch.label || ch.name || ch.id}
                  </GlassButton>
                ))}
              </div>
            )}

            <div
              style={{
                width: 216,
                height: 216,
                borderRadius: 18,
                background: '#ffffff',
                padding: 12,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                position: 'relative',
                boxShadow: '0 10px 28px rgba(0,0,0,0.18)',
              }}
            >
              {busy && !qrData ? (
                <Loader2 size={28} color="#18191f" style={{ animation: 'spin 1s linear infinite' }} />
              ) : qrData?.imageDataUrl ? (
                <img
                  src={qrData.imageDataUrl}
                  alt="登录二维码"
                  style={{ width: '100%', height: '100%', objectFit: 'contain', imageRendering: 'pixelated' }}
                />
              ) : qrData?.qrSvg ? (
                <div
                  style={{ width: '100%', height: '100%' }}
                  dangerouslySetInnerHTML={{ __html: qrData.qrSvg }}
                />
              ) : (
                <QrCode size={48} color="#9ca3af" />
              )}

              {qrExpired && (
                <div
                  style={{
                    position: 'absolute',
                    inset: 0,
                    borderRadius: 18,
                    background: 'rgba(15, 18, 26, 0.78)',
                    display: 'flex',
                    flexDirection: 'column',
                    alignItems: 'center',
                    justifyContent: 'center',
                    gap: 10,
                    color: '#ffffff',
                  }}
                >
                  <span style={{ fontSize: 13 }}>二维码已过期</span>
                  <GlassButton size="sm" icon={<RefreshCw size={14} />} iconPosition="start" onClick={() => void startQr()}>
                    重新生成
                  </GlassButton>
                </div>
              )}
            </div>

            <div style={{ fontSize: 13, color: 'var(--text-secondary)', textAlign: 'center' }}>{qrStatus}</div>

            <GlassButton size="sm" icon={<RefreshCw size={13} />} iconPosition="start" disabled={busy} onClick={() => void startQr()}>
              刷新二维码
            </GlassButton>
          </div>
        )}

        {mode === 'sms' && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <div className="search-box" style={{ width: 76, height: 40 }}>
                <input
                  value={countryCode}
                  onChange={(e) => setCountryCode(e.target.value)}
                  placeholder="86"
                  aria-label="国际区号"
                />
              </div>
              <div className="search-box" style={{ flex: 1, height: 40 }}>
                <Smartphone size={15} style={{ color: 'var(--text-tertiary)' }} />
                <input
                  value={phone}
                  onChange={(e) => setPhone(e.target.value)}
                  placeholder="输入手机号"
                  aria-label="手机号"
                />
              </div>
            </div>
            <div style={{ display: 'flex', gap: 8 }}>
              <div className="search-box" style={{ flex: 1, height: 40 }}>
                <input
                  value={smsCode}
                  onChange={(e) => setSmsCode(e.target.value)}
                  placeholder="输入短信验证码"
                  aria-label="短信验证码"
                />
              </div>
              <GlassButton
                size="sm"
                className="!h-[40px]"
                disabled={busy || cooldown > 0 || !phone.trim()}
                onClick={() => void handleSendSms()}
              >
                {cooldown > 0 ? `${cooldown}s 后重试` : '发送验证码'}
              </GlassButton>
            </div>
            <GlassButton
              material="tinted"
              className="bg-[#3f82f8] text-white w-full justify-center"
              icon={<CheckCircle2 size={15} />}
              iconPosition="start"
              disabled={busy || !phone.trim() || !smsCode.trim()}
              onClick={() => void handleSmsLogin()}
            >
              验证并登录
            </GlassButton>
          </div>
        )}

        {mode === 'password' && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div style={{ display: 'flex', gap: 8 }}>
              <div className="search-box" style={{ width: 76, height: 40 }}>
                <input
                  value={countryCode}
                  onChange={(e) => setCountryCode(e.target.value)}
                  placeholder="86"
                  aria-label="国际区号"
                />
              </div>
              <div className="search-box" style={{ flex: 1, height: 40 }}>
                <Smartphone size={15} style={{ color: 'var(--text-tertiary)' }} />
                <input
                  value={phone}
                  onChange={(e) => setPhone(e.target.value)}
                  placeholder="输入手机号"
                  aria-label="手机号"
                />
              </div>
            </div>
            <div className="search-box" style={{ height: 40 }}>
              <KeyRound size={15} style={{ color: 'var(--text-tertiary)' }} />
              <input
                type="password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="输入登录密码（本地 MD5 加密提交）"
                aria-label="登录密码"
              />
            </div>
            <GlassButton
              material="tinted"
              className="bg-[#3f82f8] text-white w-full justify-center"
              icon={<CheckCircle2 size={15} />}
              iconPosition="start"
              disabled={busy || !phone.trim() || !password}
              onClick={() => void handlePasswordLogin()}
            >
              手机号密码登录
            </GlassButton>
          </div>
        )}

        {mode === 'cookie' && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div style={{ fontSize: 12.5, color: 'var(--text-secondary)', lineHeight: 1.55 }}>
              粘贴该音乐平台网页端或客户端导出的完整 Cookie 字符串，仅存储在本地沙盒：
            </div>
            <textarea
              value={cookieInput}
              onChange={(e) => setCookieInput(e.target.value)}
              rows={4}
              placeholder="在此粘贴 Cookie / 凭据字符串..."
              style={{
                width: '100%',
                borderRadius: 14,
                padding: '10px 12px',
                border: '1px solid var(--border-subtle)',
                background: 'rgba(127, 134, 152, 0.08)',
                color: 'var(--text-primary)',
                fontSize: 12.5,
                resize: 'vertical',
                outline: 'none',
              }}
            />
            <GlassButton
              material="tinted"
              className="bg-[#3f82f8] text-white w-full justify-center"
              icon={<KeyRound size={15} />}
              iconPosition="start"
              disabled={busy || !cookieInput.trim()}
              onClick={() => void handleCookieLogin()}
            >
              保存并登录账号
            </GlassButton>
          </div>
        )}

        {error && (
          <div style={{ marginTop: 12, fontSize: 12.5, color: '#f87171', textAlign: 'center' }}>{error}</div>
        )}
      </GlassCard>
    </div>
  );
};
