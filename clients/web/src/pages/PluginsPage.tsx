// 插件与自定义音源中心：采用液态玻璃卡片与三态透镜，兼容 .codaplugin 与洛雪脚本。

import React, { useEffect, useRef, useState } from 'react';
import {
  FileCode2,
  FolderOpen,
  Globe,
  Plus,
  Puzzle,
  RefreshCw,
  ShieldAlert,
  Terminal,
  Trash2,
  Upload,
} from 'lucide-react';
import { resolveLocalizedText } from '@coda-omni/core';
import type { PluginEnableMode, PluginLogEntry, PluginRepoFeed } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi } from '../services/bridgeApi';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';

export const PluginsPage: React.FC = () => {
  const { bridgeOnline, plugins, lxSources, pluginRepos, refreshBridgeState, notify } = useApp();

  const [devDirInput, setDevDirInput] = useState('');
  const [repoUrlInput, setRepoUrlInput] = useState('');
  const [repoFeeds, setRepoFeeds] = useState<Record<string, PluginRepoFeed>>({});
  const [logs, setLogs] = useState<PluginLogEntry[]>([]);
  const [showLogs, setShowLogs] = useState(false);
  const [busy, setBusy] = useState(false);

  const zipInputRef = useRef<HTMLInputElement>(null);
  const lxInputRef = useRef<HTMLInputElement>(null);

  const loadLogs = async () => {
    try {
      const res = await bridgeApi.getLogs();
      setLogs(res.logs);
    } catch {
      // 忽略
    }
  };

  useEffect(() => {
    if (showLogs && bridgeOnline) void loadLogs();
  }, [showLogs, bridgeOnline]);

  const handleInstallZip = async (file: File) => {
    setBusy(true);
    try {
      const res = await bridgeApi.installPluginZip(file);
      notify(`插件「${resolveLocalizedText(res.plugin.manifest.name)}」安装成功`);
      await refreshBridgeState();
    } catch (err) {
      notify(`安装失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleLoadDevDir = async () => {
    if (!devDirInput.trim()) return;
    setBusy(true);
    try {
      const res = await bridgeApi.installPluginDir(devDirInput.trim());
      notify(`已挂载本地插件目录：${resolveLocalizedText(res.plugin.manifest.name)}`);
      setDevDirInput('');
      await refreshBridgeState();
    } catch (err) {
      notify(`加载失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleAddRepo = async () => {
    if (!repoUrlInput.trim()) return;
    setBusy(true);
    try {
      const url = repoUrlInput.trim();
      await bridgeApi.addPluginRepo(url);
      setRepoUrlInput('');
      await refreshBridgeState();
      const { feed } = await bridgeApi.fetchPluginRepo(url);
      setRepoFeeds((prev) => ({ ...prev, [url]: feed }));
      notify(`已添加插件源：${feed.name}`);
    } catch (err) {
      notify(`添加插件源失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleFetchRepo = async (url: string) => {
    setBusy(true);
    try {
      const { feed } = await bridgeApi.fetchPluginRepo(url);
      setRepoFeeds((prev) => ({ ...prev, [url]: feed }));
    } catch (err) {
      notify(`拉取插件源失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleInstallLx = async (file: File) => {
    setBusy(true);
    try {
      const code = await file.text();
      const res = await bridgeApi.installLxSource(code, file.name);
      notify(`已导入自定义音源脚本：${res.source.name}`);
      await refreshBridgeState();
    } catch (err) {
      notify(`导入失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">插件与自定义音源</h1>
          <p className="page-subtitle">
            兼容标准 <code>.codaplugin</code>（格式 1）插件包与洛雪 <code>globalThis.lx</code> 自定义音源脚本
          </p>
        </div>

        <div style={{ display: 'flex', gap: 10 }}>
          <GlassButton size="sm" icon={<Terminal size={14} />} iconPosition="start" onClick={() => setShowLogs((v) => !v)}>
            {showLogs ? '隐藏日志' : '运行日志'}
          </GlassButton>
          <GlassButton size="sm" icon={<RefreshCw size={14} />} iconPosition="start" onClick={() => void refreshBridgeState()}>
            刷新
          </GlassButton>
        </div>
      </div>

      {/* 纯净声明横幅 */}
      <div
        className="glass-panel section-block"
        style={{
          display: 'flex',
          alignItems: 'flex-start',
          gap: 12,
          background: 'rgba(252, 60, 68, 0.08)',
          borderColor: 'rgba(252, 60, 68, 0.24)',
        }}
      >
        <ShieldAlert size={20} style={{ color: 'var(--accent)', flexShrink: 0, marginTop: 2 }} />
        <div style={{ fontSize: 13.5, lineHeight: 1.6 }}>
          <strong>纯净宿主说明：</strong>Coda-Omni 本体不内置、不预置、不发布任何第三方音乐平台插件或插件源。
          以下所有插件均由用户自行准备与导入，并在独立沙盒中按 <code>plugin.json</code> 的权限与{' '}
          <code>hosts</code> 白名单运行。
          {!bridgeOnline && (
            <div style={{ marginTop: 6, color: '#fbbf24' }}>
              提示：当前未检测到本地 Bridge 插件桥接服务（端口 4318），请通过 <code>npm run dev</code> 启动桥接服务以运行插件。
            </div>
          )}
        </div>
      </div>

      {/* 液态玻璃三列导入区 */}
      <div
        className="section-block"
        style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(290px, 1fr))', gap: 16 }}
      >
        <GlassCard className="p-6 rounded-[22px]">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <Upload size={17} style={{ color: 'var(--accent)' }} />
            <strong>安装 .codaplugin 插件包</strong>
          </div>
          <p style={{ margin: '0 0 14px', fontSize: 12.5, color: 'var(--text-secondary)' }}>
            上传本地的 <code>.codaplugin</code> 或标准 <code>.zip</code> 压缩包，自动校验清单与 SHA-256 摘要。
          </p>
          <GlassButton
            material="tinted"
            className="bg-[#fc3c44] text-white"
            icon={<Upload size={15} />}
            iconPosition="start"
            disabled={!bridgeOnline || busy}
            onClick={() => zipInputRef.current?.click()}
          >
            选择 .codaplugin 文件
          </GlassButton>
          <input
            ref={zipInputRef}
            type="file"
            accept=".codaplugin,.zip"
            style={{ display: 'none' }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void handleInstallZip(f);
              e.target.value = '';
            }}
          />
        </GlassCard>

        <GlassCard className="p-6 rounded-[22px]">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <FolderOpen size={17} style={{ color: 'var(--accent)' }} />
            <strong>加载本地插件文件夹</strong>
          </div>
          <p style={{ margin: '0 0 12px', fontSize: 12.5, color: 'var(--text-secondary)' }}>
            输入包含 <code>plugin.json</code> 的本机绝对路径，无需打包即可直接调试。
          </p>
          <div style={{ display: 'flex', gap: 8 }}>
            <div className="search-box" style={{ flex: 1, height: 38 }}>
              <input
                placeholder="例如 D:\coda-plugins\my-plugin"
                value={devDirInput}
                onChange={(e) => setDevDirInput(e.target.value)}
              />
            </div>
            <GlassButton
              size="sm"
              className="!h-[38px]"
              disabled={!bridgeOnline || busy || !devDirInput.trim()}
              onClick={() => void handleLoadDevDir()}
            >
              加载
            </GlassButton>
          </div>
        </GlassCard>

        <GlassCard className="p-6 rounded-[22px]">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <FileCode2 size={17} style={{ color: 'var(--accent)' }} />
            <strong>导入自定义音源脚本（LX）</strong>
          </div>
          <p style={{ margin: '0 0 14px', fontSize: 12.5, color: 'var(--text-secondary)' }}>
            支持标准 <code>globalThis.lx</code> 协议的 <code>.js</code> 自定义音源脚本，用于播放解析与自动换源。
          </p>
          <GlassButton
            icon={<Plus size={15} />}
            iconPosition="start"
            disabled={!bridgeOnline || busy}
            onClick={() => lxInputRef.current?.click()}
          >
            选择 .js 音源脚本
          </GlassButton>
          <input
            ref={lxInputRef}
            type="file"
            accept=".js"
            style={{ display: 'none' }}
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void handleInstallLx(f);
              e.target.value = '';
            }}
          />
        </GlassCard>
      </div>

      {/* 已安装插件列表 */}
      <section className="section-block">
        <div className="section-header">
          <h2 className="section-title">已安装插件（{plugins.length}）</h2>
        </div>

        {plugins.length === 0 ? (
          <GlassCard className="p-9 text-center rounded-[22px]">
            <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
              <Puzzle size={32} style={{ opacity: 0.4, marginBottom: 10 }} />
              <div style={{ color: 'var(--text-secondary)', fontSize: 13.5 }}>
                尚未安装任何 .codaplugin 插件，可通过上方入口导入或添加自定义插件源
              </div>
            </div>
          </GlassCard>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            {plugins.map((p) => (
              <GlassCard key={p.id} className="p-5 rounded-[20px]">
                <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'flex-start',
                      gap: 12,
                      flexWrap: 'wrap',
                    }}
                  >
                    <div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <strong style={{ fontSize: 16 }}>{resolveLocalizedText(p.manifest.name)}</strong>
                        <span className="track-tag">v{p.manifest.version}</span>
                        <span
                          className="track-tag"
                          style={{
                            background: p.active ? 'rgba(74, 222, 128, 0.16)' : 'rgba(248, 113, 113, 0.18)',
                            color: p.active ? '#4ade80' : '#f87171',
                          }}
                        >
                          {p.mode === 'disabled' ? '已停用' : p.active ? '运行中' : '激活失败'}
                        </span>
                      </div>
                      <div style={{ fontSize: 12.5, color: 'var(--text-secondary)', marginTop: 4 }}>
                        {resolveLocalizedText(p.manifest.description) || p.id}
                        {p.manifest.author ? ` · 作者：${p.manifest.author}` : ''}
                      </div>
                      {p.lastError && <div style={{ fontSize: 12, color: '#f87171', marginTop: 6 }}>错误：{p.lastError}</div>}
                    </div>

                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <LiquidSegmentTabs<PluginEnableMode>
                        value={p.mode}
                        ariaLabel="插件状态"
                        onChange={async (m) => {
                          const labels: Record<PluginEnableMode, string> = {
                            enabled: '启用',
                            'match-only': '仅匹配',
                            disabled: '停用',
                          };
                          await bridgeApi.setPluginMode(p.id, m);
                          await refreshBridgeState();
                          notify(`已切换插件状态：${labels[m]}`);
                        }}
                        options={[
                          { value: 'enabled', label: '启用' },
                          { value: 'match-only', label: '仅匹配' },
                          { value: 'disabled', label: '停用' },
                        ]}
                      />

                      <button
                        className="btn-icon"
                        title="卸载插件"
                        onClick={async () => {
                          await bridgeApi.uninstallPlugin(p.id);
                          await refreshBridgeState();
                          notify(`已卸载插件 ${p.id}`);
                        }}
                      >
                        <Trash2 size={16} />
                      </button>
                    </div>
                  </div>

                  <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'center' }}>
                    {p.registeredSources.flatMap((s) =>
                      s.capabilities.map((cap) => (
                        <span key={`${s.id}-${cap}`} className="track-tag">
                          {s.shortName}:{cap}
                        </span>
                      ))
                    )}
                    <span style={{ marginLeft: 'auto', fontSize: 11, color: 'var(--text-tertiary)' }}>
                      SHA-256: {p.sha256.slice(0, 14)}…
                    </span>
                  </div>
                </div>
              </GlassCard>
            ))}
          </div>
        )}
      </section>

      {/* 自定义插件源 */}
      <section className="section-block">
        <div className="section-header">
          <h2 className="section-title">自定义插件源</h2>
        </div>

        <GlassCard className="p-6 rounded-[22px]">
          <div style={{ display: 'flex', gap: 10, marginBottom: 14 }}>
            <div className="search-box" style={{ flex: 1 }}>
              <Globe size={16} style={{ color: 'var(--text-tertiary)' }} />
              <input
                placeholder="输入你自己的插件源 JSON 地址（https://...）"
                value={repoUrlInput}
                onChange={(e) => setRepoUrlInput(e.target.value)}
              />
            </div>
            <GlassButton
              material="tinted"
              className="!h-11 bg-[#fc3c44] text-white"
              disabled={!bridgeOnline || busy || !repoUrlInput.trim()}
              onClick={() => void handleAddRepo()}
            >
              添加源
            </GlassButton>
          </div>

          {pluginRepos.length === 0 ? (
            <div style={{ fontSize: 13, color: 'var(--text-tertiary)' }}>
              暂未添加任何插件源。插件源格式完全兼容 Coda 规范（
              <code>{`{ name, plugins: [{ id, name, version, url, sha256 }] }`}</code>）。
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              {pluginRepos.map((repoUrl) => {
                const feed = repoFeeds[repoUrl];
                return (
                  <div key={repoUrl} style={{ padding: 14, borderRadius: 12, background: 'var(--bg-surface)' }}>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                      <div style={{ fontSize: 13, wordBreak: 'break-all' }}>
                        <strong>{feed?.name || repoUrl}</strong>
                      </div>
                      <div style={{ display: 'flex', gap: 8 }}>
                        <GlassButton size="sm" onClick={() => void handleFetchRepo(repoUrl)}>
                          拉取列表
                        </GlassButton>
                        <button
                          className="btn-icon"
                          onClick={async () => {
                            await bridgeApi.removePluginRepo(repoUrl);
                            await refreshBridgeState();
                          }}
                        >
                          <Trash2 size={15} />
                        </button>
                      </div>
                    </div>

                    {feed && feed.plugins.length > 0 && (
                      <div style={{ marginTop: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
                        {feed.plugins.map((item) => (
                          <div
                            key={`${item.id}-${item.version}`}
                            style={{
                              display: 'flex',
                              justifyContent: 'space-between',
                              alignItems: 'center',
                              padding: '8px 12px',
                              borderRadius: 10,
                              background: 'rgba(255,255,255,0.04)',
                            }}
                          >
                            <div>
                              <div style={{ fontSize: 13.5, fontWeight: 600 }}>
                                {item.name} <span className="track-tag">v{item.version}</span>
                              </div>
                              {item.description && (
                                <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>{item.description}</div>
                              )}
                            </div>
                            <GlassButton
                              size="sm"
                              material="tinted"
                              className="bg-[#fc3c44] text-white"
                              disabled={busy}
                              onClick={async () => {
                                setBusy(true);
                                try {
                                  await bridgeApi.installPluginUrl(item.url, item.sha256);
                                  await refreshBridgeState();
                                  notify(`已安装 ${item.name}`);
                                } catch (err) {
                                  notify(`安装失败：${err instanceof Error ? err.message : String(err)}`);
                                } finally {
                                  setBusy(false);
                                }
                              }}
                            >
                              安装
                            </GlassButton>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </GlassCard>
      </section>

      {lxSources.length > 0 && (
        <section className="section-block">
          <h2 className="section-title" style={{ marginBottom: 14 }}>
            自定义音源脚本（{lxSources.length}）
          </h2>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            {lxSources.map((lx) => (
              <GlassCard key={lx.id} className="p-5 rounded-[20px]">
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12 }}>
                  <div>
                    <strong>{lx.name}</strong> <span className="track-tag">v{lx.version || '1.0'}</span>
                    <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 4 }}>
                      {lx.description || '洛雪协议音源脚本'}
                      {lx.supportedPlatforms.length > 0 ? ` · 支持：${lx.supportedPlatforms.join(', ')}` : ''}
                    </div>
                    {lx.lastError && <div style={{ fontSize: 12, color: '#f87171', marginTop: 4 }}>{lx.lastError}</div>}
                  </div>
                  <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                    <GlassButton
                      size="sm"
                      material={lx.enabled ? 'tinted' : 'clear'}
                      className={lx.enabled ? 'bg-[#fc3c44] text-white' : ''}
                      onClick={async () => {
                        await bridgeApi.toggleLxSource(lx.id, !lx.enabled);
                        await refreshBridgeState();
                      }}
                    >
                      {lx.enabled ? '已启用' : '已停用'}
                    </GlassButton>
                    <button
                      className="btn-icon"
                      onClick={async () => {
                        await bridgeApi.removeLxSource(lx.id);
                        await refreshBridgeState();
                      }}
                    >
                      <Trash2 size={15} />
                    </button>
                  </div>
                </div>
              </GlassCard>
            ))}
          </div>
        </section>
      )}

      {showLogs && (
        <GlassCard className="section-block p-5 rounded-[20px]">
          <div className="section-header" style={{ marginBottom: 10 }}>
            <h3 style={{ margin: 0, fontSize: 15 }}>插件沙盒运行日志</h3>
            <GlassButton size="sm" onClick={() => void loadLogs()}>
              刷新日志
            </GlassButton>
          </div>
          <div
            style={{
              maxHeight: 240,
              overflowY: 'auto',
              fontFamily: 'monospace',
              fontSize: 12,
              display: 'flex',
              flexDirection: 'column',
              gap: 4,
            }}
          >
            {logs.length === 0 ? (
              <div style={{ color: 'var(--text-tertiary)' }}>暂无插件日志</div>
            ) : (
              logs.map((l, idx) => (
                <div key={`${l.timestamp}-${idx}`} style={{ color: l.level === 'error' ? '#f87171' : 'var(--text-secondary)' }}>
                  [{new Date(l.timestamp).toLocaleTimeString()}] [{l.pluginId}] [{l.level.toUpperCase()}] {l.message}
                </div>
              ))
            )}
          </div>
        </GlassCard>
      )}
    </div>
  );
};
