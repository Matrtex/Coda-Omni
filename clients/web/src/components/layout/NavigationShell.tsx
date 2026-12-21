// Apple Music 布局风格液态玻璃侧边栏（顶部搜索栏 + 精炼主导航 + 封面缩略图歌单）与手机端光学透镜底栏。

import React, { useEffect, useState } from 'react';
import {
  BarChart3,
  Compass,
  Disc3,
  Home,
  Library,
  Puzzle,
  Radio,
  Search,
  Settings,
} from 'lucide-react';
import { useApp, type NavTab } from '../../state/AppContext';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import {
  GlassButton,
  GlassLens,
  GlassThemeSwitchButton,
  LiquidGlassCapsule,
} from '../common/LiquidGlassUI';

const PRIMARY_ITEMS: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
  { id: 'home', label: '主页', icon: <Home size={17} /> },
  { id: 'explore', label: '新发现', icon: <Compass size={17} /> },
  { id: 'coverflow', label: '封面流', icon: <Disc3 size={17} /> },
];

const LIBRARY_ITEMS: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
  { id: 'library', label: '音乐库', icon: <Library size={17} /> },
  { id: 'report', label: '听歌报告', icon: <BarChart3 size={17} /> },
];

const SYSTEM_ITEMS: Array<{ id: NavTab; label: string; icon: React.ReactNode }> = [
  { id: 'plugins', label: '平台与账号', icon: <Puzzle size={17} /> },
  { id: 'settings', label: '设置', icon: <Settings size={17} /> },
];

const CodaBrandMark: React.FC<{ isPlaying: boolean; isDark: boolean }> = ({ isPlaying, isDark }) => (
  <span className={`brand-logo ${isPlaying ? 'is-playing' : ''}`} aria-hidden="true">
    <svg viewBox="0 0 256 256" width="30" height="30" fill="none">
      <rect
        x="8"
        y="8"
        width="240"
        height="240"
        rx="58"
        fill={isDark ? '#1c1d23' : '#f4f4f7'}
        stroke={isDark ? 'rgba(255,255,255,0.14)' : 'rgba(18,19,24,0.1)'}
        strokeWidth="4"
      />
      <path
        d="M178.5 74.5 A72 72 0 1 0 173.5 182"
        stroke={isDark ? '#f5f6fa' : '#18191f'}
        strokeWidth="16"
        strokeLinecap="round"
      />
      <g transform="rotate(-11 128 128)" fill={isDark ? '#f5f6fa' : '#18191f'}>
        <rect className="wave-bar w1" x="95" y="114" width="10" height="37" rx="5" />
        <rect className="wave-bar w2" x="114" y="86" width="10.5" height="70" rx="5.25" />
        <rect className="wave-bar w3" x="133" y="106" width="10.5" height="52" rx="5.25" />
        <rect className="wave-bar w4" x="152" y="108" width="9.5" height="32" rx="4.75" />
      </g>
      <circle cx="186" cy="116" r="11" fill="#fa2d48" />
    </svg>
  </span>
);

