// 桌面/平板磨砂侧边栏 + 手机端液态毛玻璃底栏导航

import React from 'react';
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
  } = useApp();

  return (
    <aside className="sidebar">
      <div className="brand-header">
        <img src="/icon.svg" alt="Coda-Omni" className="brand-logo" />
        <div>
          <div className="brand-title">Coda-Omni</div>
        </div>
        <span className="brand-badge">Web</span>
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
            {item.id === 'plugins' && (
              <span className="nav-item-badge">{activeSources.length}</span>
            )}
          </button>
        ))}

        <div
          style={{
            marginTop: 10,
            padding: '8px 10px',
            borderRadius: 10,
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

export const MobileTabBar: React.FC = () => {
  const { activeTab, setActiveTab } = useApp();
  const items: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
    { id: 'home', label: '推荐', icon: <Home size={18} /> },
    { id: 'explore', label: '探索', icon: <Compass size={18} /> },
    { id: 'search', label: '搜索', icon: <Search size={18} /> },
    { id: 'library', label: '音乐库', icon: <Library size={18} /> },
    { id: 'plugins', label: '插件', icon: <Puzzle size={18} /> },
  ];

  return (
    <nav className="mobile-tabbar" aria-label="主导航">
      {items.map((item) => (
        <button
          key={item.id}
          className={`mobile-tab-btn ${activeTab === item.id ? 'active' : ''}`}
          onClick={() => setActiveTab(item.id)}
        >
          {item.icon}
          <span>{item.label}</span>
        </button>
      ))}
    </nav>
  );
};
