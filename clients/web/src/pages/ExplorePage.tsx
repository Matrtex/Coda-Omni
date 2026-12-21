// 探索页：液态玻璃平台筛选、排行榜、分类歌单与新碟上架。

import React, { useEffect, useState } from 'react';
import { Compass, Puzzle } from 'lucide-react';
import type { Album, Playlist } from '@coda-omni/core';
import { formatArtists } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi } from '../services/bridgeApi';
import { MediaCard } from '../components/common/MediaCard';
import { GlassButton, GlassCard, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';

export const ExplorePage: React.FC = () => {
  const { activeSources, openDetail, setActiveTab } = useApp();
  const [sourceFilter, setSourceFilter] = useState<string>('all');
  const [charts, setCharts] = useState<Playlist[]>([]);
  const [shelves, setShelves] = useState<Array<{ title: string; items: Playlist[] }>>([]);
  const [newAlbums, setNewAlbums] = useState<Album[]>([]);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    const targets = activeSources.filter(
      (s) => s.mode === 'enabled' && (sourceFilter === 'all' || s.id === sourceFilter)
    );
    if (targets.length === 0) {
      setCharts([]);
      setShelves([]);
      setNewAlbums([]);
      return;
    }

    let cancelled = false;
    setLoading(true);

    (async () => {
      const nextCharts: Playlist[] = [];
      const nextShelves: Array<{ title: string; items: Playlist[] }> = [];
      const nextAlbums: Album[] = [];

      await Promise.all(
        targets.map(async (src) => {
          if (src.capabilities.includes('coda.charts@1')) {
            try {
              const list = await bridgeApi.invokeSource<Playlist[]>(src.id, 'coda.charts@1', 'getToplists', []);
              for (const item of list ?? []) {
                nextCharts.push({ ...item, sourceId: src.id, type: 'chart' });
              }
            } catch {
              // 忽略
            }
          }

          if (src.capabilities.includes('explore@1')) {
            try {
              const defs = await bridgeApi.invokeSource<Array<{ id: string; title: string }>>(
                src.id,
                'explore@1',
                'getShelves',
                []
              );
              for (const def of (defs ?? []).slice(0, 3)) {
                const page = await bridgeApi.invokeSource<{ items: Playlist[] }>(
                  src.id,
                  'explore@1',
                  'getSectionItems',
                  [def.id, 0, 12]
                );
                if (page?.items?.length) {
                  nextShelves.push({
                    title: `${src.shortName} · ${def.title}`,
                    items: page.items.map((p) => ({ ...p, sourceId: src.id })),
                  });
                }
              }
            } catch {
              // 忽略
            }
          }

          if (src.capabilities.includes('coda.browse@1')) {
            try {
              const albums = await bridgeApi.invokeSource<Album[]>(src.id, 'coda.browse@1', 'getNewAlbums', [12, 0]);
              for (const a of albums ?? []) {
                nextAlbums.push({ ...a, sourceId: src.id });
              }
            } catch {
              // 忽略
            }
          }
        })
      );

      if (!cancelled) {
        setCharts(nextCharts);
        setShelves(nextShelves);
        setNewAlbums(nextAlbums);
        setLoading(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [activeSources, sourceFilter]);

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">探索</h1>
          <p className="page-subtitle">排行榜、分类歌单与最新发行专辑</p>
        </div>

        {activeSources.length > 0 && (
          <LiquidSegmentTabs
            value={sourceFilter}
            onChange={setSourceFilter}
            ariaLabel="筛选探索平台"
            options={[
              { value: 'all', label: '全部平台' },
              ...activeSources.map((s) => ({ value: s.id, label: s.shortName })),
            ]}
          />
        )}
      </div>

      {activeSources.length === 0 ? (
        <GlassCard className="p-12 text-center rounded-[24px]">
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
            <Compass size={38} style={{ opacity: 0.45, marginBottom: 14 }} />
            <h3 style={{ margin: '0 0 8px', fontSize: 18, fontWeight: 700 }}>尚未接入任何在线平台插件</h3>
            <p style={{ margin: '0 0 20px', color: 'var(--text-secondary)', fontSize: 13.5, maxWidth: 440 }}>
              探索页会自动聚合已启用插件提供的排行榜、分类货架与新碟上架。请先导入你自己的{' '}
              <code>.codaplugin</code> 插件。
            </p>
            <GlassButton
              material="tinted"
              className="bg-[#fa2d48] text-white"
              icon={<Puzzle size={16} />}
              iconPosition="start"
              onClick={() => setActiveTab('plugins')}
            >
              管理插件
            </GlassButton>
          </div>
        </GlassCard>
      ) : loading ? (
        <GlassCard className="p-12 text-center rounded-[22px]">
          <span style={{ color: 'var(--text-secondary)' }}>正在从已启用插件加载探索内容...</span>
        </GlassCard>
      ) : (
        <>
          {charts.length > 0 && (
            <section className="section-block">
              <div className="section-header">
                <h2 className="section-title">排行榜</h2>
              </div>
              <div className="card-grid">
                {charts.map((pl) => (
                  <MediaCard
                    key={`${pl.sourceId}-${pl.id}`}
                    title={pl.title}
                    subtitle={pl.copywriter || pl.sourceId}
                    coverUrl={pl.coverUrl}
                    badge="榜单"
                    onClick={() => openDetail({ kind: 'playlist', playlist: pl })}
                  />
                ))}
              </div>
            </section>
          )}

          {shelves.map((shelf, i) => (
            <section key={`${shelf.title}-${i}`} className="section-block">
              <div className="section-header">
                <h2 className="section-title">{shelf.title}</h2>
              </div>
              <div className="card-grid">
                {shelf.items.map((pl) => (
                  <MediaCard
                    key={`${pl.sourceId}-${pl.id}`}
                    title={pl.title}
                    subtitle={pl.creatorName || pl.copywriter}
                    coverUrl={pl.coverUrl}
                    onClick={() => openDetail({ kind: 'playlist', playlist: pl })}
                  />
                ))}
              </div>
            </section>
          ))}

          {newAlbums.length > 0 && (
            <section className="section-block">
              <div className="section-header">
                <h2 className="section-title">新碟上架</h2>
              </div>
              <div className="card-grid">
                {newAlbums.map((album) => (
                  <MediaCard
                    key={`${album.sourceId}-${album.id}`}
                    title={album.title}
                    subtitle={formatArtists(album.artists)}
                    coverUrl={album.coverUrl}
                    onClick={() => openDetail({ kind: 'album', album })}
                  />
                ))}
              </div>
            </section>
          )}

          {charts.length === 0 && shelves.length === 0 && newAlbums.length === 0 && (
            <GlassCard className="p-10 text-center rounded-[22px]">
              <p style={{ margin: 0, color: 'var(--text-secondary)' }}>
                当前已启用的插件未返回榜单或分类内容，请试试使用「聚合搜索」。
              </p>
            </GlassCard>
          )}
        </>
      )}
    </div>
  );
};
