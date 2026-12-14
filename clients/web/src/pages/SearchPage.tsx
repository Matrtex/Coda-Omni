// 聚合搜索页：跨全部已启用插件 + 本地曲库并行检索歌曲、专辑、歌手、歌单

import React, { useMemo, useState } from 'react';
import { Clock, Search as SearchIcon, X } from 'lucide-react';
import { formatArtists } from '@coda-omni/core';
import type { Album, Artist, Playlist, Song } from '@coda-omni/core';
import { useApp } from '../state/AppContext';
import { bridgeApi, type AggregateSearchBucket } from '../services/bridgeApi';
import { TrackList } from '../components/common/TrackList';
import { MediaCard } from '../components/common/MediaCard';

type SearchTab = 'songs' | 'albums' | 'artists' | 'playlists';
const HISTORY_KEY = 'coda-omni:search-history';

export const SearchPage: React.FC = () => {
  const { activeSources, localTracks, likedSongs, openDetail, notify } = useApp();
  const [keyword, setKeyword] = useState('');
  const [searchType, setSearchType] = useState<SearchTab>('songs');
  const [selectedSource, setSelectedSource] = useState<string>('all');
  const [loading, setLoading] = useState(false);
  const [buckets, setBuckets] = useState<AggregateSearchBucket<unknown>[]>([]);
  const [searchedKeyword, setSearchedKeyword] = useState('');
  const [recentQueries, setRecentQueries] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(HISTORY_KEY) || '[]') as string[];
    } catch {
      return [];
    }
  });

  // 同步检索本地已导入歌曲与我喜欢列表
  const localMatches = useMemo(() => {
    const q = searchedKeyword.trim().toLowerCase();
    if (!q || searchType !== 'songs') return [];
    const pool = [...localTracks, ...likedSongs];
    const seen = new Set<string>();
    return pool.filter((s) => {
      const k = `${s.sourceId}:${s.id}`;
      if (seen.has(k)) return false;
      seen.add(k);
      return (
        s.title.toLowerCase().includes(q) ||
        formatArtists(s.artists).toLowerCase().includes(q)
      );
    });
  }, [likedSongs, localTracks, searchType, searchedKeyword]);

  const executeSearch = async (rawKw = keyword, type = searchType) => {
    const kw = rawKw.trim();
    if (!kw) return;
    setSearchedKeyword(kw);
    const nextRecent = [kw, ...recentQueries.filter((x) => x !== kw)].slice(0, 10);
    setRecentQueries(nextRecent);
    localStorage.setItem(HISTORY_KEY, JSON.stringify(nextRecent));

    if (activeSources.length === 0) {
      setBuckets([]);
      return;
    }

    setLoading(true);
    try {
      const { results } = await bridgeApi.aggregateSearch({
        keyword: kw,
        type,
        sourceIds: selectedSource === 'all' ? undefined : [selectedSource],
        limit: 25,
        offset: 0,
      });
      setBuckets(results);
    } catch (err) {
      notify(`搜索失败：${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setLoading(false);
    }
  };

  const mergedSongs = useMemo(() => {
    if (searchType !== 'songs') return [];
    const list: Song[] = [...localMatches];
    for (const b of buckets) {
      for (const item of b.items as Song[]) {
        list.push({ ...item, sourceId: item.sourceId || b.sourceId });
      }
    }
    return list;
  }, [buckets, localMatches, searchType]);

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">聚合搜索</h1>
          <p className="page-subtitle">
            在所有已启用的插件平台与本地资料库之间一次检索
          </p>
        </div>
      </div>

      <form
        onSubmit={(e) => {
          e.preventDefault();
          void executeSearch();
        }}
        style={{ display: 'flex', gap: 10, marginBottom: 18, flexWrap: 'wrap' }}
      >
        <div className="search-box" style={{ flex: 1, minWidth: 240 }}>
          <SearchIcon size={17} style={{ color: 'var(--text-tertiary)' }} />
          <input
            placeholder="搜索歌曲、歌手、专辑或歌单..."
            value={keyword}
            onChange={(e) => setKeyword(e.target.value)}
          />
          {keyword && (
            <button type="button" className="btn-icon" style={{ width: 28, height: 28 }} onClick={() => setKeyword('')}>
              <X size={15} />
            </button>
          )}
        </div>
        <button type="submit" className="btn btn-primary" style={{ height: 44, padding: '0 22px' }}>
          {loading ? '搜索中...' : '搜索'}
        </button>
      </form>

      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12, marginBottom: 22, flexWrap: 'wrap' }}>
        <div className="pill-tabs">
          {(
            [
              ['songs', '单曲'],
              ['albums', '专辑'],
              ['artists', '歌手'],
              ['playlists', '歌单'],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              className={`pill-tab ${searchType === id ? 'active' : ''}`}
              onClick={() => {
                setSearchType(id);
                if (searchedKeyword) void executeSearch(searchedKeyword, id);
              }}
            >
              {label}
            </button>
          ))}
        </div>

        {activeSources.length > 0 && (
          <div className="pill-tabs">
            <button
              className={`pill-tab ${selectedSource === 'all' ? 'active' : ''}`}
              onClick={() => setSelectedSource('all')}
            >
              全平台
            </button>
            {activeSources.map((s) => (
              <button
                key={s.id}
                className={`pill-tab ${selectedSource === s.id ? 'active' : ''}`}
                onClick={() => setSelectedSource(s.id)}
              >
                {s.shortName}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* 搜索历史胶囊 */}
      {!searchedKeyword && recentQueries.length > 0 && (
        <div className="section-block">
          <div className="section-header">
            <h3 style={{ margin: 0, fontSize: 15, color: 'var(--text-secondary)', display: 'flex', alignItems: 'center', gap: 6 }}>
              <Clock size={15} /> 最近搜索
            </h3>
            <button
              className="btn-glass"
              style={{ fontSize: 12, padding: '4px 10px', borderRadius: 999 }}
              onClick={() => {
                setRecentQueries([]);
                localStorage.removeItem(HISTORY_KEY);
              }}
            >
              清空
            </button>
          </div>
          <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
            {recentQueries.map((q) => (
              <button
                key={q}
                className="btn btn-glass"
                style={{ height: 34, fontSize: 13 }}
                onClick={() => {
                  setKeyword(q);
                  void executeSearch(q, searchType);
                }}
              >
                {q}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* 结果区 */}
      {searchedKeyword && (
        <>
          {searchType === 'songs' && (
            <TrackList
              songs={mergedSongs}
              showSourceTag
              emptyText={
                activeSources.length === 0
                  ? '本地库无匹配结果；安装 .codaplugin 插件后可聚合检索在线平台'
                  : `未找到与“${searchedKeyword}”相关的歌曲`
              }
            />
          )}

          {searchType === 'albums' && (
            <div className="card-grid">
              {buckets.flatMap((b) =>
                (b.items as Album[]).map((album) => (
                  <MediaCard
                    key={`${b.sourceId}-${album.id}`}
                    title={album.title}
                    subtitle={formatArtists(album.artists)}
                    coverUrl={album.coverUrl}
                    badge={b.sourceName}
                    onClick={() => openDetail({ kind: 'album', album: { ...album, sourceId: b.sourceId } })}
                  />
                ))
              )}
            </div>
          )}

          {searchType === 'artists' && (
            <div className="card-grid">
              {buckets.flatMap((b) =>
                (b.items as Artist[]).map((artist) => (
                  <MediaCard
                    key={`${b.sourceId}-${artist.id}`}
                    title={artist.name}
                    subtitle={b.sourceName}
                    coverUrl={artist.coverUrl}
                    rounded
                    onClick={() => openDetail({ kind: 'artist', artist: { ...artist, sourceId: b.sourceId } })}
                  />
                ))
              )}
            </div>
          )}

          {searchType === 'playlists' && (
            <div className="card-grid">
              {buckets.flatMap((b) =>
                (b.items as Playlist[]).map((playlist) => (
                  <MediaCard
                    key={`${b.sourceId}-${playlist.id}`}
                    title={playlist.title}
                    subtitle={playlist.creatorName || b.sourceName}
                    coverUrl={playlist.coverUrl}
                    badge={b.sourceName}
                    onClick={() =>
                      openDetail({ kind: 'playlist', playlist: { ...playlist, sourceId: b.sourceId } })
                    }
                  />
                ))
              )}
            </div>
          )}
        </>
      )}
    </div>
  );
};
