// 桌面/平板液态玻璃侧边栏 + 手机端 WebGL2 光学透镜液态玻璃导航底栏。

import React, { useEffect, useState } from 'react';
import {
  BarChart3,
  Compass,
  Disc3,
  Home,
  Library,
  Puzzle,
  Search,
  Settings,
  Wifi,
  WifiOff,
} from 'lucide-react';
import { useApp, type NavTab } from '../../state/AppContext';
import { GlassCard, GlassLens, GlassThemeSwitchButton } from '../common/LiquidGlassUI';

const DISCOVER_ITEMS: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
  { id: 'home', label: '推荐', icon: <Home size={18} /> },
  { id: 'explore', label: '探索', icon: <Compass size={18} /> },
  { id: 'search', label: '聚合搜索', icon: <Search size={18} /> },
  { id: 'coverflow', label: '封面流', icon: <Disc3 size={18} /> },
];

const LIBRARY_ITEMS: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
  { id: 'library', label: '音乐库', icon: <Library size={18} /> },
  { id: 'report', label: '听歌报告', icon: <BarChart3 size={18} /> },
];

const SYSTEM_ITEMS: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
  { id: 'plugins', label: '插件与音源', icon: <Puzzle size={18} /> },
  { id: 'settings', label: '设置', icon: <Settings size={18} /> },
];

export const Sidebar: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    bridgeOnline,
    activeSources,
    selectedSourceId,
    setSelectedSourceId,
    likedSongs,
    localTracks,
    localPlaylists,
    openDetail,
    isDarkTheme,
    updatePreferences,
  } = useApp();

  return (
    <aside className="sidebar">
      <div className="brand-header">
        <img src="/icon.svg" alt="Coda-Omni" className="brand-logo" />
        <div style={{ flex: 1, minWidth: 0 }}>
          <div className="brand-title">Coda-Omni</div>
        </div>
        <span className="brand-badge">Web</span>
        <GlassThemeSwitchButton
          isDark={isDarkTheme}
          onToggle={(next) => updatePreferences({ themeMode: next })}
        />
      </div>

      <div className="nav-group">
        <div className="nav-group-label">发现</div>
        {DISCOVER_ITEMS.map((item) => (
          <button
            key={item.id}
            className={`nav-item ${activeTab === item.id ? 'active' : ''}`}
            onClick={() => setActiveTab(item.id)}
          >
            {item.icon}
            <span>{item.label}</span>
          </button>
        ))}
      </div>

      <div className="nav-group">
        <div className="nav-group-label">资料库</div>
        {LIBRARY_ITEMS.map((item) => (
          <button
            key={item.id}
            className={`nav-item ${activeTab === item.id ? 'active' : ''}`}
            onClick={() => setActiveTab(item.id)}
          >
            {item.icon}
            <span>{item.label}</span>
            {item.id === 'library' && likedSongs.length + localTracks.length > 0 && (
              <span className="nav-item-badge">{likedSongs.length + localTracks.length}</span>
            )}
          </button>
        ))}

        {localPlaylists.slice(0, 6).map((pl) => (
          <button
            key={pl.id}
            className="nav-item"
            style={{ paddingLeft: 20, fontSize: 13 }}
            onClick={() =>
              openDetail({
                kind: 'playlist',
                localPlaylistId: pl.id,
                playlist: {
                  id: pl.id,
                  sourceId: 'local',
                  title: pl.title,
                  description: pl.description,
                  coverUrl: pl.coverUrl || pl.songs[0]?.coverUrl,
                  trackCount: pl.songs.length,
                },
              })
            }
          >
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {pl.title}
            </span>
            <span className="nav-item-badge">{pl.songs.length}</span>
          </button>
        ))}
      </div>

      {activeSources.length > 0 && (
        <div className="nav-group">
          <div className="nav-group-label">已接入插件平台</div>
          <button
            className={`nav-item ${selectedSourceId === 'aggregate' ? 'active' : ''}`}
            onClick={() => {
              setSelectedSourceId('aggregate');
              setActiveTab('home');
            }}
          >
            <span>聚合视图</span>
            <span className="nav-item-badge">{activeSources.length}</span>
          </button>
          {activeSources.map((src) => (
            <button
              key={src.id}
              className={`nav-item ${selectedSourceId === src.id ? 'active' : ''}`}
              onClick={() => {
                setSelectedSourceId(src.id);
                setActiveTab('home');
              }}
            >
              <span
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: '50%',
                  background: src.palette?.[0] || 'var(--accent)',
                  flexShrink: 0,
                }}
              />
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {src.name}
              </span>
            </button>
          ))}
        </div>
      )}

      <div className="nav-group" style={{ marginTop: 'auto', marginBottom: 8 }}>
        <div className="nav-group-label">系统</div>
        {SYSTEM_ITEMS.map((item) => (
          <button
            key={item.id}
            className={`nav-item ${activeTab === item.id ? 'active' : ''}`}
            onClick={() => setActiveTab(item.id)}
          >
            {item.icon}
            <span>{item.label}</span>
            {item.id === 'plugins' && <span className="nav-item-badge">{activeSources.length}</span>}
          </button>
        ))}

        <div
          style={{
            marginTop: 10,
            padding: '8px 10px',
            borderRadius: 12,
            background: 'var(--bg-surface)',
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            fontSize: 11.5,
            color: bridgeOnline ? '#4ade80' : 'var(--text-tertiary)',
          }}
        >
          {bridgeOnline ? <Wifi size={14} /> : <WifiOff size={14} />}
          <span>{bridgeOnline ? '插件桥接服务在线' : '离线纯本地模式'}</span>
        </div>
      </div>
    </aside>
  );
};

