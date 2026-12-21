// 主页推荐流拉取与卡片快捷起播 Hook：管理多平台推荐聚合、歌单/专辑直达播放与正在播放卡片律动状态。

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { formatArtists, getSongKey } from '@coda-omni/core';
import type { Album, Playlist, Song } from '@coda-omni/core';
import { useApp } from '../../state/AppContext';
import { bridgeApi } from '../../services/bridgeApi';

export interface HomeFeedBlock {
  key: string;
  sourceId: string;
  sourceName: string;
  title: string;
  layout: 'playlists' | 'songs' | 'charts' | 'albums';
  playlists?: Playlist[];
  songs?: Song[];
  albums?: Album[];
}

export function useHomeFeed() {
  const {
    activeSources,
    authPlatforms,
    selectedSourceId,
    currentSong,
    isPlaying,
    playTracks,
    togglePlayPause,
    localPlaylists,
    notify,
  } = useApp();

  const [blocks, setBlocks] = useState<HomeFeedBlock[]>([]);
  const [loading, setLoading] = useState(false);
  const [activeCollection, setActiveCollection] = useState<{ key: string; songKeys: Set<string> } | null>(null);
  const busyCollectionRef = useRef<string | null>(null);

  const authLoginSignature = useMemo(
    () =>
      authPlatforms
        .map((p) => `${p.source.id}:${p.auth.loggedIn ? p.auth.profile?.userId || '1' : '0'}`)
        .join('|'),
    [authPlatforms]
  );

  const loadFeed = useCallback(async () => {
    const enabled = activeSources.filter(
      (s) => s.mode === 'enabled' && (selectedSourceId === 'aggregate' || s.id === selectedSourceId)
    );
    if (enabled.length === 0) {
      setBlocks([]);
      return;
    }

    setLoading(true);
    const collected: HomeFeedBlock[] = [];

    await Promise.all(
      enabled.map(async (src) => {
        if (src.capabilities.includes('recommendations@1') || src.capabilities.includes('recommend@1')) {
          try {
            const agg = await bridgeApi.getRecommend(src.id);
            if (agg.playlists && agg.playlists.length > 0) {
              collected.push({
                key: `${src.id}-rec-pl`,
                sourceId: src.id,
                sourceName: src.name,
                title: '为你精选',
                layout: 'playlists',
                playlists: agg.playlists.map((p) => ({ ...p, sourceId: p.sourceId || src.id })),
              });
            }
            if (agg.tracks && agg.tracks.length > 0) {
              collected.push({
                key: `${src.id}-rec-songs`,
                sourceId: src.id,
                sourceName: src.name,
                title: '为你挑选',
                layout: 'songs',
                songs: agg.tracks.slice(0, 12).map((s) => ({ ...s, sourceId: s.sourceId || src.id })),
              });
            }
            if (agg.albums && agg.albums.length > 0) {
              collected.push({
                key: `${src.id}-rec-albums`,
                sourceId: src.id,
                sourceName: src.name,
                title: '热门唱片与发现',
                layout: 'albums',
                albums: agg.albums.map((raw) => {
                  const item = raw as Album & { name?: string; artistName?: string };
                  return {
                    ...item,
                    sourceId: item.sourceId || src.id,
                    title: item.title || item.name || '未命名专辑',
                    artists: item.artists || item.artistName,
                  };
                }),
              });
            }
          } catch {
            // 忽略单个平台推荐拉取失败
          }
        }

        if (src.capabilities.includes('coda.charts@1')) {
          try {
            const charts = await bridgeApi.invokeSource<Playlist[]>(src.id, 'coda.charts@1', 'getToplists', []);
            if (Array.isArray(charts) && charts.length > 0) {
              collected.push({
                key: `${src.id}-charts`,
                sourceId: src.id,
                sourceName: src.name,
                title: '热门榜单',
                layout: 'charts',
                playlists: charts.slice(0, 8).map((p) => ({ ...p, sourceId: src.id, type: 'chart' })),
              });
            }
          } catch {
            // 忽略单个平台榜单失败
          }
        }
      })
    );

    setBlocks(collected);
    setLoading(false);
  }, [activeSources, selectedSourceId]);

  useEffect(() => {
    void loadFeed();
  }, [loadFeed, authLoginSignature]);

  const currentSongKey = currentSong ? getSongKey(currentSong) : '';

  const isCollectionPlaying = useCallback(
    (collectionKey: string) =>
      Boolean(
        isPlaying &&
          currentSongKey &&
          activeCollection?.key === collectionKey &&
          activeCollection.songKeys.has(currentSongKey)
      ),
    [activeCollection, currentSongKey, isPlaying]
  );

  const handleQuickPlayPlaylist = useCallback(
    async (pl: Playlist) => {
      const collectionKey = `pl:${pl.sourceId}:${pl.id}`;
      if (activeCollection?.key === collectionKey && currentSongKey && activeCollection.songKeys.has(currentSongKey)) {
        togglePlayPause();
        return;
      }
      if (pl.sourceId === 'local') {
        const found = localPlaylists.find((item) => item.id === pl.id);
        if (found && found.songs.length > 0) {
          setActiveCollection({ key: collectionKey, songKeys: new Set(found.songs.map(getSongKey)) });
          await playTracks(found.songs, 0);
        } else {
          notify('该本地歌单暂无可播放曲目');
        }
        return;
      }
      if (busyCollectionRef.current === collectionKey) return;
      busyCollectionRef.current = collectionKey;
      try {
        const { detail } = await bridgeApi.getDetail<{ songs?: Song[]; tracks?: Song[] }>({
          sourceId: pl.sourceId,
          kind: 'playlist',
          id: pl.id,
          name: pl.title,
        });
        const list = (detail?.songs ?? detail?.tracks ?? []).map((s) => ({
          ...s,
          sourceId: s.sourceId || pl.sourceId,
        }));
        if (list.length === 0) {
          notify(`「${pl.title}」暂无可播放曲目`);
          return;
        }
        setActiveCollection({ key: collectionKey, songKeys: new Set(list.map(getSongKey)) });
        await playTracks(list, 0);
      } catch {
        notify(`加载歌单「${pl.title}」曲目失败`);
      } finally {
        if (busyCollectionRef.current === collectionKey) busyCollectionRef.current = null;
      }
    },
    [activeCollection, currentSongKey, localPlaylists, notify, playTracks, togglePlayPause]
  );

  const handleQuickPlayAlbum = useCallback(
    async (album: Album) => {
      const collectionKey = `al:${album.sourceId}:${album.id}`;
      if (activeCollection?.key === collectionKey && currentSongKey && activeCollection.songKeys.has(currentSongKey)) {
        togglePlayPause();
        return;
      }
      if (busyCollectionRef.current === collectionKey) return;
      busyCollectionRef.current = collectionKey;
      try {
        const { detail } = await bridgeApi.getDetail<{ songs?: Song[]; tracks?: Song[] }>({
          sourceId: album.sourceId,
          kind: 'album',
          id: album.id,
          name: album.title,
          artist: formatArtists(album.artists),
        });
        const list = (detail?.songs ?? detail?.tracks ?? []).map((s) => ({
          ...s,
          sourceId: s.sourceId || album.sourceId,
        }));
        if (list.length === 0) {
          notify(`专辑「${album.title}」暂无可播放曲目`);
          return;
        }
        setActiveCollection({ key: collectionKey, songKeys: new Set(list.map(getSongKey)) });
        await playTracks(list, 0);
      } catch {
        notify(`加载专辑「${album.title}」曲目失败`);
      } finally {
        if (busyCollectionRef.current === collectionKey) busyCollectionRef.current = null;
      }
    },
    [activeCollection, currentSongKey, notify, playTracks, togglePlayPause]
  );

  return {
    blocks,
    loading,
    loadFeed,
    currentSongKey,
    isCollectionPlaying,
    handleQuickPlayPlaylist,
    handleQuickPlayAlbum,
  };
}
