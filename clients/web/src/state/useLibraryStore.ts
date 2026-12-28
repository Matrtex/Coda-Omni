// 本地音乐资料库、偏好设置持久化、听歌日志与开放跨端同步 Hook。

import { useCallback, useEffect, useRef, useState } from 'react';
import {
  DEFAULT_PREFERENCES,
  decodePlaylistExchange,
  encodeAllPlaylistsExchange,
  encodeSinglePlaylistExchange,
  getSongKey,
  mergeLocalPlaylists,
  moveListItem,
  validatePlaylistCoverImage,
} from '@coda-omni/core';
import type {
  ListeningRecord,
  LocalPlaylist,
  PlaylistCoverImage,
  Song,
  SyncSnapshot,
  UserPreferences,
} from '@coda-omni/core';
import { bridgeApi } from '../services/bridgeApi';
import { parseLocalFiles } from '../services/localAudio';

const STORAGE_KEYS = {
  liked: 'coda-omni:liked:v1',
  playlists: 'coda-omni:playlists:v1',
  history: 'coda-omni:history:v1',
  prefs: 'coda-omni:prefs:v1',
  deviceId: 'coda-omni:device-id',
};

function readStorage<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function getOrCreateDeviceId(): string {
  const existing = localStorage.getItem(STORAGE_KEYS.deviceId);
  if (existing) return existing;
  const id = `web-${crypto.randomUUID().slice(0, 12)}`;
  localStorage.setItem(STORAGE_KEYS.deviceId, id);
  return id;
}

