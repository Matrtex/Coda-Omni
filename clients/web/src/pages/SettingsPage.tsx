// 设置页：统一音质偏好、AutoMix、歌词选项、外观、开放跨端同步与非商业许可声明

import React, { useRef } from 'react';
import { CloudDownload, CloudUpload, Download, ShieldCheck, Upload } from 'lucide-react';
import { QUALITY_DISPLAY_NAME, QUALITY_ORDER } from '@coda-omni/core';
import type { Quality } from '@coda-omni/core';
import { useApp } from '../state/AppContext';

export const SettingsPage: React.FC = () => {
  const {
    preferences,
    updatePreferences,
    bridgeOnline,
    syncToBridge,
    syncFromBridge,
    exportSnapshotJson,
    importSnapshotJson,
    notify,
  } = useApp();

  const importRef = useRef<HTMLInputElement>(null);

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

  return (
    <div className="page-container" style={{ maxWidth: 880 }}>
      <div className="page-header">
        <div>
          <h1 className="page-title">设置</h1>
          <p className="page-subtitle">音质策略、AutoMix、歌词呈现、跨平台同步与许可说明</p>
        </div>
      </div>

      {/* 播放与音质 */}
      <section className="glass-panel section-block">
        <h2 className="section-title" style={{ fontSize: 17, marginBottom: 16 }}>
          音质与播放体验
        </h2>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
          <div>
            <div style={{ fontSize: 13.5, fontWeight: 600, marginBottom: 8 }}>期望音质档位</div>
            <div className="pill-tabs">
              {QUALITY_ORDER.filter((q) => q !== 'jyeffect' && q !== 'sky').map((q: Quality) => (
                <button
                  key={q}
                  className={`pill-tab ${!preferences.alwaysHighestQuality && preferences.preferredQuality === q ? 'active' : ''}`}
                  onClick={() => updatePreferences({ preferredQuality: q, alwaysHighestQuality: false })}
                >
                  {QUALITY_DISPLAY_NAME[q]}
                </button>
              ))}
              <button
                className={`pill-tab ${preferences.alwaysHighestQuality ? 'active' : ''}`}
                onClick={() => updatePreferences({ alwaysHighestQuality: true })}
              >
                始终最高
              </button>
            </div>
          </div>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', cursor: 'pointer' }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>优先全景声（Spatial Audio）</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>音源支持全景声混音时优先选择</div>
            </div>
            <input
              type="checkbox"
              checked={preferences.preferSpatialAudio}
              onChange={(e) => updatePreferences({ preferSpatialAudio: e.target.checked })}
            />
          </label>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', cursor: 'pointer' }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>AutoMix / 平滑交叉淡化</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>歌曲尾声与下一首自然衔接过渡</div>
            </div>
            <input
              type="checkbox"
              checked={preferences.autoMixEnabled}
              onChange={(e) => updatePreferences({ autoMixEnabled: e.target.checked })}
            />
          </label>

          {preferences.autoMixEnabled && (
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
              <span style={{ fontSize: 13, color: 'var(--text-secondary)' }}>
                交叉淡化时长：{preferences.crossfadeSeconds} 秒
              </span>
              <input
                type="range"
                min={0}
                max={12}
                step={1}
                value={preferences.crossfadeSeconds}
                style={{ width: 200, accentColor: 'var(--accent)' }}
                onChange={(e) => updatePreferences({ crossfadeSeconds: Number(e.target.value) })}
              />
            </div>
          )}
        </div>
      </section>

      {/* 歌词与外观 */}
      <section className="glass-panel section-block">
        <h2 className="section-title" style={{ fontSize: 17, marginBottom: 16 }}>
          歌词与外观
        </h2>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
            <span style={{ fontSize: 14, fontWeight: 500 }}>界面主题</span>
            <div className="pill-tabs">
              {(
                [
                  ['dark', '深色'],
                  ['light', '浅色'],
                  ['system', '跟随系统'],
                ] as const
              ).map(([m, label]) => (
                <button
                  key={m}
                  className={`pill-tab ${preferences.themeMode === m ? 'active' : ''}`}
                  onClick={() => updatePreferences({ themeMode: m })}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>

          <label style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', cursor: 'pointer' }}>
            <div>
              <div style={{ fontSize: 14, fontWeight: 500 }}>自动过滤片头作词/作曲与版权声明行</div>
              <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>让歌词界面只保留纯净正文</div>
            </div>
            <input
              type="checkbox"
              checked={preferences.lyricsFilterMetadata}
              onChange={(e) => updatePreferences({ lyricsFilterMetadata: e.target.checked })}
            />
          </label>

          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 16 }}>
            <span style={{ fontSize: 13.5 }}>歌词字号缩放：{Math.round(preferences.lyricsFontScale * 100)}%</span>
            <input
              type="range"
              min={0.8}
              max={1.35}
              step={0.05}
              value={preferences.lyricsFontScale}
              style={{ width: 200, accentColor: 'var(--accent)' }}
              onChange={(e) => updatePreferences({ lyricsFontScale: Number(e.target.value) })}
            />
          </div>
        </div>
      </section>

      {/* 开放跨端同步（替代 Apple iCloud） */}
      <section className="glass-panel section-block">
        <h2 className="section-title" style={{ fontSize: 17, marginBottom: 8 }}>
          跨平台资料同步与备份
        </h2>
        <p style={{ margin: '0 0 16px', fontSize: 13, color: 'var(--text-secondary)' }}>
          替代苹果生态私有 iCloud，使用开放快照格式在 Web、Windows、Linux、Android、手表、小程序与轻应用间共享我喜欢、自建歌单、听歌报告与偏好设置。
        </p>

        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap' }}>
          <button
            className="btn btn-primary"
            disabled={!bridgeOnline}
            onClick={() =>
              void syncToBridge().catch((e) => notify(`同步上传失败：${e instanceof Error ? e.message : String(e)}`))
            }
          >
            <CloudUpload size={15} />
            <span>上传到同步服务</span>
          </button>
          <button
            className="btn btn-glass"
            disabled={!bridgeOnline}
            onClick={() =>
              void syncFromBridge().catch((e) => notify(`同步拉取失败：${e instanceof Error ? e.message : String(e)}`))
            }
          >
            <CloudDownload size={15} />
            <span>从同步服务恢复</span>
          </button>
          <button className="btn btn-glass" onClick={handleExport}>
            <Download size={15} />
            <span>导出 JSON 备份</span>
          </button>
          <button className="btn btn-glass" onClick={() => importRef.current?.click()}>
            <Upload size={15} />
            <span>导入 JSON 备份</span>
          </button>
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
      </section>

      {/* 许可证与关于 */}
      <section className="glass-panel">
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
          <ShieldCheck size={18} style={{ color: 'var(--accent)' }} />
          <h2 className="section-title" style={{ fontSize: 17 }}>
            关于 Coda-Omni 与非商业协议
          </h2>
        </div>
        <p style={{ margin: '0 0 8px', fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.65 }}>
          Coda-Omni 是采用干净室独立重写构建的全平台音乐播放器宿主（Phase 1：Web 与 PWA 端）。
          项目不内置也不发布任何第三方平台插件，严格兼容公开的 <code>.codaplugin</code> 与洛雪自定义音源协议。
        </p>
        <p style={{ margin: 0, fontSize: 13, color: 'var(--text-tertiary)' }}>
          许可证：<strong>PolyForm Noncommercial License 1.0.0</strong>（允许个人学习研究与非商业使用，严禁一切商业用途）。
        </p>
      </section>
    </div>
  );
};
