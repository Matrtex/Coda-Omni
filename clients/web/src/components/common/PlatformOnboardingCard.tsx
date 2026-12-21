// C 端首次启动与空曲库引导面板：自动拉取默认云端平台目录，勾选平台即可免登录听访客音源，零技术门槛。

import React, { useEffect, useRef, useState } from 'react';
import { Check, ChevronDown, ChevronUp, FolderUp, Globe, Loader2, Music2, Upload } from 'lucide-react';
import { resolveLocalizedText } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { bridgeApi, type BootstrapPayload } from '../../services/bridgeApi';
import { GlassButton, GlassCard } from './LiquidGlassUI';

interface PlatformOnboardingCardProps {
  onImportAudioClick: () => void;
}

export const PlatformOnboardingCard: React.FC<PlatformOnboardingCardProps> = ({ onImportAudioClick }) => {
  const { bridgeOnline, refreshBridgeState, setActiveTab, notify } = useApp();
  const [bootstrap, setBootstrap] = useState<BootstrapPayload | null>(null);
  const [loading, setLoading] = useState(false);
  const [repoUrl, setRepoUrl] = useState('');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [busy, setBusy] = useState(false);
  const zipRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!bridgeOnline) return;
    let alive = true;
    setLoading(true);
    bridgeApi
      .getBootstrap()
      .then((res) => {
        if (!alive) return;
        setBootstrap(res);
        setSelectedIds(res.availablePlatforms.map((p) => p.id));
      })
      .catch(() => undefined)
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [bridgeOnline]);

  const handleSaveCatalog = async () => {
    const url = repoUrl.trim();
    if (!url) return;
    setBusy(true);
    try {
      const res = await bridgeApi.setBootstrapConfig(url);
      setBootstrap(res);
      setSelectedIds(res.availablePlatforms.map((p) => p.id));
      setRepoUrl('');
      notify(`已同步「${res.catalogName || '音乐平台目录'}」共 ${res.availablePlatforms.length} 个平台`);
    } catch (err) {
      notify(`拉取平台列表失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleConnectSelected = async () => {
    if (selectedIds.length === 0) return;
    setBusy(true);
    try {
      const res = await bridgeApi.connectBootstrapPlatforms(selectedIds);
      await refreshBridgeState();
      notify(`已接入 ${res.installed.length} 个音乐平台，访客音源已就绪`);
    } catch (err) {
      notify(`接入失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleInstallLocalZip = async (file: File) => {
    setBusy(true);
    try {
      const res = await bridgeApi.installPluginZip(file);
      notify(`已接入「${resolveLocalizedText(res.plugin.manifest.name)}」`);
      await refreshBridgeState();
    } catch (err) {
      notify(`导入失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const toggleId = (id: string) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const available = bootstrap?.availablePlatforms ?? [];

  return (
    <GlassCard className="p-7 rounded-[26px]" style={{ marginTop: 12 }}>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 18, maxWidth: 680, margin: '0 auto' }}>
        <div style={{ textAlign: 'center' }}>
          <div
            style={{
              width: 52,
              height: 52,
              borderRadius: 16,
              background: 'rgba(250, 45, 72, 0.14)',
              color: '#4a8cff',
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              marginBottom: 12,
            }}
          >
            <Music2 size={26} />
          </div>
          <h2 style={{ margin: '0 0 8px', fontSize: 22, fontWeight: 700 }}>
            {available.length > 0 ? '选择你想听的音乐平台' : '接入音乐平台，开始聆听'}
          </h2>
          <p style={{ margin: 0, fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.65 }}>
            {available.length > 0
              ? '勾选平台即可免登录直接听访客音源、搜歌与看歌词；后续随时可在「音乐平台与账号」扫码登录同步个人歌单。'
              : '本客户端为纯净开源宿主，不内置第三方版权音源。绑定你的云端平台目录即可勾选即听，或直接导入本地 .codaplugin / .qplug 插件包。'}
          </p>
        </div>

        {loading && (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8, padding: 12, color: 'var(--text-secondary)', fontSize: 13 }}>
            <Loader2 size={16} style={{ animation: 'spin 1s linear infinite' }} />
            正在同步云端音乐平台列表…
          </div>
        )}

        {/* 零配置云端目录模式：直接展示可勾选音乐平台卡片 */}
        {!loading && available.length > 0 && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(190px, 1fr))', gap: 10 }}>
              {available.map((item) => {
                const picked = selectedIds.includes(item.id);
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => toggleId(item.id)}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 10,
                      padding: '12px 14px',
                      borderRadius: 16,
                      border: picked ? '1px solid rgba(250, 45, 72, 0.72)' : '1px solid var(--border-subtle)',
                      background: picked ? 'rgba(250, 45, 72, 0.12)' : 'rgba(127, 134, 152, 0.08)',
                      color: 'var(--text-primary)',
                      cursor: 'pointer',
                      textAlign: 'left',
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontSize: 14, fontWeight: 600, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {item.name}
                      </div>
                      <div style={{ fontSize: 11.5, color: 'var(--text-secondary)', marginTop: 2 }}>
                        {item.description || '免登录访客即听'}
                      </div>
                    </div>
                    <span
                      style={{
                        width: 22,
                        height: 22,
                        borderRadius: '50%',
                        background: picked ? '#4a8cff' : 'transparent',
                        border: picked ? 'none' : '1px solid var(--text-tertiary)',
                        color: '#ffffff',
                        display: 'inline-flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        flexShrink: 0,
                      }}
                    >
                      {picked && <Check size={13} />}
                    </span>
                  </button>
                );
              })}
            </div>

            <div style={{ display: 'flex', justifyContent: 'center', gap: 10, flexWrap: 'wrap' }}>
              <GlassButton
                size="md"
                material="tinted"
                className="bg-[#3f82f8] text-white"
                disabled={busy || selectedIds.length === 0}
                onClick={() => void handleConnectSelected()}
              >
                {busy ? '正在接入平台…' : `开始听歌（接入所选 ${selectedIds.length} 个平台）`}
              </GlassButton>
              <GlassButton size="md" icon={<FolderUp size={15} />} iconPosition="start" onClick={onImportAudioClick}>
                先听本地无损音乐
              </GlassButton>
            </div>
          </div>
        )}

        {/* 未注入云端默认源时的精简一次性绑定入口 */}
        {!loading && available.length === 0 && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
              <div className="search-box" style={{ flex: 1, minWidth: 240, height: 42 }}>
                <Globe size={15} style={{ color: 'var(--text-tertiary)' }} />
                <input
                  value={repoUrl}
                  onChange={(e) => setRepoUrl(e.target.value)}
                  placeholder="填入默认云端平台目录地址（绑定一次后自动热更新）"
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') void handleSaveCatalog();
                  }}
                />
              </div>
              <GlassButton
                material="tinted"
                className="bg-[#3f82f8] text-white !h-[42px]"
                disabled={!bridgeOnline || busy || !repoUrl.trim()}
                onClick={() => void handleSaveCatalog()}
              >
                {busy ? '同步中…' : '获取平台列表'}
              </GlassButton>
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap', justifyContent: 'center' }}>
              <GlassButton
                size="md"
                icon={<Upload size={15} />}
                iconPosition="start"
                disabled={!bridgeOnline || busy}
                onClick={() => zipRef.current?.click()}
              >
                导入插件包 (.codaplugin / .qplug)
              </GlassButton>
              <GlassButton size="md" icon={<FolderUp size={15} />} iconPosition="start" onClick={onImportAudioClick}>
                导入本地无损音频
              </GlassButton>
              <GlassButton
                size="sm"
                icon={showAdvanced ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
                iconPosition="end"
                onClick={() => setShowAdvanced((v) => !v)}
              >
                更多入口
              </GlassButton>
            </div>

            {showAdvanced && (
              <div style={{ display: 'flex', justifyContent: 'center', gap: 10, flexWrap: 'wrap', paddingTop: 4 }}>
                <GlassButton size="sm" onClick={() => setActiveTab('plugins')}>
                  打开平台与账号中心
                </GlassButton>
              </div>
            )}
          </div>
        )}

        <input
          ref={zipRef}
          type="file"
          accept=".codaplugin,.qplug,.zip"
          style={{ display: 'none' }}
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) void handleInstallLocalZip(f);
            e.target.value = '';
          }}
        />
      </div>
    </GlassCard>
  );
};
