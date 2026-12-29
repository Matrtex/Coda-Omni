// 全局应用上下文聚合层：组合导航、桥接、资料库与播放控制状态，并提供向后兼容的 useApp() 门面。

import React, { createContext, useContext, useMemo } from 'react';
import type {
  CustomLxSourceRecord,
  InstalledPluginRecord,
  ListeningRecord,
  LocalPlaylist,
  Playlist,
  PlaylistCoverImage,
  PluginForceUpdateStatus,
  Song,
  UserPreferences,
} from '@coda-omni/core';
import type { ActiveSourceSummary, BridgeHealth, PlatformAuthSummaryItem } from '../services/bridge';
import {
  NavigationProvider,
  useNavigation,
  type DetailRoute,
  type NavTab,
  type NavigationContextValue,
  type ToastItem,
} from './NavigationContext';
import { PlaybackProvider, usePlayback, type PlaybackContextValue } from './PlaybackContext';
import { usePlaybackProgress } from './PlaybackProgressContext';
import { useBridgeState } from './useBridgeState';
import { useLibraryStore } from './useLibraryStore';

export { useNavigation, usePlayback, usePlaybackProgress };
export type { DetailRoute, NavTab, ToastItem };

export interface AppContextValue extends NavigationContextValue, Omit<PlaybackContextValue, 'getCurrentPositionMs'> {
  bridgeOnline: boolean;
  bridgeHealth: BridgeHealth | null;
  plugins: InstalledPluginRecord[];
  activeSources: ActiveSourceSummary[];
  lxSources: CustomLxSourceRecord[];
  pluginRepos: string[];
  authPlatforms: PlatformAuthSummaryItem[];
  cloudPlaylists: Playlist[];
  pluginUpdateStatus: PluginForceUpdateStatus | null;
  retryForcePluginUpdate: () => Promise<void>;
  refreshBridgeState: () => Promise<void>;
  refreshAuthSummary: () => Promise<void>;

  likedSongs: Song[];
  isSongLiked: (song: Song) => boolean;
  toggleLikeSong: (song: Song) => void;
  localPlaylists: LocalPlaylist[];
  createLocalPlaylist: (
    title: string,
    description?: string,
    coverImage?: PlaylistCoverImage | null,
    initialSongs?: Song[],
    silent?: boolean
  ) => LocalPlaylist | null;
  setLocalPlaylistCover: (id: string, coverImage: PlaylistCoverImage | null) => void;
  renameLocalPlaylist: (id: string, title: string) => boolean;
  deleteLocalPlaylist: (id: string) => void;
  addSongToLocalPlaylist: (playlistId: string, song: Song) => boolean;
  removeSongFromLocalPlaylist: (playlistId: string, songKey: string) => void;
  reorderLocalPlaylistTracks: (playlistId: string, fromIndex: number, toIndex: number) => void;
  exportPlaylistJson: (playlistId: string) => string;
  exportAllPlaylistsJson: () => string;
  importPlaylistsJson: (
    rawText: string,
    options?: { coverPixelVerified?: boolean }
  ) => {
    addedPlaylists: number;
    mergedPlaylists: number;
    addedSongs: number;
  };
  localTracks: Song[];
  importLocalAudioFiles: (files: FileList | File[]) => Promise<number>;
  history: ListeningRecord[];

  preferences: UserPreferences;
  isDarkTheme: boolean;
  updatePreferences: (patch: Partial<UserPreferences>) => void;
  syncToBridge: () => Promise<void>;
  syncFromBridge: () => Promise<void>;
  exportSnapshotJson: () => string;
  importSnapshotJson: (jsonText: string) => void;
}

const AppFacadeContext = createContext<AppContextValue | null>(null);

const AppFacadeBridge: React.FC<{
  bridge: ReturnType<typeof useBridgeState>;
  lib: ReturnType<typeof useLibraryStore>;
  children: React.ReactNode;
}> = ({ bridge, lib, children }) => {
  const nav = useNavigation();
  const playback = usePlayback();

  const value = useMemo<AppContextValue>(
    () => ({
      ...nav,
      ...bridge,
      ...playback,
      likedSongs: lib.likedSongs,
      isSongLiked: lib.isSongLiked,
      toggleLikeSong: lib.toggleLikeSong,
      localPlaylists: lib.localPlaylists,
      createLocalPlaylist: lib.createLocalPlaylist,
      setLocalPlaylistCover: lib.setLocalPlaylistCover,
      renameLocalPlaylist: lib.renameLocalPlaylist,
      deleteLocalPlaylist: lib.deleteLocalPlaylist,
      addSongToLocalPlaylist: lib.addSongToLocalPlaylist,
      removeSongFromLocalPlaylist: lib.removeSongFromLocalPlaylist,
      reorderLocalPlaylistTracks: lib.reorderLocalPlaylistTracks,
      exportPlaylistJson: lib.exportPlaylistJson,
      exportAllPlaylistsJson: lib.exportAllPlaylistsJson,
      importPlaylistsJson: lib.importPlaylistsJson,
      localTracks: lib.localTracks,
      importLocalAudioFiles: lib.importLocalAudioFiles,
      history: lib.history,
      preferences: lib.preferences,
      isDarkTheme:
        lib.preferences.themeMode === 'system'
          ? typeof window !== 'undefined' && window.matchMedia('(prefers-color-scheme: dark)').matches
          : lib.preferences.themeMode === 'dark',
      updatePreferences: lib.updatePreferences,
      syncToBridge: () => lib.syncToBridge(bridge.pluginRepos, playback.currentSong, playback.getCurrentPositionMs()),
      syncFromBridge: lib.syncFromBridge,
      exportSnapshotJson: () =>
        JSON.stringify(lib.buildSnapshot(bridge.pluginRepos, playback.currentSong, playback.getCurrentPositionMs()), null, 2),
      importSnapshotJson: lib.importSnapshotJson,
    }),
    [nav, bridge, playback, lib]
  );

  return <AppFacadeContext.Provider value={value}>{children}</AppFacadeContext.Provider>;
};

const AppStateComposer: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { notify } = useNavigation();
  const bridge = useBridgeState();
  const lib = useLibraryStore(notify);

  return (
    <PlaybackProvider
      preferences={lib.preferences}
      updatePreferences={lib.updatePreferences}
      localAudioUrlsRef={lib.localAudioUrlsRef}
      localLrcMapRef={lib.localLrcMapRef}
      appendListeningRecord={lib.appendListeningRecord}
    >
      <AppFacadeBridge bridge={bridge} lib={lib}>
        {children}
      </AppFacadeBridge>
    </PlaybackProvider>
  );
};

export function AppProvider({ children }: { children: React.ReactNode }) {
  return (
    <NavigationProvider>
      <AppStateComposer>{children}</AppStateComposer>
    </NavigationProvider>
  );
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppFacadeContext);
  if (!ctx) throw new Error('useApp 必须在 AppProvider 内部调用');
  return ctx;
}
