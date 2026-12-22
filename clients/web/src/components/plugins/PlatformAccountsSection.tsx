// 已接入音乐平台账号管理卡片区：展示访客可用状态、扫码/验证码/Cookie 登录入口与平台歌单/红心一键同步。

import React, { useCallback, useEffect, useState } from 'react';
import { CloudDownload, LogIn, LogOut } from 'lucide-react';
import { useApp } from '../../state/AppContext';
import {
  bridgeApi,
  buildProxiedImageUrl,
  type PlatformAuthSummaryItem,
} from '../../services/bridgeApi';
import { PlatformLogo } from '../common/CodaIcons';
import { GlassButton, GlassCard } from '../common/LiquidGlassUI';
import { PlatformAuthModal } from './PlatformAuthModal';

export const PlatformAccountsSection: React.FC = () => {
  const {
    bridgeOnline,
    activeSources,
    refreshAuthSummary,
    isSongLiked,
    toggleLikeSong,
    createLocalPlaylist,
    addSongToLocalPlaylist,
    notify,
    setSelectedSourceId,
    setActiveTab,
  } = useApp();

  const [platforms, setPlatforms] = useState<PlatformAuthSummaryItem[]>([]);
  const [loginTarget, setLoginTarget] = useState<PlatformAuthSummaryItem | null>(null);
  const [syncingId, setSyncingId] = useState<string | null>(null);

  const loadSummary = useCallback(async () => {
    if (!bridgeOnline) {
      setPlatforms([]);
      return;
    }
    try {
      const res = await bridgeApi.getAuthSummary();
      setPlatforms(res.platforms || []);
    } catch {
      setPlatforms([]);
    }
  }, [bridgeOnline]);

  useEffect(() => {
    void loadSummary();
  }, [loadSummary, activeSources]);

  const handleSyncLibrary = async (item: PlatformAuthSummaryItem) => {
    setSyncingId(item.source.id);
    try {
      const lib = await bridgeApi.fetchSourceLibrary(item.source.id);
      let likedImported = 0;
      for (const s of lib.likedSongs || []) {
        const song = { ...s, sourceId: s.sourceId || item.source.id };
        if (!isSongLiked(song)) {
          toggleLikeSong(song);
          likedImported += 1;
        }
      }
      let playlistsCreated = 0;
      for (const pl of (lib.playlists || []).slice(0, 8)) {
        const created = createLocalPlaylist(
          `${pl.title} · ${item.source.shortName}`,
          pl.description || `同步自 ${item.source.name}`
        );
        playlistsCreated += 1;
        try {
          const detail = await bridgeApi.invokeSource<{ songs?: typeof lib.likedSongs }>(
            item.source.id,
            'catalog@1',
            'getPlaylistDetail',
            [pl]
          );
          for (const track of (detail?.songs || []).slice(0, 80)) {
            addSongToLocalPlaylist(created.id, { ...track, sourceId: track.sourceId || item.source.id });
          }
        } catch {
          // 忽略无法展开详情的歌单
        }
      }
      notify(`已同步「${item.source.name}」：新增喜欢 ${likedImported} 首，歌单 ${playlistsCreated} 个`);
    } catch (err) {
      notify(`同步资料库失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setSyncingId(null);
    }
  };

  const handleLogout = async (item: PlatformAuthSummaryItem) => {
    try {
      await bridgeApi.logoutAuth(item.source.id);
      notify(`已退出「${item.source.name}」账号，已切回访客模式`);
      await Promise.all([loadSummary(), refreshAuthSummary()]);
    } catch (err) {
      notify(`退出失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  if (platforms.length === 0) return null;

  return (
    <section className="section-block">
      <div className="section-header">
        <h2 className="section-title">已接入平台与账号（{platforms.length}）</h2>
      </div>

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(310px, 1fr))', gap: 14 }}>
        {platforms.map((item) => {
          const { source, auth } = item;
          const nickname = auth.profile?.nickname;

          return (
            <GlassCard key={source.id} className="p-5 rounded-[22px]">
              <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
                    <PlatformLogo
                      sourceId={source.id}
                      name={source.name}
                      size={42}
                      radius={10}
                      fallbackColor={source.palette?.[0]}
                    />
                    <div style={{ minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        <strong style={{ fontSize: 15 }}>{source.name}</strong>
                        {auth.loggedIn ? (
                          <span
                            className="track-tag"
                            style={{ background: 'rgba(52, 211, 153, 0.16)', color: '#34d399' }}
                          >
                            已登录{auth.membership?.label ? ` · ${auth.membership.label}` : ''}
                          </span>
                        ) : (
                          <span className="track-tag">访客音源已就绪</span>
                        )}
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 4 }}>
                        {auth.loggedIn ? (
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                            {buildProxiedImageUrl(auth.profile?.avatarUrl) ? (
                              <img
                                className="sidebar-user-avatar"
                                src={buildProxiedImageUrl(auth.profile?.avatarUrl)}
                                alt={nickname || '听友'}
                                style={{ width: 20, height: 20 }}
                              />
                            ) : (
                              <span
                                className="sidebar-user-avatar sidebar-user-initial"
                                style={{ width: 20, height: 20, fontSize: 10.5 }}
                                aria-hidden="true"
                              >
                                {(nickname || source.shortName || '乐').trim().slice(0, 1).toUpperCase()}
                              </span>
                            )}
                            <span>当前账号：{nickname || '已认证听友'}</span>
                          </span>
                        ) : (
                          '无需登录即可搜索、收听与浏览该平台访客音源'
                        )}
                      </div>
                    </div>
                  </div>
                </div>

                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  <GlassButton
                    size="sm"
                    onClick={() => {
                      setSelectedSourceId(source.id);
                      setActiveTab('home');
                    }}
                  >
                    浏览该平台
                  </GlassButton>

                  {auth.supported && !auth.loggedIn && (
                    <GlassButton
                      size="sm"
                      material="tinted"
                      className="bg-[#3f82f8] text-white"
                      icon={<LogIn size={13} />}
                      iconPosition="start"
                      onClick={() => setLoginTarget(item)}
                    >
                      {auth.webLogin
                        ? source.id === 'itunes'
                          ? 'Apple 官方登录'
                          : '官方页面登录'
                        : auth.qr
                          ? '扫码 / 账号登录'
                          : '登录账号'}
                    </GlassButton>
                  )}

                  {auth.loggedIn && auth.hasLibrary && (
                    <GlassButton
                      size="sm"
                      icon={<CloudDownload size={13} />}
                      iconPosition="start"
                      disabled={syncingId === source.id}
                      onClick={() => void handleSyncLibrary(item)}
                    >
                      {syncingId === source.id ? '同步中…' : '同步歌单与喜欢'}
                    </GlassButton>
                  )}

                  {auth.loggedIn && (
                    <GlassButton
                      size="sm"
                      icon={<LogOut size={13} />}
                      iconPosition="start"
                      onClick={() => void handleLogout(item)}
                    >
                      退出登录
                    </GlassButton>
                  )}
                </div>
              </div>
            </GlassCard>
          );
        })}
      </div>

      {loginTarget && (
        <PlatformAuthModal
          source={loginTarget.source}
          auth={loginTarget.auth}
          onClose={() => setLoginTarget(null)}
          onSuccess={(nick) => {
            setLoginTarget(null);
            notify(`已登录「${loginTarget.source.name}」${nick ? `（${nick}）` : ''}`);
            void Promise.all([loadSummary(), refreshAuthSummary()]);
          }}
        />
      )}
    </section>
  );
};
