// Coda-Omni Web 端根应用：整合动态环境光、三态布局、拖拽导入、悬浮播放器与全屏正在播放页

import React, { useEffect, useState } from 'react';
import { Music2 } from 'lucide-react';
import { AppProvider, useApp } from './state/AppContext';
import { MobileTabBar, MobileTopBar, Sidebar } from './components/layout/NavigationShell';
import { FloatingPlayerBar } from './components/player/FloatingPlayerBar';
import { NowPlayingOverlay } from './components/player/NowPlayingOverlay';
import { QueueDrawer } from './components/player/QueueDrawer';
import { HomePage } from './pages/HomePage';
import { ExplorePage } from './pages/ExplorePage';
import { SearchPage } from './pages/SearchPage';
import { CoverFlowPage } from './pages/CoverFlowPage';
import { LibraryPage } from './pages/LibraryPage';
import { ReportPage } from './pages/ReportPage';
import { PluginsPage } from './pages/PluginsPage';
import { SettingsPage } from './pages/SettingsPage';
import { DetailPage } from './pages/DetailPage';
import { bridgeApi } from './services/bridgeApi';
import { GlassStyles } from './components/common/LiquidGlassUI';
import { CodaIconGrainDefs } from './components/common/CodaIcons';

const AppShell: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    detailRoute,
    closeDetail,
    toasts,
    pluginUpdateStatus,
    retryForcePluginUpdate,
    importLocalAudioFiles,
    refreshBridgeState,
    notify,
  } = useApp();

  const [draggingFile, setDraggingFile] = useState(false);

  // 支持 Ctrl/Cmd+K 快速聚焦搜索，并禁止在非文本输入区域按 Ctrl/Cmd+A 全选界面控件与导航杂框
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        if (detailRoute) closeDetail();
        setActiveTab('search');
        window.dispatchEvent(new CustomEvent('coda:focus-search'));
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'a') {
        const el = document.activeElement as HTMLElement | null;
        const isEditable =
          el instanceof HTMLInputElement ||
          el instanceof HTMLTextAreaElement ||
          Boolean(el?.isContentEditable);
        if (!isEditable) {
          e.preventDefault();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [closeDetail, detailRoute, setActiveTab]);

  const handleDrop = async (e: React.DragEvent) => {
    e.preventDefault();
    setDraggingFile(false);
    const files = Array.from(e.dataTransfer.files);
    if (files.length === 0) return;

    // 自动识别拖入的 .codaplugin 插件包与音频/歌词文件
    const pluginZips = files.filter((f) => f.name.toLowerCase().endsWith('.codaplugin'));
    const otherFiles = files.filter((f) => !f.name.toLowerCase().endsWith('.codaplugin'));

    for (const zip of pluginZips) {
      try {
        await bridgeApi.installPluginZip(zip);
        await refreshBridgeState();
        notify(`已通过拖拽安装插件：${zip.name}`);
      } catch (err) {
        notify(`安装插件失败：${err instanceof Error ? err.message : String(err)}`);
      }
    }

    if (otherFiles.length > 0) {
      await importLocalAudioFiles(otherFiles);
    }
  };

  const renderPage = () => {
    if (detailRoute) return <DetailPage route={detailRoute} />;
    switch (activeTab) {
      case 'home':
        return <HomePage />;
      case 'explore':
        return <ExplorePage />;
      case 'search':
        return <SearchPage />;
      case 'coverflow':
        return <CoverFlowPage />;
      case 'library':
        return <LibraryPage />;
      case 'report':
        return <ReportPage />;
      case 'plugins':
        return <PluginsPage />;
      case 'settings':
        return <SettingsPage />;
      default:
        return <HomePage />;
    }
  };

  return (
    <div
      className="app-shell"
      onDragOver={(e) => {
        e.preventDefault();
        if (!draggingFile) setDraggingFile(true);
      }}
      onDragLeave={(e) => {
        if (e.currentTarget === e.target) setDraggingFile(false);
      }}
      onDrop={(e) => void handleDrop(e)}
    >
      {/* 随封面动态变色的全局环境光 */}
      <div className="ambient-backdrop" aria-hidden="true">
        <div className="ambient-orb orb-1" />
        <div className="ambient-orb orb-2" />
        <div className="ambient-orb orb-3" />
      </div>

      <Sidebar />

      <main className="main-viewport">
        <div className="viewport-top-mist" aria-hidden="true" />
        <div className="viewport-content">
          <MobileTopBar />
          {pluginUpdateStatus && (pluginUpdateStatus.state === 'updating' || pluginUpdateStatus.state === 'failed') && (
            <div
              role="alert"
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 12,
                padding: '10px 16px',
                marginBottom: 14,
                borderRadius: 16,
                background:
                  pluginUpdateStatus.state === 'failed'
                    ? 'rgba(250, 45, 72, 0.16)'
                    : 'rgba(59, 130, 246, 0.16)',
                border:
                  pluginUpdateStatus.state === 'failed'
                    ? '1px solid rgba(250, 45, 72, 0.45)'
                    : '1px solid rgba(59, 130, 246, 0.45)',
                color: 'var(--text-primary)',
                fontSize: 13,
                fontWeight: 600,
              }}
            >
              <span>
                {pluginUpdateStatus.message ||
                  (pluginUpdateStatus.state === 'failed' ? '插件更新失败，请重试' : '正在更新必要插件…')}
              </span>
              {pluginUpdateStatus.state === 'failed' && (
                <button
                  type="button"
                  onClick={() => void retryForcePluginUpdate()}
                  style={{
                    padding: '6px 14px',
                    borderRadius: 999,
                    border: 'none',
                    background: '#fa2d48',
                    color: '#fff',
                    fontSize: 12,
                    fontWeight: 600,
                    cursor: 'pointer',
                    flexShrink: 0,
                  }}
                >
                  重试
                </button>
              )}
            </div>
          )}
          {renderPage()}
        </div>
      </main>

      <QueueDrawer />
      <FloatingPlayerBar />
      <MobileTabBar />
      <NowPlayingOverlay />

      {/* 全局文件拖拽导入浮层 */}
      {draggingFile && (
        <div
          style={{
            position: 'fixed',
            inset: 16,
            zIndex: 110,
            borderRadius: 24,
            border: '2px dashed var(--accent)',
            background: 'rgba(12, 14, 20, 0.82)',
            backdropFilter: 'blur(14px)',
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            color: '#fff',
            pointerEvents: 'none',
          }}
        >
          <div style={{ fontSize: 22, fontWeight: 700, marginBottom: 8 }}>松开以导入文件</div>
          <div style={{ fontSize: 14, opacity: 0.78 }}>
            支持本地音频（MP3 / FLAC / M4A / WAV）、歌词（.lrc / .ttml）或 .codaplugin 插件包
          </div>
        </div>
      )}

      {/* 居中 3 秒自动消失液态玻璃 Toast 提示 */}
      <div className="toast-container" role="region" aria-label="状态通知" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className="toast-item" role="status">
            <span className="toast-icon-badge" aria-hidden="true">
              <Music2 size={14} />
            </span>
            <span className="toast-message">{t.message}</span>
          </div>
        ))}
      </div>
    </div>
  );
};

export const App: React.FC = () => (
  <AppProvider>
    <CodaIconGrainDefs />
    <GlassStyles />
    <AppShell />
  </AppProvider>
);

export default App;