export const MobileTopBar: React.FC = () => {
  const { activeTab, setActiveTab, isDarkTheme, updatePreferences } = useApp();
  const [isMobile, setIsMobile] = useState(
    () => typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches
  );

  useEffect(() => {
    const mq = window.matchMedia('(max-width: 767px)');
    const onChange = () => setIsMobile(mq.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  if (!isMobile) return null;

  return (
    <header className="mobile-topbar">
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <img src="/icon.svg" alt="Coda-Omni" className="brand-logo" />
        <span className="brand-title">Coda-Omni</span>
      </div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
        <button
          className={`btn-icon ${activeTab === 'coverflow' ? 'active' : ''}`}
          title="封面流"
          aria-label="封面流"
          onClick={() => setActiveTab('coverflow')}
        >
          <Disc3 size={17} />
        </button>
        <button
          className={`btn-icon ${activeTab === 'report' ? 'active' : ''}`}
          title="听歌报告"
          aria-label="听歌报告"
          onClick={() => setActiveTab('report')}
        >
          <BarChart3 size={17} />
        </button>
        <button
          className={`btn-icon ${activeTab === 'settings' ? 'active' : ''}`}
          title="设置"
          aria-label="设置"
          onClick={() => setActiveTab('settings')}
        >
          <Settings size={17} />
        </button>
        <GlassThemeSwitchButton
          isDark={isDarkTheme}
          onToggle={(next) => updatePreferences({ themeMode: next })}
        />
      </div>
    </header>
  );
};

export const MobileTabBar: React.FC = () => {
  const { activeTab, setActiveTab } = useApp();
  const [isMobile, setIsMobile] = useState(
    () => typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches
  );

  useEffect(() => {
    const mq = window.matchMedia('(max-width: 767px)');
    const onChange = () => setIsMobile(mq.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  if (!isMobile) return null;

  const items: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
    { id: 'home', label: '推荐', icon: <Home size={18} /> },
    { id: 'explore', label: '探索', icon: <Compass size={18} /> },
    { id: 'search', label: '搜索', icon: <Search size={18} /> },
    { id: 'library', label: '音乐库', icon: <Library size={18} /> },
    { id: 'plugins', label: '插件', icon: <Puzzle size={18} /> },
  ];

  return (
    <GlassCard
      live
      blur={4}
      className="mobile-tabbar !p-1.5 rounded-[26px]"
      role="tablist"
      aria-label="主导航"
    >
      <div data-glass-host="" className="relative isolate grid w-full grid-cols-5 items-center">
        <GlassLens value={activeTab} />
        {items.map((item) => {
          const selected = activeTab === item.id;
          return (
            <button
              key={item.id}
              role="tab"
              aria-selected={selected}
              className={`mobile-tab-btn relative ${selected ? 'active' : ''}`}
              onClick={() => setActiveTab(item.id)}
            >
              {selected && (
                <span
                  aria-hidden
                  data-glass-highlight=""
                  className="absolute inset-0 rounded-[18px] bg-[#fc3c44]/18 [[data-glass-moving]_&]:opacity-0"
                />
              )}
              <span className="relative z-20 flex flex-col items-center gap-0.5">
                {item.icon}
                <span>{item.label}</span>
              </span>
            </button>
          );
        })}
      </div>
    </GlassCard>
  );
};
