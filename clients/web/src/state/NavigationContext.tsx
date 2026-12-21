// 应用导航与全局 Toast 通知上下文：管理主标签页、详情抽屉、正在播放全屏层、待播队列抽屉与选中音源。

import React, { createContext, useCallback, useContext, useMemo, useState } from 'react';
import type { Album, Artist, Playlist } from '@coda-omni/core';

export type NavTab =
  | 'home'
  | 'explore'
  | 'search'
  | 'coverflow'
  | 'library'
  | 'report'
  | 'plugins'
  | 'settings';

export type DetailRoute =
  | { kind: 'playlist'; playlist: Playlist; localPlaylistId?: string }
  | { kind: 'album'; album: Album }
  | { kind: 'artist'; artist: Artist };

export interface ToastItem {
  id: string;
  message: string;
}

export interface NavigationContextValue {
  activeTab: NavTab;
  setActiveTab: (tab: NavTab) => void;
  detailRoute: DetailRoute | null;
  openDetail: (route: DetailRoute) => void;
  closeDetail: () => void;
  nowPlayingOpen: boolean;
  setNowPlayingOpen: (open: boolean) => void;
  queueDrawerOpen: boolean;
  setQueueDrawerOpen: React.Dispatch<React.SetStateAction<boolean>>;
  selectedSourceId: string;
  setSelectedSourceId: (id: string) => void;
  toasts: ToastItem[];
  notify: (message: string) => void;
  dismissToast: (id: string) => void;
}

const NavigationContext = createContext<NavigationContextValue | null>(null);

export const NavigationProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [activeTab, setActiveTabState] = useState<NavTab>('home');
  const [detailRoute, setDetailRoute] = useState<DetailRoute | null>(null);
  const [nowPlayingOpen, setNowPlayingOpenState] = useState(false);
  const [queueDrawerOpen, setQueueDrawerOpen] = useState(false);
  const [selectedSourceId, setSelectedSourceId] = useState<string>('aggregate');
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const setActiveTab = useCallback((tab: NavTab) => {
    setDetailRoute(null);
    setActiveTabState(tab);
  }, []);

  const setNowPlayingOpen = useCallback((open: boolean) => {
    if (open) setQueueDrawerOpen(false);
    setNowPlayingOpenState(open);
  }, []);

  const openDetail = useCallback((route: DetailRoute) => setDetailRoute(route), []);
  const closeDetail = useCallback(() => setDetailRoute(null), []);

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const notify = useCallback((message: string) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
    setToasts((prev) => [...prev.slice(-2), { id, message }]);
    const doc = document as Document & { ariaNotify?: (text: string) => void };
    if (typeof doc.ariaNotify === 'function') {
      try {
        doc.ariaNotify(message);
      } catch {
        // 忽略不受支持的宿主实现
      }
    }
    window.setTimeout(() => setToasts((prev) => prev.filter((t) => t.id !== id)), 3000);
  }, []);

  const value = useMemo<NavigationContextValue>(
    () => ({
      activeTab,
      setActiveTab,
      detailRoute,
      openDetail,
      closeDetail,
      nowPlayingOpen,
      setNowPlayingOpen,
      queueDrawerOpen,
      setQueueDrawerOpen,
      selectedSourceId,
      setSelectedSourceId,
      toasts,
      notify,
      dismissToast,
    }),
    [
      activeTab,
      setActiveTab,
      detailRoute,
      openDetail,
      closeDetail,
      nowPlayingOpen,
      setNowPlayingOpen,
      queueDrawerOpen,
      selectedSourceId,
      toasts,
      notify,
      dismissToast,
    ]
  );

  return <NavigationContext.Provider value={value}>{children}</NavigationContext.Provider>;
};

export function useNavigation(): NavigationContextValue {
  const ctx = useContext(NavigationContext);
  if (!ctx) throw new Error('useNavigation 必须在 NavigationProvider 内部调用');
  return ctx;
}
