// 综合聚合搜索页（参考旗舰三段式布局）：默认一次展示单曲、圆形歌手与方形专辑，并支持分项与平台切换。

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronRight, Clock, RefreshCw, X } from 'lucide-react';
import { formatArtists } from '@coda-omni/core';
import type { Album, Artist, Playlist, Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi, type AggregateSearchBucket } from '../services/bridgeApi';
import { CodaIcon } from '../components/common/CodaIcons';
import { TrackList } from '../components/common/TrackList';
import { MediaCard } from '../components/common/MediaCard';
import { GlassButton, LiquidGlassCapsule, LiquidSegmentTabs } from '../components/common/LiquidGlassUI';

type SearchTab = 'all' | 'songs' | 'albums' | 'artists' | 'playlists';
const HISTORY_KEY = 'coda-omni:search-history';

export const SearchPage: React.FC = () => {
  const { activeSources, authPlatforms, localTracks, likedSongs, openDetail, notify } = useApp();
  const [keyword, setKeyword] = useState('');
  const [searchType, setSearchType] = useState<SearchTab>('all');
  const [selectedSource, setSelectedSource] = useState<string>('all');
  const [hotKeywords, setHotKeywords] = useState<string[]>([]);
  const hotStripRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);

  // 进入搜索页或按下全局 Ctrl/Cmd+K 时自动聚焦搜索输入框
  useEffect(() => {
    const focusInput = () => {
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    };
    focusInput();
    window.addEventListener('coda:focus-search', focusInput);
    return () => window.removeEventListener('coda:focus-search', focusInput);
  }, []);
  const [loading, setLoading] = useState(false);
  const [songBuckets, setSongBuckets] = useState<AggregateSearchBucket<Song>[]>([]);
  const [artistBuckets, setArtistBuckets] = useState<AggregateSearchBucket<Artist>[]>([]);
  const [albumBuckets, setAlbumBuckets] = useState<AggregateSearchBucket<Album>[]>([]);
  const [playlistBuckets, setPlaylistBuckets] = useState<AggregateSearchBucket<Playlist>[]>([]);
  const [searchedKeyword, setSearchedKeyword] = useState('');
  const [discoveryTopic, setDiscoveryTopic] = useState('');
  const [recentQueries, setRecentQueries] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(HISTORY_KEY) || '[]') as string[];
    } catch {
      return [];
    }
  });

  // 按当前选中平台拉取实时公开热搜词（服务端随机打乱），并在空搜索态自动随机拉取单曲/歌手/专辑
  useEffect(() => {
    let cancelled = false;
    const sid = selectedSource === 'all' ? 'aggregate' : selectedSource;
    bridgeApi
      .getHotSearch(sid)
      .then((res) => {
        if (cancelled) return;
        const kws = Array.isArray(res.keywords) ? res.keywords : [];
        setHotKeywords(kws);
        if (hotStripRef.current) hotStripRef.current.scrollLeft = 0;
        if (!searchedKeyword && kws.length > 0 && activeSources.length > 0) {
          const picked = kws[Math.floor(Math.random() * kws.length)]!;
          void loadRandomDiscovery(picked, sid);
        }
      })
      .catch(() => {
        if (!cancelled) setHotKeywords([]);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedSource, activeSources.length]);

  const loadRandomDiscovery = async (pickedKw: string, src = selectedSource) => {
    const kw = pickedKw.trim();
    if (!kw || activeSources.length === 0) return;
    setDiscoveryTopic(kw);
    const sourceIds = src === 'all' || src === 'aggregate' ? undefined : [src];
    setLoading(true);
    try {
      const [sRes, arRes, alRes] = await Promise.all([
        bridgeApi.aggregateSearch<Song>({ keyword: kw, type: 'songs', sourceIds, limit: 15, offset: 0 }),
        bridgeApi.aggregateSearch<Artist>({ keyword: kw, type: 'artists', sourceIds, limit: 14, offset: 0 }),
        bridgeApi.aggregateSearch<Album>({ keyword: kw, type: 'albums', sourceIds, limit: 15, offset: 0 }),
      ]);
      setSongBuckets(sRes.results);
      setArtistBuckets(arRes.results);
      setAlbumBuckets(alRes.results);
    } catch {
      // 忽略随机发现网络异常
    } finally {
      setLoading(false);
    }
  };

  const shuffleDiscovery = () => {
    const pool = hotKeywords.filter((k) => k !== discoveryTopic);
    const list = pool.length > 0 ? pool : hotKeywords;
    if (list.length === 0) return;
    const next = list[Math.floor(Math.random() * list.length)]!;
    void loadRandomDiscovery(next, selectedSource);
  };

  const localMatches = useMemo(() => {
    const q = searchedKeyword.trim().toLowerCase();
    if (!q) return [];
    const pool = [...localTracks, ...likedSongs];
    const seen = new Set<string>();
    return pool.filter((s) => {
      const k = `${s.sourceId}:${s.id}`;
      if (seen.has(k)) return false;
      seen.add(k);
      return s.title.toLowerCase().includes(q) || formatArtists(s.artists).toLowerCase().includes(q);
    });
  }, [likedSongs, localTracks, searchedKeyword]);

  const executeSearch = async (rawKw = keyword, type = searchType, src = selectedSource) => {
    const kw = rawKw.trim();
    if (!kw) return;
    setDiscoveryTopic('');
    setSearchedKeyword(kw);
    const nextRecent = [kw, ...recentQueries.filter((x) => x !== kw)].slice(0, 10);
    setRecentQueries(nextRecent);
    localStorage.setItem(HISTORY_KEY, JSON.stringify(nextRecent));

    if (activeSources.length === 0) {
      setSongBuckets([]);
      setArtistBuckets([]);
      setAlbumBuckets([]);
      setPlaylistBuckets([]);
      return;
    }

    const sourceIds = src === 'all' ? undefined : [src];
    setLoading(true);
    try {
      if (type === 'all') {
        const [sRes, arRes, alRes] = await Promise.all([
          bridgeApi.aggregateSearch<Song>({ keyword: kw, type: 'songs', sourceIds, limit: 15, offset: 0 }),
          bridgeApi.aggregateSearch<Artist>({ keyword: kw, type: 'artists', sourceIds, limit: 10, offset: 0 }),
          bridgeApi.aggregateSearch<Album>({ keyword: kw, type: 'albums', sourceIds, limit: 10, offset: 0 }),
        ]);
        setSongBuckets(sRes.results);
        setArtistBuckets(arRes.results);
        setAlbumBuckets(alRes.results);
      } else {
        const { results } = await bridgeApi.aggregateSearch<unknown>({
          keyword: kw,
          type,
          sourceIds,
          limit: 25,
          offset: 0,
        });
        if (type === 'songs') setSongBuckets(results as AggregateSearchBucket<Song>[]);
        if (type === 'artists') setArtistBuckets(results as AggregateSearchBucket<Artist>[]);
        if (type === 'albums') setAlbumBuckets(results as AggregateSearchBucket<Album>[]);
        if (type === 'playlists') setPlaylistBuckets(results as AggregateSearchBucket<Playlist>[]);
      }
    } catch (err) {
      notify(`搜索失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setLoading(false);
    }
  };

  const interleaveBuckets = <T,>(buckets: AggregateSearchBucket<T>[]): Array<{ sourceId: string; item: T }> => {
    const maxLen = buckets.reduce((m, b) => Math.max(m, b.items.length), 0);
    const out: Array<{ sourceId: string; item: T }> = [];
    for (let i = 0; i < maxLen; i += 1) {
      for (const b of buckets) {
        if (i < b.items.length) out.push({ sourceId: b.sourceId, item: b.items[i]! });
      }
    }
    return out;
  };

  const mergedSongs = useMemo(() => {
    const list: Song[] = [...localMatches];
    for (const { sourceId, item } of interleaveBuckets(songBuckets)) {
      list.push({ ...item, sourceId: item.sourceId || sourceId });
    }
    return list;
  }, [songBuckets, localMatches]);

  const mergedArtists = useMemo(() => {
    const list: Artist[] = [];
    for (const { sourceId, item } of interleaveBuckets(artistBuckets)) {
      list.push({ ...item, sourceId: item.sourceId || sourceId });
    }
    return list;
  }, [artistBuckets]);

  const mergedAlbums = useMemo(() => {
    const list: Album[] = [];
    for (const { sourceId, item } of interleaveBuckets(albumBuckets)) {
      const raw = item as Album & { name?: string };
      list.push({ ...raw, title: raw.title || raw.name || '未知专辑', sourceId: raw.sourceId || sourceId });
    }
    return list;
  }, [albumBuckets]);

  const resolveSourceBadge = (sourceId: string) => {
    if (selectedSource !== 'all') return undefined;
    const item = authPlatforms.find((p) => p.source.id === sourceId);
    const src = item?.source || activeSources.find((s) => s.id === sourceId);
    return {
      label: src?.shortName || src?.name || sourceId,
      iconUrl: item?.auth.iconUrl || undefined,
      brandColor: item?.auth.brandColor || undefined,
    };
  };

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">搜索</h1>
          <p className="page-subtitle">跨全平台聚合检索单曲、歌手、专辑与歌单</p>
        </div>
      </div>

      <form
        onSubmit={(e) => {
          e.preventDefault();
          void executeSearch();
        }}
        style={{ display: 'flex', gap: 10, marginBottom: 14, flexWrap: 'wrap' }}
      >
        <LiquidGlassCapsule className="search-glass-shell rounded-full">
          <CodaIcon name="search" size={17} color="var(--text-tertiary)" />
          <input
            ref={searchInputRef}
            placeholder="搜索歌曲、歌手、专辑或歌单..."
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
          />
          {keyword && (
            <button
              type="button"
              className="btn-icon"
              style={{ width: 28, height: 28 }}
              onClick={() => {
                setKeyword('');
                setSearchedKeyword('');
              }}
            >
              <X size={15} />
            </button>
          )}
        </LiquidGlassCapsule>
        <GlassButton type="submit" material="tinted" className="!h-[46px] px-6">
          {loading ? '搜索中...' : '搜索'}
        </GlassButton>
      </form>

      {!searchedKeyword && hotKeywords.length > 0 && (
        <div
          ref={hotStripRef}
          className="hot-search-strip"
          onWheel={(e) => {
            const el = e.currentTarget;
            if (el.scrollWidth > el.clientWidth + 1 && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
              e.preventDefault();
              el.scrollBy({ left: e.deltaY * 1.2, behavior: 'smooth' });
            }
          }}
        >
          {hotKeywords.map((kw) => (
            <GlassButton
              key={kw}
              size="sm"
              className="shrink-0"
              onClick={() => {
                setKeyword(kw);
                void executeSearch(kw, searchType, selectedSource);
              }}
            >
              {kw}
            </GlassButton>
          ))}
        </div>
      )}

      <div
        style={{
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          gap: 12,
          marginBottom: 22,
          flexWrap: 'wrap',
        }}
      >
        <LiquidSegmentTabs<SearchTab>
          value={searchType}
          onChange={(id) => {
            setSearchType(id);
            const activeKw = searchedKeyword || discoveryTopic;
            if (activeKw) void executeSearch(activeKw, id, selectedSource);
          }}
          ariaLabel="搜索结果分类"
          options={[
            { value: 'all', label: '综合' },
            { value: 'songs', label: '单曲' },
            { value: 'artists', label: '歌手' },
            { value: 'albums', label: '专辑' },
            { value: 'playlists', label: '歌单' },
          ]}
        />

        {activeSources.length > 0 && (
          <LiquidSegmentTabs
            value={selectedSource}
            onChange={(src) => {
              setSelectedSource(src);
              if (searchedKeyword) void executeSearch(searchedKeyword, searchType, src);
            }}
            ariaLabel="筛选搜索平台"
            options={[
              { value: 'all', label: '全平台' },
              ...activeSources.map((s) => ({ value: s.id, label: s.shortName })),
            ]}
          />
        )}
      </div>

      {!searchedKeyword && recentQueries.length > 0 && (
        <div className="section-block">
          <div className="section-header">
            <h3 style={{ margin: 0, fontSize: 15, color: 'var(--text-secondary)', display: 'flex', alignItems: 'center', gap: 6 }}>
              <Clock size={15} /> 最近搜索
            </h3>
            <GlassButton size="sm" onClick={() => { setRecentQueries([]); localStorage.removeItem(HISTORY_KEY); }}>
              清空
            </GlassButton>
          </div>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            {recentQueries.map((q) => (
              <GlassButton key={q} size="sm" onClick={() => { setKeyword(q); void executeSearch(q, searchType, selectedSource); }}>
                {q}
              </GlassButton>
            ))}
          </div>
        </div>
      )}

      {!searchedKeyword && discoveryTopic && (
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 14 }}>
          <span style={{ fontSize: 13, color: 'var(--text-secondary)' }}>
            随机探索 · 热门主题「{discoveryTopic}」
          </span>
          <GlassButton size="sm" onClick={shuffleDiscovery}>
            <RefreshCw size={13} /> 换一批
          </GlassButton>
        </div>
      )}

      {(searchedKeyword || discoveryTopic) && (
        <>
          {(searchType === 'all' || searchType === 'songs') && (
            <section className="section-block">
              <div className="section-header">
                <button
                  type="button"
                  className="am-section-title am-section-title-btn"
                  onClick={() => setSearchType(searchType === 'songs' ? 'all' : 'songs')}
                >
                  <span>单曲</span>
                  <ChevronRight size={19} className="am-section-chevron" />
                </button>
                {searchType === 'all' && mergedSongs.length > 12 && (
                  <GlassButton size="sm" onClick={() => setSearchType('songs')}>
                    全部 {mergedSongs.length} 首
                  </GlassButton>
                )}
              </div>
              <TrackList
                songs={searchType === 'all' ? mergedSongs.slice(0, 12) : mergedSongs}
                showSourceTag={selectedSource === 'all'}
                emptyText={`未找到与“${searchedKeyword || discoveryTopic}”相关的歌曲`}
              />
            </section>
          )}

          {(searchType === 'all' || searchType === 'artists') && mergedArtists.length > 0 && (
            <section className="section-block">
              <div className="section-header">
                <button
                  type="button"
                  className="am-section-title am-section-title-btn"
                  onClick={() => setSearchType(searchType === 'artists' ? 'all' : 'artists')}
                >
                  <span>歌手</span>
                  <ChevronRight size={19} className="am-section-chevron" />
                </button>
              </div>
              <div className="card-grid">
                {(searchType === 'all' ? mergedArtists.slice(0, 7) : mergedArtists).map((artist) => {
                  const badgeInfo = resolveSourceBadge(artist.sourceId);
                  return (
                    <MediaCard
                      key={`${artist.sourceId}-${artist.id}`}
                      title={artist.name}
                      subtitle={badgeInfo ? badgeInfo.label : undefined}
                      coverUrl={artist.coverUrl}
                      rounded
                      sourceBadge={badgeInfo}
                      onClick={() => openDetail({ kind: 'artist', artist })}
                    />
                  );
                })}
              </div>
            </section>
          )}

          {(searchType === 'all' || searchType === 'albums') && mergedAlbums.length > 0 && (
            <section className="section-block">
              <div className="section-header">
                <button
                  type="button"
                  className="am-section-title am-section-title-btn"
                  onClick={() => setSearchType(searchType === 'albums' ? 'all' : 'albums')}
                >
                  <span>专辑</span>
                  <ChevronRight size={19} className="am-section-chevron" />
                </button>
              </div>
              <div className="card-grid">
                {(searchType === 'all' ? mergedAlbums.slice(0, 10) : mergedAlbums).map((album) => (
                  <MediaCard
                    key={`${album.sourceId}-${album.id}`}
                    title={album.title}
                    subtitle={formatArtists(album.artists)}
                    coverUrl={album.coverUrl}
                    sourceBadge={resolveSourceBadge(album.sourceId)}
                    onClick={() => openDetail({ kind: 'album', album })}
                  />
                ))}
              </div>
            </section>
          )}

          {searchType === 'playlists' && (
            <div className="card-grid">
              {playlistBuckets.flatMap((b) =>
                b.items.map((playlist) => {
                  const raw = playlist as Playlist & { name?: string };
                  return (
                    <MediaCard
                      key={`${b.sourceId}-${raw.id}`}
                      title={raw.title || raw.name || '歌单'}
                      subtitle={raw.creatorName || b.sourceName}
                      coverUrl={raw.coverUrl}
                      badge={b.sourceName}
                      onClick={() =>
                        openDetail({
                          kind: 'playlist',
                          playlist: { ...raw, title: raw.title || raw.name || '歌单', sourceId: b.sourceId },
                        })
                      }
                    />
                  );
                })
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
};
