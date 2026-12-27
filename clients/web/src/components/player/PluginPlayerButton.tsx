// 由用户打开插件声明的独立订阅播放器，关闭时卸载播放页面。

import React, { useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { ExternalLink, X } from 'lucide-react';
import type { Song } from '@coda-omni/core';
import { pluginPlayerLinks } from '../../services/pluginPlayer';
import { useApp } from '../../state/AppContext';
import '../../styles/plugin-player.css';

export function PluginPlayerButton({ song }: { song: Song }) {
  const { activeSources, plugins, isPlaying, pausePlayback } = useApp();
  const [opened, setOpened] = useState<string | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const source = activeSources.find((s) => s.id === song.sourceId && s.mode === 'enabled');
  const plugin = source && plugins.find((p) => p.id === source.pluginId && p.active && p.mode === 'enabled');
  const links = plugin && pluginPlayerLinks(plugin.manifest, song.sourceId, song.data?.webPlayerPath, location.origin);
  const visible = !!links && opened === links.embed;

  useEffect(() => {
    if (visible) dialog.current?.showModal();
    else setOpened(null);
  }, [visible]);

  useEffect(() => {
    if (visible && isPlaying) pausePlayback();
  }, [visible, isPlaying, pausePlayback]);

  if (!source || !links) return null;
  return (
    <>
      <button
        className="plugin-player-button"
        type="button"
        aria-haspopup="dialog"
        title={source.name + ' · ' + links.host}
        onKeyDown={(event) => event.stopPropagation()}
        onClick={(event) => {
          event.stopPropagation();
          setOpened(links.embed);
        }}
      >
        会员播放
      </button>
      {visible && createPortal(
        <dialog
          className="plugin-player-dialog"
          aria-label={source.name + ' 会员播放'}
          ref={dialog}
          onClick={(event) => event.stopPropagation()}
          onKeyDown={(event) => event.stopPropagation()}
          onClose={() => setOpened(null)}
        >
          <header>
            <strong>{source.name}</strong>
            <span>{links.host}</span>
            <button className="btn-icon" aria-label="关闭播放器" onClick={() => dialog.current?.close()}>
              <X size={18} />
            </button>
          </header>
          <iframe
            title={song.title + ' · ' + source.name}
            src={links.embed}
            allow="autoplay; encrypted-media"
            sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox"
            referrerPolicy="no-referrer"
          />
          <p>请在平台播放器中登录并播放。整曲权限由订阅和账号地区决定，关闭此窗口会停止播放。</p>
          <a href={links.open} target="_blank" rel="noopener noreferrer" onClick={() => dialog.current?.close()}>
            前往 {links.site} 播放 <ExternalLink size={14} />
          </a>
        </dialog>,
        document.body
      )}
    </>
  );
}
