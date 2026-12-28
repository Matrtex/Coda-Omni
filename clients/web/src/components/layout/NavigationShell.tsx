// Apple Music 布局风格液态玻璃侧边栏（顶部搜索栏 + 精炼主导航 + 封面缩略图歌单）与手机端光学透镜底栏。

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useApp, type NavTab } from '../../state/AppContext';
import { buildProxiedImageUrl, type PlatformAuthSummaryItem } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { resolveLocalPlaylistCover } from '../../services/playlistCover';
import type { CodaIconName } from '@coda-omni/core';
import { CodaIcon, PlatformLogo } from '../common/CodaIcons';
import {
  GlassButton,
  GlassLens,
  GlassThemeSwitchButton,
  LiquidGlassCapsule,
} from '../common/LiquidGlassUI';

function pickActiveLoggedInAccount(
  authPlatforms: PlatformAuthSummaryItem[],
  selectedSourceId: string
): PlatformAuthSummaryItem | null {
  if (selectedSourceId !== 'aggregate') {
    const matched = authPlatforms.find((p) => p.source.id === selectedSourceId && p.auth.loggedIn);
    if (matched) return matched;
  }
  return authPlatforms.find((p) => p.auth.loggedIn) ?? null;
}

const UserAvatarChip: React.FC<{
  account: PlatformAuthSummaryItem;
  size?: number;
}> = ({ account, size = 22 }) => {
  const avatarUrl = buildProxiedImageUrl(account.auth.profile?.avatarUrl);
  const nick = account.auth.profile?.nickname || account.source.shortName || '乐';
  if (avatarUrl) {
    return (
      <img
        className="sidebar-user-avatar"
        src={avatarUrl}
        alt={nick}
        style={{ width: size, height: size }}
      />
    );
  }
  return (
    <span
      className="sidebar-user-avatar sidebar-user-initial"
      style={{ width: size, height: size }}
      aria-hidden="true"
    >
      {nick.trim().slice(0, 1).toUpperCase()}
    </span>
  );
};

const PRIMARY_ITEMS: Array<{ id: NavTab; label: string; icon: CodaIconName }> = [
  { id: 'home', label: '主页', icon: 'home' },
  { id: 'explore', label: '新发现', icon: 'explore' },
  { id: 'coverflow', label: '封面流', icon: 'coverFlow' },
];

const LIBRARY_ITEMS: Array<{ id: NavTab; label: string; icon: CodaIconName }> = [
  { id: 'library', label: '音乐库', icon: 'library' },
  { id: 'report', label: '听歌报告', icon: 'report' },
];

const SYSTEM_ITEMS: Array<{ id: NavTab; label: string; icon: CodaIconName }> = [
  { id: 'plugins', label: '平台与账号', icon: 'platforms' },
  { id: 'settings', label: '设置', icon: 'settings' },
];

const CodaBrandMark: React.FC<{ isPlaying: boolean; isDark: boolean }> = ({ isPlaying, isDark }) => (
  <span className={`brand-logo ${isPlaying ? 'is-playing' : ''}`} aria-hidden="true">
    <svg viewBox="0 0 256 256" width="30" height="30" fill="none">
      <g filter="url(#coda-icon-grain)">
        <rect
          x="8"
          y="8"
          width="240"
          height="240"
          rx="58"
          fill={isDark ? '#141519' : '#F4F5F8'}
        />
        <g transform="translate(6 6)">
          <path
            d="M 188.5 64.5 C 188.5 55.2 180.1 48.2 171.0 50.1 L 106.2 63.2 C 98.3 64.8 92.8 71.7 92.8 79.7 C 92.8 87.8 100.1 93.7 108.1 92.1 L 166.5 80.2 C 169.8 79.5 172.7 82.0 172.7 85.3 L 172.7 134.8 C 167.8 131.6 161.3 130.3 154.5 131.6 C 139.9 134.4 129.6 146.6 131.8 159.2 C 134.0 171.8 147.7 180.0 162.5 177.3 C 177.6 174.5 188.5 162.2 188.5 149.2 Z"
            fill={isDark ? '#9EA3AE' : '#6A707D'}
          />
          <path
            d="M 92.3 114.2 C 92.3 109.8 95.8 106.3 100.2 106.3 C 104.6 106.3 108.1 109.8 108.1 114.2 L 108.1 165.4 C 108.1 178.4 97.3 190.7 82.2 193.5 C 67.4 196.2 53.7 188.0 51.5 175.4 C 49.3 162.8 59.6 150.6 74.2 147.8 C 80.9 146.5 87.4 147.8 92.3 151.0 Z"
            fill={isDark ? '#F6F7FA' : '#141518'}
          />
        </g>
      </g>
    </svg>
  </span>
);

