// 云端热更音乐平台目录卡片区：C 端用户无需填写地址或导入文件，一键点选即可接入或更新平台音源。

import React, { useCallback, useEffect, useState } from 'react';
import { CheckCircle2, Globe, Plus, RefreshCw } from 'lucide-react';
import { useApp } from '../../state/AppContext';
import { bridgeApi, type BootstrapPayload } from '../../services/bridgeApi';
import { GlassButton, GlassCard } from '../common/LiquidGlassUI';

export const CloudCatalogSection: React.FC = () => {
  const { bridgeOnline, activeSources, refreshBridgeState, notify } = useApp();
  const [bootstrap, setBootstrap] = useState<BootstrapPayload | null>(null);
  const [repoInput, setRepoInput] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const reload = useCallback(async () => {
    if (!bridgeOnline) return;
    setLoading(true);
    try {
      const res = await bridgeApi.getBootstrap();
      setBootstrap(res);
    } catch {
      // 忽略离线异常
    } finally {
      setLoading(false);
    }
  }, [bridgeOnline]);

  useEffect(() => {
    void reload();
  }, [reload, activeSources.length]);

  const handleBindCatalog = async () => {
    const url = repoInput.trim();
    if (!url) return;
    setBusyId('__bind__');
    try {
      const res = await bridgeApi.setBootstrapConfig(url);
      setBootstrap(res);
      setRepoInput('');
      notify(`已绑定云端平台目录：${res.catalogName || '音乐平台目录'}`);
    } catch (err) {
      notify(`绑定失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleConnectOne = async (id: string, name: string) => {
    setBusyId(id);
    try {
      await bridgeApi.connectBootstrapPlatforms([id]);
      await refreshBridgeState();
      await reload();
      notify(`已接入「${name}」，免登录即可使用访客音源`);
    } catch (err) {
      notify(`接入失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const available = bootstrap?.availablePlatforms ?? [];

  return (
    <section className="section-block">
      <div className="section-header">
        <h2 className="section-title">
          {bootstrap?.catalogName ? `可接入的音乐平台 · ${bootstrap.catalogName}` : '云端音乐平台目录'}
        </h2>
        {bootstrap?.configured && (
          <GlassButton size="sm" icon={<RefreshCw size={13} />} iconPosition="start" disabled={loading} onClick={() => void reload()}>
            检查热更新
          </GlassButton>
        )}
      </div>

      {available.length > 0 ? (
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))', gap: 12 }}>
          {available.map((item) => (
            <GlassCard key={item.id} className="p-4 rounded-[20px]">
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 15, fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {item.name}
                  </div>
                  <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                    {item.description || '支持访客音源与账号登录'}
                  </div>
                </div>
                {item.installed ? (
                  <span
                    className="track-tag"
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 4,
                      background: 'rgba(52, 211, 153, 0.16)',
                      color: '#34d399',
                      flexShrink: 0,
                    }}
                  >
                    <CheckCircle2 size={12} />
                    已接入
                  </span>
                ) : (
                  <GlassButton
                    size="sm"
                    material="tinted"
                    className="bg-[#fa2d48] text-white"
                    icon={<Plus size={13} />}
                    iconPosition="start"
                    disabled={busyId !== null}
                    onClick={() => void handleConnectOne(item.id, item.name)}
                  >
                    {busyId === item.id ? '接入中…' : '接入'}
                  </GlassButton>
                )}
              </div>
            </GlassCard>
          ))}
        </div>
      ) : (
        <GlassCard className="p-5 rounded-[22px]">
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            <div style={{ fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.6 }}>
              填入云端平台目录地址即可一键发现并热更新全平台音源；发布包在构建时配置默认目录后，用户打开即可自动加载。
            </div>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <div className="search-box" style={{ flex: 1, minWidth: 220, height: 40 }}>
                <Globe size={15} style={{ color: 'var(--text-tertiary)' }} />
                <input
                  value={repoInput}
                  onChange={(e) => setRepoInput(e.target.value)}
                  placeholder="https://example.com/music-catalog.json"
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') void handleBindCatalog();
                  }}
                />
              </div>
              <GlassButton
                size="sm"
                material="tinted"
                className="bg-[#fa2d48] text-white !h-[40px]"
                disabled={!bridgeOnline || busyId !== null || !repoInput.trim()}
                onClick={() => void handleBindCatalog()}
              >
                {busyId === '__bind__' ? '同步中…' : '同步目录'}
              </GlassButton>
            </div>
          </div>
        </GlassCard>
      )}
    </section>
  );
};
