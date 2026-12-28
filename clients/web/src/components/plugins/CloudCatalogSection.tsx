// 插件中心按需下载区：通过开放社区标签自动发现扩展，隐藏地址输入栏，支持首次免责确认与一键下载到本地沙盒。

import React, { useCallback, useEffect, useState } from 'react';
import { CheckCircle2, ChevronDown, ChevronUp, Download, Globe, RefreshCw, ShieldAlert, Trash2 } from 'lucide-react';
import { useApp } from '../../state/AppContext';
import { bridgeApi, type BootstrapPayload, type BootstrapPlatformItem } from '../../services/bridgeApi';
import { formatBootstrapError } from '../../services/bridge/bootstrapError';
import { PlatformLogo } from '../common/CodaIcons';
import { GlassButton, GlassCard } from '../common/LiquidGlassUI';

export const CloudCatalogSection: React.FC = () => {
  const { bridgeOnline, activeSources, refreshBridgeState, notify } = useApp();
  const [bootstrap, setBootstrap] = useState<BootstrapPayload | null>(null);
  const [repoInput, setRepoInput] = useState('');
  const [showCustomSource, setShowCustomSource] = useState(false);
  const [pendingAction, setPendingAction] = useState<(() => Promise<void>) | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const reload = useCallback(
    async (forceRefresh = false) => {
      if (!bridgeOnline) return;
      setLoading(true);
      try {
        const res = await bridgeApi.getBootstrap(forceRefresh);
        setBootstrap(res);
        if (res.repoUrl) {
          setRepoInput(res.repoUrl);
        } else if (res.discoveryMode === 'community') {
          setRepoInput('');
        }
      } catch {
        // 忽略离线异常
      } finally {
        setLoading(false);
      }
    },
    [bridgeOnline]
  );

  useEffect(() => {
    void reload(false);
  }, [reload, activeSources.length]);

  // 支持通过 ?hub=https://... 或 ?hub=codaomni://... 链接直接导入自定义源
  useEffect(() => {
    if (!bridgeOnline || typeof window === 'undefined') return;
    const params = new URLSearchParams(window.location.search);
    const hubParam = params.get('hub')?.trim();
    if (!hubParam) return;
    void bridgeApi
      .setBootstrapConfig(hubParam)
      .then((res) => {
        setBootstrap(res);
        if (res.repoUrl) setRepoInput(res.repoUrl);
        notify(`已通过链接加载扩展目录：${res.catalogName || '社区扩展目录'}`);
      })
      .catch((err) => {
        notify(`加载扩展源失败：${err instanceof Error ? err.message : String(err)}`);
      });
  }, [bridgeOnline, notify]);

  const runWithDisclaimer = (action: () => Promise<void>) => {
    if (bootstrap?.disclaimerAccepted) {
      void action();
      return;
    }
    setPendingAction(() => action);
  };

  const confirmDisclaimer = async () => {
    const fn = pendingAction;
    setPendingAction(null);
    setBootstrap((prev) => (prev ? { ...prev, disclaimerAccepted: true } : prev));
    if (fn) await fn();
  };

  const handleBindCatalog = async () => {
    const url = repoInput.trim();
    setBusyId('__bind__');
    try {
      const res = await bridgeApi.setBootstrapConfig(url, !url);
      setBootstrap(res);
      setRepoInput(res.repoUrl || '');
      notify(url ? `已切换自定义扩展目录：${res.catalogName || '自定义源'}` : '已恢复社区开放标签自动发现');
    } catch (err) {
      notify(`连接失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleResetDiscovery = async () => {
    setBusyId('__reset__');
    try {
      const res = await bridgeApi.setBootstrapConfig('', true);
      setBootstrap(res);
      setRepoInput('');
      notify('已恢复社区开放标签自动发现');
    } catch (err) {
      notify(`恢复失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const executeDownloadOne = async (item: BootstrapPlatformItem) => {
    setBusyId(item.id);
    try {
      await bridgeApi.connectBootstrapPlatforms([item.id], undefined, Boolean(item.updateAvailable), true);
      await refreshBridgeState();
      await reload(false);
      notify(`「${item.name}」已下载并在本地沙盒激活`);
    } catch (err) {
      notify(`下载失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const executeDownloadAll = async () => {
    const pending = (bootstrap?.availablePlatforms ?? []).filter((p) => !p.installed || p.updateAvailable);
    if (pending.length === 0) return;
    setBusyId('__all__');
    try {
      await bridgeApi.connectBootstrapPlatforms(
        pending.map((p) => p.id),
        undefined,
        pending.some((p) => p.updateAvailable),
        true
      );
      await refreshBridgeState();
      await reload(false);
      notify(`已下载 ${pending.length} 个音乐平台插件到本地沙盒`);
    } catch (err) {
      notify(`批量下载失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleUninstall = async (item: BootstrapPlatformItem) => {
    setBusyId(item.id);
    try {
      await bridgeApi.uninstallPlugin(item.id);
      await refreshBridgeState();
      await reload(false);
      notify(`已卸载「${item.name}」并清理本地会话`);
    } catch (err) {
      notify(`卸载失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const available = bootstrap?.availablePlatforms ?? [];
  const hasDownloadable = available.some((p) => !p.installed || p.updateAvailable);
  const isCustom = bootstrap?.discoveryMode === 'custom';

  return (
    <section className="section-block">
      <div className="section-header">
        <div>
          <h2 className="section-title" style={{ marginBottom: 4 }}>
            {bootstrap?.catalogName ? `可下载的音乐平台 · ${bootstrap.catalogName}` : '可下载的音乐平台（社区扩展）'}
          </h2>
          <div style={{ fontSize: 12.5, color: 'var(--text-secondary)' }}>
            {isCustom
              ? '当前使用自定义扩展目录；按需点击下载到本机沙盒即可使用。'
              : '通过开放社区协议自动发现第三方扩展，按需点击下载到本机沙盒运行，零配置即装即用。'}
          </div>
        </div>
        <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
          {hasDownloadable && (
            <GlassButton
              size="sm"
              material="tinted"
              className="bg-[#3f82f8] text-white"
              icon={<Download size={13} />}
              iconPosition="start"
              disabled={busyId !== null}
              onClick={() => runWithDisclaimer(executeDownloadAll)}
            >
              {busyId === '__all__' ? '下载中…' : '一键下载全部'}
            </GlassButton>
          )}
          <GlassButton
            size="sm"
            icon={<RefreshCw size={13} />}
            iconPosition="start"
            disabled={loading || !bridgeOnline}
            onClick={() => void reload(true)}
          >
            {loading ? '发现中…' : '刷新目录'}
          </GlassButton>
        </div>
      </div>

      {available.length > 0 ? (
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(290px, 1fr))', gap: 12 }}>
          {available.map((item) => (
            <GlassCard key={item.id} className="p-4 rounded-[20px]">
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
                  <PlatformLogo
                    sourceId={item.id}
                    name={item.name}
                    iconUrl={item.iconUrl}
                    glyph={item.glyph}
                    size={40}
                    radius={10}
                    fallbackColor={item.brandColor}
                  />
                  <div style={{ minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                      <span
                        style={{
                          fontSize: 15,
                          fontWeight: 600,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {item.name}
                      </span>
                      <span className="track-tag">v{item.version}</span>
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 3 }}>
                      {item.description || '点击下载后在本地沙盒运行'}
                    </div>
                  </div>
                </div>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                  {item.installed && !item.updateAvailable ? (
                    <span
                      className="track-tag"
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 4,
                        background: 'rgba(52, 211, 153, 0.16)',
                        color: '#34d399',
                      }}
                    >
                      <CheckCircle2 size={12} />
                      已下载
                    </span>
                  ) : (
                    <GlassButton
                      size="sm"
                      material="tinted"
                      className="bg-[#3f82f8] text-white"
                      icon={<Download size={13} />}
                      iconPosition="start"
                      disabled={busyId !== null}
                      onClick={() => runWithDisclaimer(() => executeDownloadOne(item))}
                    >
                      {busyId === item.id ? '下载中…' : item.updateAvailable ? '更新' : '点击下载'}
                    </GlassButton>
                  )}
                  {item.installed && (
                    <GlassButton
                      size="sm"
                      icon={<Trash2 size={12} />}
                      disabled={busyId !== null}
                      onClick={() => void handleUninstall(item)}
                    >
                      卸载
                    </GlassButton>
                  )}
                </div>
              </div>
            </GlassCard>
          ))}
        </div>
      ) : (
        <GlassCard className="p-5 rounded-[22px]">
          <div style={{ fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.65 }}>
            {loading
              ? '正在通过开放社区协议自动发现扩展目录…'
              : formatBootstrapError(bootstrap) ??
                '暂未拉取到社区扩展目录。请检查网络或代理设置后点击右上角「刷新目录」，也可展开下方「自定义源 / 深链」手动指定扩展地址。'}
          </div>
          {!loading && isCustom && bootstrap?.error && (
            <div style={{ marginTop: 10 }}>
              <GlassButton size="sm" disabled={!bridgeOnline || busyId !== null} onClick={() => void handleResetDiscovery()}>
                恢复默认社区源
              </GlassButton>
            </div>
          )}
        </GlassCard>
      )}

      <div style={{ marginTop: 10 }}>
        <button
          type="button"
          className="btn-link"
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 5,
            fontSize: 12,
            color: 'var(--text-tertiary)',
            background: 'none',
            border: 'none',
            cursor: 'pointer',
            padding: '4px 2px',
          }}
          onClick={() => setShowCustomSource((v) => !v)}
        >
          <Globe size={13} />
          <span>自定义扩展源 / 深链兜底</span>
          {showCustomSource ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
        </button>

        {showCustomSource && (
          <GlassCard className="p-4 rounded-[18px]" style={{ marginTop: 8 }}>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <div className="search-box" style={{ flex: 1, minWidth: 240, height: 38 }}>
                <Globe size={15} style={{ color: 'var(--text-tertiary)' }} />
                <input
                  value={repoInput}
                  onChange={(e) => setRepoInput(e.target.value)}
                  placeholder="可选：输入自定义 catalog.json 地址或 codaomni://hub?url=... 深链"
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') void handleBindCatalog();
                  }}
                />
              </div>
              <GlassButton
                size="sm"
                material="tinted"
                className="bg-[#3f82f8] text-white !h-[38px]"
                disabled={!bridgeOnline || busyId !== null || !repoInput.trim()}
                onClick={() => void handleBindCatalog()}
              >
                {busyId === '__bind__' ? '连接中…' : '应用自定义源'}
              </GlassButton>
              {isCustom && (
                <GlassButton
                  size="sm"
                  className="!h-[38px]"
                  disabled={!bridgeOnline || busyId !== null}
                  onClick={() => void handleResetDiscovery()}
                >
                  恢复自动发现
                </GlassButton>
              )}
            </div>
          </GlassCard>
        )}
      </div>

      {pendingAction && (
        <div
          style={{
            position: 'fixed',
            inset: 0,
            zIndex: 999,
            background: 'rgba(0,0,0,0.52)',
            backdropFilter: 'blur(8px)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 20,
          }}
          onClick={() => setPendingAction(null)}
        >
          <GlassCard
            className="p-6 rounded-[24px]"
            style={{ maxWidth: 440, width: '100%' }}
            onClick={(e) => e.stopPropagation()}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 10 }}>
              <ShieldAlert size={20} style={{ color: '#f59e0b' }} />
              <strong style={{ fontSize: 16 }}>第三方社区扩展确认</strong>
            </div>
            <p style={{ margin: '0 0 18px', fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.65 }}>
              以下音乐平台扩展由第三方开源社区提供，下载后仅在您本机隔离沙盒中运行。Coda-Omni 本体不内置商业曲库，也不代理或留存任何账号凭据。请遵守各平台用户协议与版权规范。
            </p>
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 10 }}>
              <GlassButton size="sm" onClick={() => setPendingAction(null)}>
                取消
              </GlassButton>
              <GlassButton
                size="sm"
                material="tinted"
                className="bg-[#3f82f8] text-white"
                onClick={() => void confirmDisclaimer()}
              >
                同意并下载
              </GlassButton>
            </div>
          </GlassCard>
        </div>
      )}
    </section>
  );
};