export const Sidebar: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    bridgeOnline,
    activeSources,
    selectedSourceId,
    setSelectedSourceId,
    localPlaylists,
    openDetail,
    isDarkTheme,
    isPlaying,
    updatePreferences,
  } = useApp();

  return (
    <aside
      className="sidebar ios-crystal-panel"
      aria-label="主导航栏"
      onPointerMove={(e) => {
        const rect = e.currentTarget.getBoundingClientRect();
        e.currentTarget.style.setProperty('--glass-mx', `${Math.round(e.clientX - rect.left)}px`);
        e.currentTarget.style.setProperty('--glass-my', `${Math.round(e.clientY - rect.top)}px`);
        e.currentTarget.style.setProperty('--glass-glow', '1');
      }}
      onPointerLeave={(e) => {
        e.currentTarget.style.setProperty('--glass-glow', '0');
      }}
    >
      <div className="sidebar-scroll">
        <div className="brand-header">
          <CodaBrandMark isPlaying={isPlaying} isDark={isDarkTheme} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="brand-title">Coda-Omni</div>
          </div>
          <GlassThemeSwitchButton
            isDark={isDarkTheme}
            onToggle={(next) => updatePreferences({ themeMode: next })}
          />
        </div>

        {/* Apple Music 经典侧栏顶部水感玻璃搜索入口 */}
        <button
          type="button"
          className="sidebar-search"
          aria-label="搜索歌曲、艺人或专辑"
          onClick={() => setActiveTab('search')}
        >
          <Search size={14} />
          <span>搜索</span>
        </button>

        <div className="nav-group">
          {PRIMARY_ITEMS.map((item) => (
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
            </button>
          ))}
        </div>

        {activeSources.length > 0 && (
          <div className="nav-group">
            <div className="nav-group-label">音乐平台</div>
            <button
              className={`nav-item ${activeTab === 'home' && selectedSourceId === 'aggregate' ? 'active' : ''}`}
              onClick={() => {
                setSelectedSourceId('aggregate');
                setActiveTab('home');
              }}
            >
              <Radio size={15} />
              <span>全部平台</span>
            </button>
            {activeSources.map((src) => (
              <button
                key={src.id}
                className={`nav-item ${activeTab === 'home' && selectedSourceId === src.id ? 'active' : ''}`}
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
                    background: src.palette?.[0] || '#fa2d48',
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

        {localPlaylists.length > 0 && (
          <div className="nav-group">
            <div className="nav-group-label">播放列表</div>
            {localPlaylists.slice(0, 6).map((pl) => {
              const thumb =
                buildProxiedImageUrl(pl.coverUrl || pl.songs[0]?.coverUrl) ||
                generateCoverDataUri(pl.title);
              return (
                <button
                  key={pl.id}
                  className="nav-item"
                  style={{ fontSize: 13 }}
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
                  <img className="sidebar-playlist-thumb" src={thumb} alt="" />
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                    {pl.title}
                  </span>
                </button>
              );
            })}
          </div>
        )}

        <div className="sidebar-footer">
          {SYSTEM_ITEMS.map((item) => (
            <button
              key={item.id}
              className={`nav-item ${activeTab === item.id ? 'active' : ''}`}
              onClick={() => setActiveTab(item.id)}
            >
              {item.icon}
              <span>{item.label}</span>
              {item.id === 'plugins' && (
                <span
                  className="sidebar-status-dot"
                  title={bridgeOnline ? '插件桥接服务在线' : '离线本地模式'}
                  style={{ background: bridgeOnline ? '#34d399' : 'var(--text-tertiary)' }}
                />
              )}
            </button>
          ))}
        </div>
      </div>
    </aside>
  );
};

export const MobileTopBar: React.FC = () => {
  const { activeTab, setActiveTab, isDarkTheme, isPlaying, updatePreferences } = useApp();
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
        <CodaBrandMark isPlaying={isPlaying} isDark={isDarkTheme} />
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
    { id: 'home', label: '主页', icon: <Home size={18} /> },
    { id: 'explore', label: '新发现', icon: <Compass size={18} /> },
    { id: 'library', label: '音乐库', icon: <Library size={18} /> },
    { id: 'plugins', label: '扩展', icon: <Puzzle size={18} /> },
  ];

  const mainValue = items.some((i) => i.id === activeTab) ? activeTab : null;

  return (
    <div className="mobile-dock-wrap">
      <LiquidGlassCapsule
        live
        className="mobile-tabbar !p-1.5 rounded-full"
        role="tablist"
        aria-label="主导航"
      >
        <div data-glass-host="" className="relative isolate grid w-full grid-cols-4 items-center">
          <GlassLens value={mainValue} />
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
                    className="absolute inset-0 rounded-full bg-white/16 dark:bg-white/14 [[data-glass-moving]_&]:opacity-0"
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
      </LiquidGlassCapsule>

      {/* iOS 26 标志性独立圆形悬浮液态玻璃搜索球 */}
      <GlassButton
        size="lg"
        material="clear"
        className={`mobile-search-orb ios-liquid-orb ${
          activeTab === 'search' ? '!text-[#fa2d48]' : 'text-neutral-800 dark:text-white/90'
        }`}
        aria-label="搜索"
        title="搜索"
        onClick={() => setActiveTab('search')}
      >
        <Search size={21} />
      </GlassButton>
    </div>
  );
};