export const Sidebar: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    bridgeOnline,
    activeSources,
    authPlatforms,
    cloudPlaylists,
    selectedSourceId,
    setSelectedSourceId,
    localPlaylists,
    openDetail,
    isDarkTheme,
    isPlaying,
    updatePreferences,
  } = useApp();

  const railRef = useRef<HTMLDivElement>(null);

  const activeAccount = useMemo(
    () => pickActiveLoggedInAccount(authPlatforms, selectedSourceId),
    [authPlatforms, selectedSourceId]
  );

  const filteredCloudPlaylists = useMemo(() => {
    if (selectedSourceId === 'aggregate') return cloudPlaylists;
    return cloudPlaylists.filter((pl) => pl.sourceId === selectedSourceId);
  }, [cloudPlaylists, selectedSourceId]);

  const showLocalPlaylists = selectedSourceId === 'aggregate' ? localPlaylists : [];
  const hasAnySidebarPlaylists = filteredCloudPlaylists.length > 0 || showLocalPlaylists.length > 0;
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({});

  const sourceMap = useMemo(() => {
    const map = new Map<string, (typeof activeSources)[number]>();
    for (const s of activeSources) map.set(s.id, s);
    return map;
  }, [activeSources]);

  const groupedSidebarPlaylists = useMemo(() => {
    const groups = new Map<
      string,
      {
        key: string;
        sourceId: string;
        iconUrl?: string;
        title: string;
        order: number;
        items: Array<{ id: string; title: string; cover?: string; count: number; onOpen: () => void }>;
      }
    >();
    const platformLabel = (sid: string) =>
      sid === 'local' ? '本地' : sourceMap.get(sid)?.shortName || sourceMap.get(sid)?.name || sid;

    for (const pl of filteredCloudPlaylists) {
      const cat = pl.groupName || (pl.isSubscribed ? '收藏的歌单' : '创建的歌单');
      const key = pl.groupId || `${pl.sourceId}:${pl.isSubscribed ? 'subscribed' : 'created'}`;
      const title = selectedSourceId === 'aggregate' ? `${platformLabel(pl.sourceId)} · ${cat}` : cat;
      const order = pl.groupOrder ?? (pl.isSubscribed ? 20 : 10);
      if (!groups.has(key)) {
        groups.set(key, {
          key,
          sourceId: pl.sourceId,
          iconUrl: sourceMap.get(pl.sourceId)?.iconUrl,
          title,
          order,
          items: [],
        });
      }
      groups.get(key)!.items.push({
        id: `cloud-${pl.sourceId}-${pl.id}`,
        title: pl.title,
        cover: buildProxiedImageUrl(pl.coverUrl) || generateCoverDataUri(pl.title),
        count: pl.trackCount || 0,
        onOpen: () => openDetail({ kind: 'playlist', playlist: pl }),
      });
    }
    if (showLocalPlaylists.length > 0) {
      groups.set('local:created', {
        key: 'local:created',
        sourceId: 'local',
        title: '本地歌单',
        order: 90,
        items: showLocalPlaylists.map((pl) => ({
          id: pl.id,
          title: pl.title,
          cover: buildProxiedImageUrl(resolveLocalPlaylistCover(pl)) || generateCoverDataUri(pl.title),
          count: pl.songs.length,
          onOpen: () =>
            openDetail({
              kind: 'playlist',
              localPlaylistId: pl.id,
              playlist: {
                id: pl.id,
                sourceId: 'local',
                title: pl.title,
                description: pl.description,
                coverUrl: resolveLocalPlaylistCover(pl),
                trackCount: pl.songs.length,
              },
            }),
        })),
      });
    }
    return Array.from(groups.values()).sort((a, b) => a.order - b.order || a.title.localeCompare(b.title));
  }, [filteredCloudPlaylists, showLocalPlaylists, selectedSourceId, sourceMap, openDetail]);

  const handleRailWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    const el = railRef.current;
    if (!el || el.scrollWidth <= el.clientWidth) return;
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      e.preventDefault();
      el.scrollBy({ left: e.deltaY * 0.9, behavior: 'smooth' });
    }
  };

  const selectPlatformOnRail = (
    sourceId: string,
    e: React.MouseEvent<HTMLButtonElement>
  ) => {
    e.currentTarget.scrollIntoView({ behavior: 'smooth', inline: 'center', block: 'nearest' });
    setSelectedSourceId(sourceId);
    setActiveTab('home');
  };

  return (
    <aside className="sidebar" aria-label="主导航栏">
      <div className="sidebar-scroll">
        <div className="brand-header">
          <CodaBrandMark isPlaying={isPlaying} isDark={isDarkTheme} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div className="brand-title">Coda-Omni</div>
          </div>
        </div>

        {/* 侧栏顶部搜索入口 */}
        <button
          type="button"
          className="sidebar-search"
          aria-label="搜索歌曲、艺人或专辑"
          onClick={() => setActiveTab('search')}
        >
          <CodaIcon name="search" size={15} />
          <span>搜索</span>
        </button>

        {/* 横向左右羽化渐隐声源轨道（滚轮横滑 + 点击居中微弹，零冗余垂向占位） */}
        {activeSources.length > 0 && (
          <div className="platform-rail-section">
            <div className="platform-rail-header">
              <span>音乐声源</span>
              <button type="button" className="platform-rail-manage" onClick={() => setActiveTab('plugins')}>
                管理
              </button>
            </div>
            <div className="platform-rail-wrap">
              <div ref={railRef} className="platform-rail" onWheel={handleRailWheel}>
                <button
                  type="button"
                  title="全部平台聚合"
                  className={`platform-rail-pill ${selectedSourceId === 'aggregate' ? 'active' : ''}`}
                  onClick={(e) => selectPlatformOnRail('aggregate', e)}
                >
                  <CodaIcon name="allPlatforms" size={16} active={selectedSourceId === 'aggregate'} />
                  {selectedSourceId === 'aggregate' && <span>全部</span>}
                </button>
                {activeSources.map((src) => {
                  const selected = selectedSourceId === src.id;
                  return (
                    <button
                      key={src.id}
                      type="button"
                      title={src.name}
                      className={`platform-rail-pill ${selected ? 'active' : ''}`}
                      onClick={(e) => selectPlatformOnRail(src.id, e)}
                    >
                      <PlatformLogo
                        sourceId={src.id}
                        name={src.name}
                        iconUrl={src.iconUrl}
                        glyph={src.glyph}
                        size={20}
                        radius={5.5}
                        fallbackColor={src.brandColor || src.palette?.[0]}
                      />
                      {selected && <span>{src.shortName || src.name}</span>}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        )}

        <div className="nav-group">
          {PRIMARY_ITEMS.map((item) => {
            const selected = activeTab === item.id;
            return (
              <button
                key={item.id}
                className={`nav-item ${selected ? 'active' : ''}`}
                onClick={() => {
                  if (item.id === 'home' && selectedSourceId !== 'aggregate') {
                    setSelectedSourceId('aggregate');
                  }
                  setActiveTab(item.id);
                }}
              >
                <CodaIcon name={item.icon} size={18} active={selected} />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>

        <div className="nav-group">
          <div className="nav-group-label">资料库</div>
          {LIBRARY_ITEMS.map((item) => {
            const selected = activeTab === item.id;
            return (
              <button
                key={item.id}
                className={`nav-item ${selected ? 'active' : ''}`}
                onClick={() => setActiveTab(item.id)}
              >
                <CodaIcon name={item.icon} size={18} active={selected} />
                <span>{item.label}</span>
              </button>
            );
          })}
        </div>

        {/* 置顶核心个人歌单分区（按平台与创建/收藏分组折叠展示） */}
        <div className="nav-group">
          <div className="nav-group-label">我的歌单</div>
          {hasAnySidebarPlaylists ? (
            <>
              {groupedSidebarPlaylists.map((grp) => {
                const collapsed = Boolean(collapsedGroups[grp.key]);
                return (
                  <div key={grp.key} style={{ marginBottom: 6 }}>
                    <button
                      type="button"
                      className="nav-item"
                      style={{ fontSize: 11.5, paddingBlock: 5, opacity: 0.8 }}
                      onClick={() =>
                        setCollapsedGroups((prev) => ({ ...prev, [grp.key]: !prev[grp.key] }))
                      }
                    >
                      {grp.sourceId !== 'local' && (
                        <PlatformLogo sourceId={grp.sourceId} name={grp.title} iconUrl={grp.iconUrl} size={14} radius={3.5} />
                      )}
                      <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontWeight: 600 }}>
                        {grp.title}
                      </span>
                      <span className="nav-item-badge">
                        {grp.items.length} {collapsed ? '▸' : '▾'}
                      </span>
                    </button>
                    {!collapsed &&
                      grp.items.map((pl) => (
                        <button
                          key={pl.id}
                          className="nav-item"
                          style={{ fontSize: 13 }}
                          onClick={pl.onOpen}
                        >
                          <img className="sidebar-playlist-thumb" src={pl.cover} alt="" />
                          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                            {pl.title}
                          </span>
                          {pl.count > 0 && <span className="nav-item-badge">{pl.count}</span>}
                        </button>
                      ))}
                  </div>
                );
              })}
            </>
          ) : (
            <div className="sidebar-playlist-hint">
              <div className="sidebar-playlist-hint-title">同步你的云端歌单</div>
              <p className="sidebar-playlist-hint-desc">下载音乐平台插件并登录账号，或在音乐库新建歌单，个人收藏将常驻于此</p>
              <button type="button" className="sidebar-playlist-hint-btn" onClick={() => setActiveTab('plugins')}>
                连接账号
              </button>
            </div>
          )}
        </div>

        <div className="sidebar-footer">
          {activeAccount && (
            <button
              type="button"
              className="sidebar-user-strip"
              title={`已登录 ${activeAccount.source.name}`}
              onClick={() => setActiveTab('plugins')}
            >
              <UserAvatarChip account={activeAccount} size={24} />
              <div className="sidebar-user-meta">
                <div className="sidebar-user-name">
                  {activeAccount.auth.profile?.nickname || activeAccount.source.name}
                </div>
                <div className="sidebar-user-sub">
                  {activeAccount.source.shortName}
                  {activeAccount.auth.membership?.label ? ` · ${activeAccount.auth.membership.label}` : ' · 已登录'}
                </div>
              </div>
              <span className="sidebar-status-dot" style={{ background: '#34d399' }} />
            </button>
          )}
          <div className="sidebar-footer-row">
            <div className="sidebar-footer-links">
              {SYSTEM_ITEMS.map((item) => {
                const selected = activeTab === item.id;
                return (
                  <button
                    key={item.id}
                    className={`nav-item ${selected ? 'active' : ''}`}
                    onClick={() => setActiveTab(item.id)}
                  >
                    <CodaIcon name={item.icon} size={18} active={selected} />
                    <span>{item.label}</span>
                    {item.id === 'plugins' && (
                      <span
                        className="sidebar-status-dot"
                        title={bridgeOnline ? '音乐服务在线' : '离线本地模式'}
                        style={{ background: bridgeOnline ? '#34d399' : 'var(--text-tertiary)' }}
                      />
                    )}
                  </button>
                );
              })}
            </div>
            <GlassThemeSwitchButton
              isDark={isDarkTheme}
              onToggle={(next) => updatePreferences({ themeMode: next })}
            />
          </div>
        </div>
      </div>
    </aside>
  );
};

export const MobileTopBar: React.FC = () => {
  const {
    activeTab,
    setActiveTab,
    authPlatforms,
    selectedSourceId,
    isDarkTheme,
    isPlaying,
    updatePreferences,
  } = useApp();
  const [isMobile, setIsMobile] = useState(
    () => typeof window !== 'undefined' && window.matchMedia('(max-width: 767px)').matches
  );

  useEffect(() => {
    const mq = window.matchMedia('(max-width: 767px)');
    const onChange = () => setIsMobile(mq.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  const activeAccount = useMemo(
    () => pickActiveLoggedInAccount(authPlatforms, selectedSourceId),
    [authPlatforms, selectedSourceId]
  );

  if (!isMobile) return null;

  return (
    <header className="mobile-topbar">
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <CodaBrandMark isPlaying={isPlaying} isDark={isDarkTheme} />
        <span className="brand-title">Coda-Omni</span>
      </div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
        {activeAccount && (
          <button
            type="button"
            className="btn-icon"
            title={activeAccount.auth.profile?.nickname || activeAccount.source.name}
            aria-label="已登录账号"
            onClick={() => setActiveTab('plugins')}
          >
            <UserAvatarChip account={activeAccount} size={22} />
          </button>
        )}
        <button
          className={`btn-icon ${activeTab === 'coverflow' ? 'active' : ''}`}
          title="封面流"
          aria-label="封面流"
          onClick={() => setActiveTab('coverflow')}
        >
          <CodaIcon name="coverFlow" size={18} />
        </button>
        <button
          className={`btn-icon ${activeTab === 'report' ? 'active' : ''}`}
          title="听歌报告"
          aria-label="听歌报告"
          onClick={() => setActiveTab('report')}
        >
          <CodaIcon name="report" size={18} />
        </button>
        <button
          className={`btn-icon ${activeTab === 'settings' ? 'active' : ''}`}
          title="设置"
          aria-label="设置"
          onClick={() => setActiveTab('settings')}
        >
          <CodaIcon name="settings" size={18} />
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
    { id: 'home', label: '主页', icon: <CodaIcon name="home" size={19} /> },
    { id: 'explore', label: '新发现', icon: <CodaIcon name="explore" size={19} /> },
    { id: 'library', label: '音乐库', icon: <CodaIcon name="library" size={19} /> },
    { id: 'plugins', label: '平台', icon: <CodaIcon name="platforms" size={19} /> },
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
          activeTab === 'search' ? '!text-[var(--accent)]' : 'text-neutral-800 dark:text-white/90'
        }`}
        aria-label="搜索"
        title="搜索"
        onClick={() => setActiveTab('search')}
      >
        <CodaIcon name="search" size={21} />
      </GlassButton>
    </div>
  );
};
