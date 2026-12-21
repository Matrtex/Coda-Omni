// Web 端主页分类「查看全部」展开视图：支持精选歌单、为你挑选、热门唱片、最近播放与热门榜单全量网格/列表展示。

import React from 'react';
import { ChevronLeft, Play } from 'lucide-react';
import { formatArtists, getSongKey } from '@coda-omni/core';
import type { Album, Playlist, Song } from '@coda-omni/core';
import { buildProxiedImageUrl } from '../../services/bridgeApi';
import { generateCoverDataUri } from '../../services/localAudio';
import { CardPlayButton } from '../common/CardPlayButton';
import { GlassButton } from '../common/LiquidGlassUI';
import { AppleSongMatrix } from './HomeShelves';

export type HomeCollectionKind = 'editorial' | 'songs' | 'albums' | 'recent' | 'charts';

interface HomeCollectionViewProps {
  kind: HomeCollectionKind;
  title: string;
  playlists: Playlist[];
  albums: Album[];
  songs: Song[];
  currentSongKey: string;
  isPlaying: boolean;
  isCollectionPlaying: (key: string) => boolean;
  onBack: () => void;
  onOpenPlaylist: (pl: Playlist) => void;
  onQuickPlayPlaylist: (pl: Playlist) => void;
  onOpenAlbum: (al: Album) => void;
  onQuickPlayAlbum: (al: Album) => void;
  onPlaySongs: (songs: Song[], idx: number) => void;
  onTogglePlayPause: () => void;
}

export const HomeCollectionView: React.FC<HomeCollectionViewProps> = ({
  kind,
  title,
  playlists,
  albums,
  songs,
  currentSongKey,
  isPlaying,
  isCollectionPlaying,
  onBack,
  onOpenPlaylist,
  onQuickPlayPlaylist,
  onOpenAlbum,
  onQuickPlayAlbum,
  onPlaySongs,
  onTogglePlayPause,
}) => {
  const isTrackMode = kind === 'songs' || kind === 'recent';

  return (
    <div className="page-container">
      <div className="am-page-header">
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <button
            type="button"
            className="detail-back-orb"
            aria-label="返回主页"
            title="返回主页"
            onClick={onBack}
          >
            <ChevronLeft size={18} />
          </button>
          <div>
            <h1 className="am-page-title" style={{ fontSize: 28 }}>
              {title}
            </h1>
            <p className="page-subtitle" style={{ margin: '4px 0 0' }}>
              {kind === 'albums'
                ? `共 ${albums.length} 张热门唱片`
                : isTrackMode
                  ? `共 ${songs.length} 首曲目`
                  : `共 ${playlists.length} 个精选歌单`}
            </p>
          </div>
        </div>

        {isTrackMode && songs.length > 0 && (
          <GlassButton
            size="sm"
            material="tinted"
            icon={<Play size={13} fill="currentColor" style={{ marginLeft: 1 }} />}
            iconPosition="start"
            onClick={() => onPlaySongs(songs, 0)}
          >
            播放全部
          </GlassButton>
        )}
      </div>

      {kind === 'songs' && <AppleSongMatrix songs={songs} />}

      {kind === 'recent' && (
        <div className="am-collection-grid">
          {songs.map((song, idx) => {
            const key = getSongKey(song);
            const playingThis = isPlaying && key === currentSongKey;
            const cover =
              buildProxiedImageUrl(song.coverUrl) ||
              generateCoverDataUri(song.title, formatArtists(song.artists));
            return (
              <div key={`${key}-${idx}`} className="am-square-card" onClick={() => onPlaySongs(songs, idx)}>
                <div className="am-square-cover-wrap">
                  <img className="media-card-cover" src={cover} alt={song.title} loading="lazy" />
                  <CardPlayButton
                    isPlayingActive={playingThis}
                    label={playingThis ? `暂停 ${song.title}` : `播放 ${song.title}`}
                    onClick={() => {
                      if (key === currentSongKey) onTogglePlayPause();
                      else onPlaySongs(songs, idx);
                    }}
                  />
                </div>
                <div className="am-square-title">{song.title}</div>
                <div className="am-square-sub">{formatArtists(song.artists)}</div>
              </div>
            );
          })}
        </div>
      )}

      {kind === 'albums' && (
        <div className="am-collection-grid">
          {albums.map((al) => {
            const cover = buildProxiedImageUrl(al.coverUrl) || generateCoverDataUri(al.title);
            const playingThis = isCollectionPlaying(`al:${al.sourceId}:${al.id}`);
            return (
              <div key={`${al.sourceId}-${al.id}`} className="am-square-card" onClick={() => onOpenAlbum(al)}>
                <div className="am-square-cover-wrap">
                  <img className="media-card-cover" src={cover} alt={al.title} loading="lazy" />
                  <CardPlayButton
                    isPlayingActive={playingThis}
                    label={playingThis ? `暂停 ${al.title}` : `播放 ${al.title}`}
                    onClick={() => onQuickPlayAlbum(al)}
                  />
                </div>
                <div className="am-square-title">{al.title}</div>
                <div className="am-square-sub">{al.artists ? formatArtists(al.artists) : al.releaseDate || '热门专辑'}</div>
              </div>
            );
          })}
        </div>
      )}

      {(kind === 'editorial' || kind === 'charts') && (
        <div className="am-collection-grid">
          {playlists.map((pl) => {
            const cover = buildProxiedImageUrl(pl.coverUrl) || generateCoverDataUri(pl.title);
            const playingThis = isCollectionPlaying(`pl:${pl.sourceId}:${pl.id}`);
            return (
              <div key={`${pl.sourceId}-${pl.id}`} className="am-square-card" onClick={() => onOpenPlaylist(pl)}>
                <div className="am-square-cover-wrap">
                  <img className="media-card-cover" src={cover} alt={pl.title} loading="lazy" />
                  <CardPlayButton
                    isPlayingActive={playingThis}
                    label={playingThis ? `暂停 ${pl.title}` : `播放 ${pl.title}`}
                    onClick={() => onQuickPlayPlaylist(pl)}
                  />
                </div>
                <div className="am-square-title">{pl.title}</div>
                <div className="am-square-sub">{pl.copywriter || pl.creatorName || 'Coda-Omni 精选'}</div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
