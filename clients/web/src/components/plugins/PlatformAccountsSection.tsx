// 已下载音乐平台账号管理卡片区：展示访客可用状态、原生登录入口、歌单同步、启停与卸载。

import React, { useCallback, useEffect, useState } from 'react';
import { CloudDownload, LogIn, LogOut, Power, Trash2 } from 'lucide-react';
import type { Song } from '@coda-omni/core';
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
    refreshBridgeState,
    refreshAuthSummary,
    isSongLiked,
    toggleLikeSong,
    createLocalPlaylist,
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
      const targetPlaylists = (lib.playlists || []).slice(0, 8);
      let playlistsCreated = 0;
      let playlistsFailed = 0;
      let detailFailed = 0;
      for (const pl of targetPlaylists) {
        let tracks: Song[] = [];
        try {
          const detail = await bridgeApi.invokeSource<{ songs?: typeof lib.likedSongs }>(
            item.source.id,
            'catalog@1',
            'getPlaylistDetail',
            [pl]
          );
          tracks = (detail?.songs || []).slice(0, 80).map((track) => ({
            ...track,
            sourceId: track.sourceId || item.source.id,
          }));
        } catch {
          detailFailed += 1;
        }
        const created = createLocalPlaylist(
          `${pl.title} · ${item.source.shortName}`,
          pl.description || `同步自 ${item.source.name}`,
          null,
          tracks,
          true
        );
        if (!created) {
          playlistsFailed = targetPlaylists.length - playlistsCreated;
          break;
        }
        playlistsCreated += 1;
      }
      const notes: string[] = [];
      if (playlistsFailed > 0) notes.push(`${playlistsFailed} 个歌单写入本地存储失败未保存`);
      if (detailFailed > 0) notes.push(`${detailFailed} 个歌单曲目详情拉取失败`);
      const suffix = notes.length > 0 ? `（部分失败：${notes.join('，')}）` : '';
      notify(`已同步「${item.source.name}」：新增喜欢 ${likedImported} 首，保存歌单 ${playlistsCreated} 个${suffix}`);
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

  const handleToggle = async (item: PlatformAuthSummaryItem) => {
    const nextEnabled = item.auth.enabled === false;
    try {
      await bridgeApi.togglePlatform(item.source.id, nextEnabled);
      await Promise.all([refreshBridgeState(), loadSummary()]);
      notify(nextEnabled ? `已开启「${item.source.name}」` : `已停用「${item.source.name}」`);
    } catch (err) {
      notify(`切换状态失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const handleUninstall = async (item: PlatformAuthSummaryItem) => {
    try {
      await bridgeApi.uninstallPlugin(item.source.pluginId || item.source.id);
      await Promise.all([refreshBridgeState(), loadSummary()]);
      notify(`已卸载「${item.source.name}」并清理本地会话`);
    } catch (err) {
      notify(`卸载失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  if (platforms.length === 0) return null;

  return (
    <section className="section-block">
      <div className="section-header">
        <h2 className="section-title">已下载平台与账号（{platforms.length}）</h2>
      </div>

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(310px, 1fr))', gap: 14 }}>
        {platforms.map((item) => {
          const { source, auth } = item;
          const nickname = auth.profile?.nickname;
          const enabled = auth.enabled !== false;
          const loginBtnText =
            auth.loginButtonLabel ||
            (auth.webLogin && !auth.qr && !auth.sms
              ? auth.webLoginTitle || '官方页面登录'
              : auth.qr
                ? '扫码 / 账号登录'
                : '登录账号');

          return (
            <GlassCard key={source.id} className="p-5 rounded-[22px]">
              <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
                    <PlatformLogo
                      sourceId={source.id}
                      name={source.name}
                      iconUrl={source.iconUrl || auth.iconUrl || undefined}
                      glyph={source.glyph}
                      size={42}
                      radius={10}
                      fallbackColor={source.brandColor || auth.brandColor || source.palette?.[0]}
                    />
                    <div style={{ minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        <strong style={{ fontSize: 15 }}>{source.name}</strong>
                        {!enabled ? (
                          <span className="track-tag">已停用</span>
                        ) : auth.loggedIn ? (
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
                          auth.description || '无需登录即可搜索、收听与浏览该平台访客音源'
                        )}
                      </div>
                    </div>
                  </div>
                </div>

                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                  {enabled && (
                    <GlassButton
                      size="sm"
                      onClick={() => {
                        setSelectedSourceId(source.id);
                        setActiveTab('home');
                      }}
                    >
                      浏览该平台
                    </GlassButton>
                  )}

                  {enabled && auth.supported && !auth.loggedIn && (
                    <GlassButton
                      size="sm"
                      material="tinted"
                      className="bg-[#3f82f8] text-white"
                      icon={<LogIn size={13} />}
                      iconPosition="start"
                      onClick={() => setLoginTarget(item)}
                    >
                      {loginBtnText}
                    </GlassButton>
                  )}

                  {enabled && auth.loggedIn && auth.hasLibrary && (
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

                  <GlassButton
                    size="sm"
                    icon={<Power size={13} />}
                    iconPosition="start"
                    onClick={() => void handleToggle(item)}
                  >
                    {enabled ? '停用' : '启用'}
                  </GlassButton>

                  <GlassButton
                    size="sm"
                    icon={<Trash2 size={13} />}
                    iconPosition="start"
                    onClick={() => void handleUninstall(item)}
                  >
                    卸载
                  </GlassButton>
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
