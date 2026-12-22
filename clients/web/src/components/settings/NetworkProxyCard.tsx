// 设置页网络与代理配置卡片：支持跟随系统/自定义 HTTP(S)·SOCKS5/直连、智能分流与三通道连通性延迟实测。

import React, { useEffect, useState } from 'react';
import { Globe, RefreshCw, ShieldCheck } from 'lucide-react';
import {
  bridgeApi,
  type NetworkProxyConfig,
  type ProxyProbeItem,
} from '../../services/bridgeApi';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../common/LiquidGlassUI';

interface NetworkProxyCardProps {
  bridgeOnline: boolean;
  notify: (message: string) => void;
}

export const NetworkProxyCard: React.FC<NetworkProxyCardProps> = ({ bridgeOnline, notify }) => {
  const [config, setConfig] = useState<NetworkProxyConfig>({
    mode: 'system',
    protocol: 'http',
    host: '127.0.0.1',
    port: 7890,
    username: '',
    password: '',
    scope: 'overseas',
  });
  const [detectedSystem, setDetectedSystem] = useState('');
  const [effectiveProxy, setEffectiveProxy] = useState('');
  const [statusMsg, setStatusMsg] = useState('默认跟随系统代理，仅对 GitHub 更新与海外音乐插件启用智能分流');
  const [probes, setProbes] = useState<ProxyProbeItem[]>([]);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    if (!bridgeOnline) return;
    let alive = true;
    void bridgeApi
      .getNetworkProxy()
      .then((res) => {
        if (!alive) return;
        setConfig({
          mode: res.config.mode || 'system',
          protocol: res.config.protocol || 'http',
          host: res.config.host || '127.0.0.1',
          port: res.config.port || 7890,
          username: res.config.username || '',
          password: res.config.password || '',
          scope: res.config.scope || 'overseas',
        });
        setDetectedSystem(res.detectedSystemProxy || '');
        setEffectiveProxy(res.effectiveProxy || '');
        setStatusMsg(
          res.active
            ? `代理已生效（${res.effectiveProxy}），热更新与海外服务无需重启即刻生效`
            : '当前按直连模式访问'
        );
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [bridgeOnline]);

  const handleSave = async (next: NetworkProxyConfig = config) => {
    setSaving(true);
    try {
      const res = await bridgeApi.saveNetworkProxy(next);
      setDetectedSystem(res.detectedSystemProxy || '');
      setEffectiveProxy(res.effectiveProxy || '');
      const msg = res.active
        ? `代理已生效：${res.effectiveProxy}（${next.scope === 'global' ? '全局代理' : '智能分流'}）`
        : next.mode === 'direct'
          ? '已切换为直连模式并立即生效'
          : '已切换为跟随系统模式（当前系统未启用代理）';
      setStatusMsg(msg);
      notify(msg);
    } catch (err) {
      const msg = `保存代理失败：${err instanceof Error ? err.message : String(err)}`;
      setStatusMsg(msg);
      notify(msg);
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async () => {
    setTesting(true);
    setStatusMsg('正在测试 GitHub 更新通道、海外通道与国内通道连通性…');
    try {
      const res = await bridgeApi.testNetworkProxy(config);
      setEffectiveProxy(res.effectiveProxy || '');
      setProbes(res.probes || []);
      const okCount = (res.probes || []).filter((p) => p.ok).length;
      setStatusMsg(`连通性测试完成：${okCount}/${res.probes.length} 条通道可达`);
    } catch (err) {
      setStatusMsg(`测试失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setTesting(false);
    }
  };

  return (
    <GlassCard className="section-block p-6 rounded-[24px]">
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10, marginBottom: 16 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <Globe size={18} style={{ color: 'var(--accent)' }} />
          <h2 className="section-title" style={{ fontSize: 17 }}>
            网络与代理
          </h2>
        </div>
        <span className="track-tag">
          {config.mode === 'direct'
            ? '直连模式'
            : effectiveProxy
              ? `生效：${effectiveProxy}`
              : '未启用代理'}
        </span>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
          <div>
            <div style={{ fontSize: 14, fontWeight: 500 }}>代理模式</div>
            <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
              {config.mode === 'system'
                ? detectedSystem
                  ? `已自动检测系统代理：${detectedSystem}`
                  : '自动读取系统代理或环境变量，未开启时直连'
                : config.mode === 'custom'
                  ? '使用自定义 HTTP / HTTPS / SOCKS5 代理服务器'
                  : '全部网络请求直连，忽略系统代理'}
            </div>
          </div>
          <LiquidSegmentTabs<'system' | 'custom' | 'direct'>
            value={config.mode}
            ariaLabel="代理模式"
            onChange={(mode) => {
              const next = { ...config, mode };
              setConfig(next);
              if (mode !== 'custom') void handleSave(next);
            }}
            options={[
              { value: 'system', label: '跟随系统' },
              { value: 'custom', label: '自定义代理' },
              { value: 'direct', label: '直连' },
            ]}
          />
        </div>

        {config.mode !== 'direct' && (
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>代理生效范围</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                {config.scope === 'global'
                  ? '全部更新通道与音乐平台均经由代理访问'
                  : '推荐：仅 GitHub 更新与海外音乐插件走代理，国内曲库插件直连防版权地区受限'}
              </div>
            </div>
            <LiquidSegmentTabs<'overseas' | 'global'>
              value={config.scope}
              ariaLabel="代理范围"
              onChange={(scope) => {
                const next = { ...config, scope };
                setConfig(next);
                if (next.mode !== 'custom') void handleSave(next);
              }}
              options={[
                { value: 'overseas', label: '智能分流' },
                { value: 'global', label: '全局代理' },
              ]}
            />
          </div>
        )}

        {config.mode === 'custom' && (
          <div
            style={{
              padding: 14,
              borderRadius: 16,
              background: 'var(--bg-surface)',
              border: '1px solid var(--border-subtle)',
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
              <span style={{ fontSize: 13, fontWeight: 600 }}>代理协议与服务器</span>
              <LiquidSegmentTabs<'http' | 'https' | 'socks5'>
                value={config.protocol}
                ariaLabel="代理协议"
                onChange={(protocol) => setConfig({ ...config, protocol })}
                options={[
                  { value: 'http', label: 'HTTP' },
                  { value: 'https', label: 'HTTPS' },
                  { value: 'socks5', label: 'SOCKS5' },
                ]}
              />
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr', gap: 8 }}>
              <input
                className="glass-input"
                value={config.host}
                onChange={(e) => setConfig({ ...config, host: e.target.value })}
                placeholder="主机地址（如 127.0.0.1）"
              />
              <input
                className="glass-input"
                type="number"
                value={config.port}
                onChange={(e) => setConfig({ ...config, port: Number(e.target.value) || 7890 })}
                placeholder="端口（如 7890）"
              />
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
              <input
                className="glass-input"
                value={config.username || ''}
                onChange={(e) => setConfig({ ...config, username: e.target.value })}
                placeholder="用户名（可选）"
              />
              <input
                className="glass-input"
                type="password"
                value={config.password || ''}
                onChange={(e) => setConfig({ ...config, password: e.target.value })}
                placeholder="密码（可选）"
              />
            </div>
          </div>
        )}

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
          <div style={{ fontSize: 12.5, color: 'var(--text-secondary)' }}>{statusMsg}</div>
          <div style={{ display: 'flex', gap: 8 }}>
            <GlassButton
              icon={<RefreshCw size={14} />}
              iconPosition="start"
              disabled={!bridgeOnline || testing}
              onClick={() => void handleTest()}
            >
              {testing ? '测试中…' : '测试连通性'}
            </GlassButton>
            <GlassButton
              material="tinted"
              className="bg-[#3f82f8] text-white"
              icon={<ShieldCheck size={14} />}
              iconPosition="start"
              disabled={!bridgeOnline || saving}
              onClick={() => void handleSave()}
            >
              保存并立即生效
            </GlassButton>
          </div>
        </div>

        {probes.length > 0 && (
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(180px, 1fr))', gap: 8 }}>
            {probes.map((item) => (
              <div
                key={item.name}
                style={{
                  padding: '8px 12px',
                  borderRadius: 12,
                  background: 'var(--bg-surface)',
                  border: '1px solid var(--border-subtle)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  fontSize: 12,
                }}
              >
                <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                  <span
                    style={{
                      width: 7,
                      height: 7,
                      borderRadius: '50%',
                      background: item.ok ? '#22c55e' : '#fa2d48',
                    }}
                  />
                  {item.name}
                </span>
                <span style={{ color: 'var(--text-secondary)', fontWeight: 600 }}>
                  {item.ok ? `${item.latencyMs ?? 0} ms` : item.message || '不可达'}
                </span>
              </div>
            ))}
          </div>
        )}
      </div>
    </GlassCard>
  );
};
