// 设置页：全面采用液态玻璃卡片、真光学 Switch 开关、RangeSlider 滑块与波浪主题切换。

import React, { useRef, useState } from 'react';
import { CloudDownload, CloudUpload, Download, RefreshCw, ShieldCheck, Sparkles, Upload } from 'lucide-react';
import { QUALITY_DISPLAY_NAME, QUALITY_ORDER } from '@coda-omni/core';
import type { Quality } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { postJson, requestJson } from '../services/bridgeApi';
import {
  GlassButton,
  GlassCard,
  LiquidSegmentTabs,
  RangeSlider,
  Switch,
  triggerLiquidThemeSweep,
} from '../components/common/LiquidGlassUI';
import { NetworkProxyCard } from '../components/settings/NetworkProxyCard';

export const SettingsPage: React.FC = () => {
  const {
    preferences,
    isDarkTheme,
    updatePreferences,
    bridgeOnline,
    syncToBridge,
    syncFromBridge,
    exportSnapshotJson,
    importSnapshotJson,
    notify,
  } = useApp();

  const importRef = useRef<HTMLInputElement>(null);
  const themeSectionRef = useRef<HTMLDivElement>(null);
  const controlTheme = isDarkTheme ? 'dark' : 'light';
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateMsg, setUpdateMsg] = useState('当前版本 v0.1.13 · 点击「检查更新」检测最新发行版与热更新');
  const [latestVersion, setLatestVersion] = useState('v0.1.13');
  const [updateUrl, setUpdateUrl] = useState('https://github.com/Matrtex/Coda-Omni/releases');
  const [hasUpdate, setHasUpdate] = useState(false);

  const handleCheckUpdate = async () => {
    setCheckingUpdate(true);
    setUpdateMsg('正在连接官方发行通道检查最新版本…');
    try {
      const data = await requestJson<{
        latestVersion?: string;
        hasUpdate?: boolean;
        assetUrl?: string;
        releaseUrl?: string;
        message?: string;
      }>('/api/update/check?platform=web&currentVersion=0.1.13');
      setLatestVersion(`v${data.latestVersion || '0.1.13'}`);
      setHasUpdate(Boolean(data.hasUpdate));
      setUpdateUrl(String(data.assetUrl || data.releaseUrl || 'https://github.com/Matrtex/Coda-Omni/releases'));
      setUpdateMsg(String(data.message || '当前已是最新版本 v0.1.13'));
      notify(String(data.message || '检查更新完成'));
    } catch {
      setUpdateMsg('暂时无法连接本地桥接服务，可前往 GitHub Releases 获取各平台最新安装包');
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleHotRefresh = async () => {
    try {
      const data = await postJson<{ message?: string }>('/api/update/hot-refresh', {});
      const msg = String(data.message || '已完成音源适配层与配置热刷新（无需重启）');
      setUpdateMsg(msg);
      notify(msg);
      if ('serviceWorker' in navigator) {
        const reg = await navigator.serviceWorker.getRegistration();
        await reg?.update();
      }
    } catch {
      notify('热刷新失败，请确认桥接服务在线');
    }
  };

  const handleExport = () => {
    const blob = new Blob([exportSnapshotJson()], { type: 'application/json;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `coda-omni-backup-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
    notify('已导出全量资料与偏好备份 JSON');
  };

  const qualityTabValue = preferences.alwaysHighestQuality ? 'highest' : preferences.preferredQuality;

  return (
    <div className="page-container" style={{ maxWidth: 880 }}>
      <div className="page-header">
        <div>
          <h1 className="page-title">设置</h1>
          <p className="page-subtitle">音质策略、AutoMix、液态玻璃控件、跨平台同步与许可说明</p>
        </div>
      </div>

      {/* 播放与音质 */}
      <GlassCard className="section-block p-6 rounded-[24px]">
        <h2 className="section-title" style={{ fontSize: 17, marginBottom: 18 }}>
          音质与播放体验
        </h2>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 22 }}>
          <div style={{ minWidth: 0 }}>
            <div style={{ fontSize: 13.5, fontWeight: 600, marginBottom: 10 }}>期望音质档位</div>
            <LiquidSegmentTabs
              value={qualityTabValue}
              ariaLabel="期望音质"
              wrapOnMobile
              onChange={(val) => {
                if (val === 'highest') updatePreferences({ alwaysHighestQuality: true });
                else updatePreferences({ preferredQuality: val as Quality, alwaysHighestQuality: false });
              }}
              options={[
                ...QUALITY_ORDER.filter((q) => q !== 'jyeffect' && q !== 'sky').map((q) => ({
                  value: q,
                  label: QUALITY_DISPLAY_NAME[q],
                })),
                { value: 'highest', label: '始终最高' },
              ]}
            />
          </div>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>优先全景声（Spatial Audio）</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                音源支持全景声混音时优先选择
              </div>
            </div>
            <Switch
              checked={preferences.preferSpatialAudio}
              onChange={(v) => updatePreferences({ preferSpatialAudio: v })}
              label=""
              color="#4a8cff"
              theme={controlTheme}
            />
          </div>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>AutoMix / 平滑交叉淡化</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                歌曲尾声与下一首自然衔接过渡
              </div>
            </div>
            <Switch
              checked={preferences.autoMixEnabled}
              onChange={(v) => updatePreferences({ autoMixEnabled: v })}
              label=""
              color="#4a8cff"
              theme={controlTheme}
            />
          </div>

          {preferences.autoMixEnabled && (
            <div style={{ width: '100%', maxWidth: 420, minWidth: 0, overflow: 'hidden', paddingInline: 6 }}>
              <RangeSlider
                value={preferences.crossfadeSeconds}
                min={0}
                max={12}
                step={1}
                size="md"
                label="交叉淡化时长（秒）"
                color="#4a8cff"
                theme={controlTheme}
                onChange={(val) => updatePreferences({ crossfadeSeconds: val })}
              />
            </div>
          )}
        </div>
      </GlassCard>

      {/* 歌词与外观 */}
      <GlassCard className="section-block p-6 rounded-[24px]">
        <h2 className="section-title" style={{ fontSize: 17, marginBottom: 18 }}>
          歌词与外观
        </h2>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 22 }}>
          <div
            ref={themeSectionRef}
            style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}
          >
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>界面主题</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>切换时触发液态流光波浪转场</div>
            </div>
            <LiquidSegmentTabs<'dark' | 'light' | 'system'>
              value={preferences.themeMode}
              ariaLabel="界面主题模式"
              onChange={(mode) => {
                const targetIsDark =
                  mode === 'system'
                    ? window.matchMedia('(prefers-color-scheme: dark)').matches
                    : mode === 'dark';
                if (targetIsDark !== isDarkTheme) {
                  triggerLiquidThemeSweep(targetIsDark ? 'dark' : 'light', themeSectionRef.current, () =>
                    updatePreferences({ themeMode: mode })
                  );
                } else {
                  updatePreferences({ themeMode: mode });
                }
              }}
              options={[
                { value: 'dark', label: '深色' },
                { value: 'light', label: '浅色' },
                { value: 'system', label: '跟随系统' },
              ]}
            />
          </div>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>显示双语歌词翻译</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                外文曲目自动在原文下方显示对照中文翻译
              </div>
            </div>
            <Switch
              checked={preferences.lyricsShowTranslation}
              onChange={(v) => updatePreferences({ lyricsShowTranslation: v })}
              label=""
              color="#4a8cff"
              theme={controlTheme}
            />
          </div>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>显示日/韩/外文歌词罗马音</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                解析 TTML 或双语注音轨道中的罗马音辅读行
              </div>
            </div>
            <Switch
              checked={preferences.lyricsShowRomanization}
              onChange={(v) => updatePreferences({ lyricsShowRomanization: v })}
              label=""
              color="#4a8cff"
              theme={controlTheme}
            />
          </div>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>自动过滤片头作词/作曲与版权声明行</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>
                让歌词界面只保留纯净正文
              </div>
            </div>
            <Switch
              checked={preferences.lyricsFilterMetadata}
              onChange={(v) => updatePreferences({ lyricsFilterMetadata: v })}
              label=""
              color="#4a8cff"
              theme={controlTheme}
            />
          </div>

          <div style={{ width: '100%', maxWidth: 420, minWidth: 0, overflow: 'hidden', paddingInline: 6 }}>
            <RangeSlider
              value={Math.round(preferences.lyricsFontScale * 100)}
              min={80}
              max={135}
              step={5}
              size="md"
              label="歌词字号缩放（%）"
              color="#4a8cff"
              theme={controlTheme}
              onChange={(val) => updatePreferences({ lyricsFontScale: val / 100 })}
            />
          </div>
        </div>
      </GlassCard>

      {/* 网络与代理 */}
      <NetworkProxyCard bridgeOnline={bridgeOnline} notify={notify} />

      {/* 开放跨端同步 */}
      <GlassCard className="section-block p-6 rounded-[24px]">
        <h2 className="section-title" style={{ fontSize: 17, marginBottom: 8 }}>
          跨平台资料同步与备份
        </h2>
        <p style={{ margin: '0 0 18px', fontSize: 13, color: 'var(--text-secondary)' }}>
          替代封闭云同步，使用开放快照格式在全平台原生客户端间共享我喜欢、自建歌单、听歌报告与偏好设置。
        </p>

        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
          <GlassButton
            material="tinted"
            className="bg-[#3f82f8] text-white"
            icon={<CloudUpload size={15} />}
            iconPosition="start"
            disabled={!bridgeOnline}
            onClick={() =>
              void syncToBridge().catch((e) => notify(`同步上传失败：${e instanceof Error ? e.message : String(e)}`))
            }
          >
            上传到同步服务
          </GlassButton>
          <GlassButton
            icon={<CloudDownload size={15} />}
            iconPosition="start"
            disabled={!bridgeOnline}
            onClick={() =>
              void syncFromBridge().catch((e) => notify(`同步拉取失败：${e instanceof Error ? e.message : String(e)}`))
            }
          >
            从同步服务恢复
          </GlassButton>
          <GlassButton icon={<Download size={15} />} iconPosition="start" onClick={handleExport}>
            导出 JSON 备份
          </GlassButton>
          <GlassButton icon={<Upload size={15} />} iconPosition="start" onClick={() => importRef.current?.click()}>
            导入 JSON 备份
          </GlassButton>
          <input
            ref={importRef}
            type="file"
            accept=".json"
            style={{ display: 'none' }}
            onChange={async (e) => {
              const f = e.target.files?.[0];
              if (f) {
                try {
                  importSnapshotJson(await f.text());
                } catch (err) {
                  notify(`导入失败：${err instanceof Error ? err.message : String(err)}`);
                }
              }
              e.target.value = '';
            }}
          />
        </div>
      </GlassCard>

      {/* 关于与检查更新 / 热更新 */}
      <GlassCard className="p-6 rounded-[24px]">
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12, marginBottom: 14 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ShieldCheck size={18} style={{ color: 'var(--accent)' }} />
            <h2 className="section-title" style={{ fontSize: 17 }}>
              关于 Coda-Omni 与检查更新
            </h2>
            <span className="track-tag">{latestVersion}</span>
          </div>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            <GlassButton
              material="tinted"
              className="bg-[#3f82f8] text-white"
              icon={<RefreshCw size={14} />}
              iconPosition="start"
              disabled={checkingUpdate}
              onClick={() => void handleCheckUpdate()}
            >
              {checkingUpdate ? '检查中…' : '检查更新'}
            </GlassButton>
            <GlassButton
              icon={<Sparkles size={14} />}
              iconPosition="start"
              onClick={() => void handleHotRefresh()}
            >
              热更新配置
            </GlassButton>
            {hasUpdate && (
              <GlassButton
                icon={<Download size={14} />}
                iconPosition="start"
                onClick={() => window.open(updateUrl, '_blank', 'noopener,noreferrer')}
              >
                下载新安装包
              </GlassButton>
            )}
          </div>
        </div>
        <div
          style={{
            padding: '12px 14px',
            borderRadius: 12,
            background: 'var(--bg-surface)',
            border: '1px solid var(--border-subtle)',
            fontSize: 13,
            marginBottom: 12,
          }}
        >
          {updateMsg}
        </div>
        <p style={{ margin: '0 0 8px', fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.65 }}>
          Coda-Omni 是采用干净室独立构建的全平台原生音乐播放器（覆盖 Windows / macOS / iOS / Android / Linux / Web / 小程序），坚持零 WebView、高性能与液态玻璃设计体系。
        </p>
        <p style={{ margin: 0, fontSize: 13, color: 'var(--text-tertiary)' }}>
          许可证：<strong>PolyForm Noncommercial License 1.0.0</strong>（允许个人学习研究与非商业使用，严禁一切商业用途）。
        </p>
      </GlassCard>
    </div>
  );
};