export function useLibraryStore(notify: (message: string) => void) {
  const [likedSongs, setLikedSongs] = useState<Song[]>(() => readStorage(STORAGE_KEYS.liked, []));
  const [localPlaylists, setLocalPlaylists] = useState<LocalPlaylist[]>(() =>
    readStorage(STORAGE_KEYS.playlists, [])
  );
  const [history, setHistory] = useState<ListeningRecord[]>(() => readStorage(STORAGE_KEYS.history, []));
  const [preferences, setPreferences] = useState<UserPreferences>(() => ({
    ...DEFAULT_PREFERENCES,
    ...readStorage<Partial<UserPreferences>>(STORAGE_KEYS.prefs, {}),
  }));
  const [localTracks, setLocalTracks] = useState<Song[]>([]);

  const localAudioUrlsRef = useRef(new Map<string, string>());
  const localLrcMapRef = useRef(new Map<string, string>());

  useEffect(() => {
    localStorage.setItem(STORAGE_KEYS.liked, JSON.stringify(likedSongs));
  }, [likedSongs]);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEYS.playlists, JSON.stringify(localPlaylists));
    } catch {
      notify('保存歌单到本地存储失败，存储空间可能已满');
    }
  }, [localPlaylists, notify]);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEYS.history, JSON.stringify(history.slice(0, 1000)));
  }, [history]);

  useEffect(() => {
    localStorage.setItem(STORAGE_KEYS.prefs, JSON.stringify(preferences));
  }, [preferences]);

  useEffect(() => {
    const root = document.documentElement;
    const isDark =
      preferences.themeMode === 'system'
        ? window.matchMedia('(prefers-color-scheme: dark)').matches
        : preferences.themeMode === 'dark';
    root.setAttribute('data-theme', isDark ? 'dark' : 'light');
    root.classList.toggle('dark', isDark);
    root.style.colorScheme = isDark ? 'dark' : 'light';
  }, [preferences.themeMode]);

  const appendListeningRecord = useCallback((record: ListeningRecord) => {
    setHistory((prev) => [record, ...prev].slice(0, 1000));
  }, []);

  const isSongLiked = useCallback(
    (song: Song) => {
      const key = getSongKey(song);
      return likedSongs.some((s) => getSongKey(s) === key);
    },
    [likedSongs]
  );

  const toggleLikeSong = useCallback(
    (song: Song) => {
      const key = getSongKey(song);
      setLikedSongs((prev) => {
        const exists = prev.some((s) => getSongKey(s) === key);
        if (exists) {
          notify(`已取消喜欢：${song.title}`);
          return prev.filter((s) => getSongKey(s) !== key);
        }
        notify(`已添加到我喜欢：${song.title}`);
        return [song, ...prev];
      });
    },
    [notify]
  );

  const createLocalPlaylist = useCallback(
    (title: string, description?: string, coverImage?: PlaylistCoverImage | null) => {
      const cleanCover = coverImage ? validatePlaylistCoverImage(coverImage).cover : undefined;
      const created: LocalPlaylist = {
        id: `pl-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        title: title.trim() || '新建歌单',
        description,
        coverImage: cleanCover,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        songs: [],
      };
      setLocalPlaylists((prev) => [created, ...prev]);
      notify(`已创建歌单「${created.title}」`);
      return created;
    },
    [notify]
  );

  const setLocalPlaylistCover = useCallback(
    (id: string, coverImage: PlaylistCoverImage | null) => {
      const validated = coverImage ? validatePlaylistCoverImage(coverImage).cover : undefined;
      setLocalPlaylists((prev) =>
        prev.map((pl) => {
          if (pl.id !== id) return pl;
          const next = { ...pl, updatedAt: Date.now() };
          if (validated) {
            next.coverImage = validated;
          } else {
            delete next.coverImage;
          }
          return next;
        })
      );
      notify(validated ? '已更新歌单封面（仅离线保存）' : '已移除自选封面，恢复默认封面');
    },
    [notify]
  );

  const deleteLocalPlaylist = useCallback(
    (id: string) => {
      setLocalPlaylists((prev) => prev.filter((p) => p.id !== id));
      notify('已删除歌单');
    },
    [notify]
  );

  const renameLocalPlaylist = useCallback(
    (id: string, rawTitle: string) => {
      const nextTitle = rawTitle.trim();
      if (!nextTitle || nextTitle.length > 100) {
        notify('歌单名称不能为空且不超过 100 字');
        return false;
      }
      let renamed = false;
      setLocalPlaylists((prev) => {
        if (prev.some((p) => p.id !== id && p.title.trim().toLowerCase() === nextTitle.toLowerCase())) {
          return prev;
        }
        renamed = true;
        return prev.map((p) => (p.id === id ? { ...p, title: nextTitle, updatedAt: Date.now() } : p));
      });
      notify(renamed ? `已重命名为「${nextTitle}」` : '已存在同名歌单');
      return renamed;
    },
    [notify]
  );

  const reorderLocalPlaylistTracks = useCallback((playlistId: string, fromIndex: number, toIndex: number) => {
    setLocalPlaylists((prev) =>
      prev.map((pl) => {
        if (pl.id !== playlistId) return pl;
        if (fromIndex === toIndex || fromIndex < 0 || toIndex < 0 || fromIndex >= pl.songs.length || toIndex >= pl.songs.length) {
          return pl;
        }
        return {
          ...pl,
          updatedAt: Date.now(),
          songs: moveListItem(pl.songs, fromIndex, toIndex),
        };
      })
    );
  }, []);

  const exportPlaylistJson = useCallback(
    (playlistId: string): string => {
      const target = localPlaylists.find((p) => p.id === playlistId);
      if (!target) throw new Error('未找到对应的本地歌单');
      return encodeSinglePlaylistExchange(target);
    },
    [localPlaylists]
  );

  const exportAllPlaylistsJson = useCallback((): string => {
    return encodeAllPlaylistsExchange(localPlaylists);
  }, [localPlaylists]);

  const importPlaylistsJson = useCallback(
    (rawText: string) => {
      const incoming = decodePlaylistExchange(rawText);
      if (incoming.length === 0) {
        notify('文件中没有可导入的本地歌单');
        return { addedPlaylists: 0, mergedPlaylists: 0, addedSongs: 0 };
      }
      const merged = mergeLocalPlaylists(localPlaylists, incoming);
      if (merged.addedPlaylists === 0 && merged.mergedPlaylists === 0) {
        notify('歌单内容已全部存在，没有新增项');
        return { addedPlaylists: 0, mergedPlaylists: 0, addedSongs: 0 };
      }
      setLocalPlaylists(merged.playlists);
      notify(
        `已导入歌单：新增 ${merged.addedPlaylists} 个、合并 ${merged.mergedPlaylists} 个、新增 ${merged.addedSongs} 首曲目`
      );
      return {
        addedPlaylists: merged.addedPlaylists,
        mergedPlaylists: merged.mergedPlaylists,
        addedSongs: merged.addedSongs,
      };
    },
    [localPlaylists, notify]
  );

  const addSongToLocalPlaylist = useCallback(
    (playlistId: string, song: Song) => {
      const key = getSongKey(song);
      setLocalPlaylists((prev) =>
        prev.map((pl) => {
          if (pl.id !== playlistId) return pl;
          if (pl.songs.some((s) => getSongKey(s) === key)) return pl;
          return {
            ...pl,
            coverUrl: pl.coverUrl || song.coverUrl,
            updatedAt: Date.now(),
            songs: [song, ...pl.songs],
          };
        })
      );
      notify(`已收藏「${song.title}」到歌单`);
    },
    [notify]
  );

  const removeSongFromLocalPlaylist = useCallback((playlistId: string, songKey: string) => {
    setLocalPlaylists((prev) =>
      prev.map((pl) =>
        pl.id === playlistId
          ? { ...pl, updatedAt: Date.now(), songs: pl.songs.filter((s) => getSongKey(s) !== songKey) }
          : pl
      )
    );
  }, []);

  const importLocalAudioFiles = useCallback(
    async (files: FileList | File[]) => {
      const imported = await parseLocalFiles(files);
      if (imported.length === 0) {
        notify('未识别到支持的音频文件（支持 MP3 / FLAC / M4A / WAV / OGG）');
        return 0;
      }
      for (const item of imported) {
        const key = getSongKey(item.song);
        localAudioUrlsRef.current.set(key, item.objectUrl);
        if (item.lrcText) localLrcMapRef.current.set(key, item.lrcText);
      }
      const newSongs = imported.map((i) => i.song);
      setLocalTracks((prev) => [...newSongs, ...prev]);
      notify(`已导入 ${newSongs.length} 首本地音频`);
      return newSongs.length;
    },
    [notify]
  );

  const updatePreferences = useCallback((patch: Partial<UserPreferences>) => {
    setPreferences((prev) => ({ ...prev, ...patch }));
  }, []);

  const buildSnapshot = useCallback(
    (pluginRepos: string[], currentSong: Song | null, positionMs: number): SyncSnapshot => ({
      version: 1,
      updatedAt: Date.now(),
      deviceId: getOrCreateDeviceId(),
      likedSongs,
      // 自选封面默认仅离线保存，不随 Bridge 跨端快照上传到服务器。
      playlists: localPlaylists.map(({ coverImage: _offlineCover, ...rest }) => rest),
      history: history.slice(0, 500),
      preferences,
      pluginSources: pluginRepos,
      playbackCheckpoint: currentSong ? { song: currentSong, positionMs, updatedAt: Date.now() } : undefined,
    }),
    [history, likedSongs, localPlaylists, preferences]
  );

  const applySnapshot = useCallback((snap: SyncSnapshot) => {
    if (Array.isArray(snap.likedSongs)) setLikedSongs(snap.likedSongs);
    if (Array.isArray(snap.playlists)) {
      setLocalPlaylists((prev) => {
        const prevCovers = new Map(prev.filter((p) => p.coverImage).map((p) => [p.id, p.coverImage!]));
        return snap.playlists.map((pl) => {
          const existingCover = pl.coverImage ?? prevCovers.get(pl.id);
          return existingCover ? { ...pl, coverImage: existingCover } : pl;
        });
      });
    }
    if (Array.isArray(snap.history)) setHistory(snap.history);
    if (snap.preferences) setPreferences((prev) => ({ ...prev, ...snap.preferences }));
  }, []);

  const syncToBridge = useCallback(
    async (pluginRepos: string[], currentSong: Song | null, positionMs: number) => {
      await bridgeApi.pushSync(buildSnapshot(pluginRepos, currentSong, positionMs));
      notify('已上传数据快照到跨端同步服务');
    },
    [buildSnapshot, notify]
  );

  const syncFromBridge = useCallback(async () => {
    const { snapshot } = await bridgeApi.pullSync();
    if (!snapshot) {
      notify('同步服务中尚无云端快照');
      return;
    }
    applySnapshot(snapshot);
    notify('已从跨端同步服务恢复资料库与偏好');
  }, [applySnapshot, notify]);

  const importSnapshotJson = useCallback(
    (jsonText: string) => {
      const parsed = JSON.parse(jsonText) as SyncSnapshot;
      if (parsed.version !== 1) throw new Error('不支持的快照版本');
      applySnapshot(parsed);
      notify('已导入备份快照');
    },
    [applySnapshot, notify]
  );

  return {
    likedSongs,
    isSongLiked,
    toggleLikeSong,
    localPlaylists,
    createLocalPlaylist,
    setLocalPlaylistCover,
    renameLocalPlaylist,
    deleteLocalPlaylist,
    addSongToLocalPlaylist,
    removeSongFromLocalPlaylist,
    reorderLocalPlaylistTracks,
    exportPlaylistJson,
    exportAllPlaylistsJson,
    importPlaylistsJson,
    localTracks,
    importLocalAudioFiles,
    localAudioUrlsRef,
    localLrcMapRef,
    history,
    appendListeningRecord,
    preferences,
    updatePreferences,
    buildSnapshot,
    syncToBridge,
    syncFromBridge,
    importSnapshotJson,
  };
}
