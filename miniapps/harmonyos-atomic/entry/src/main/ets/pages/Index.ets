// 鸿蒙元服务纯原生主外壳：统筹四标签页导航、Bridge 连接刷新与播放服务状态订阅。

import { HomeTabView } from '../components/HomeTabView';
import { LibraryTabView } from '../components/LibraryTabView';
import { PlayerTabView } from '../components/PlayerTabView';
import { SearchTabView } from '../components/SearchTabView';
import { PluginBrief, TrackItem } from '../models/MusicModels';
import { PlayerSnapshot, audioPlayerService } from '../services/AudioPlayerService';
import { bridgeService } from '../services/BridgeService';

@Entry
@Component
struct Index {
  @State currentTab: number = 0;
  @State bridgeUrl: string = bridgeService.getBaseUrl();
  @State bridgeOnline: boolean = false;
  @State plugins: PluginBrief[] = [];
  @State recommendTracks: TrackItem[] = [];
  @State searchKeyword: string = '';
  @State searchResults: TrackItem[] = [];
  @State playerState: PlayerSnapshot = audioPlayerService.getSnapshot();

  private unsubscribe: (() => void) | null = null;

  aboutToAppear(): void {
    this.unsubscribe = audioPlayerService.subscribe((snap: PlayerSnapshot) => {
      this.playerState = snap;
    });
    this.refreshBridge();
  }

  aboutToDisappear(): void {
    if (this.unsubscribe) {
      this.unsubscribe();
      this.unsubscribe = null;
    }
  }

  private async refreshBridge(): Promise<void> {
    this.bridgeOnline = await bridgeService.checkHealth();
    if (!this.bridgeOnline) {
      this.plugins = [];
      this.recommendTracks = [];
      return;
    }
    try {
      this.plugins = await bridgeService.listPlugins();
      this.recommendTracks = await bridgeService.fetchRecommend('');
    } catch (_err) {
      this.recommendTracks = [];
    }
  }

  private async handleSearch(): Promise<void> {
    const kw = this.searchKeyword.trim();
    if (!kw) return;
    try {
      this.searchResults = await bridgeService.searchTracks(kw);
    } catch (_err) {
      this.searchResults = [];
    }
  }

  private playTrackAndOpenPlayer(track: TrackItem, list: TrackItem[]): void {
    audioPlayerService.playTrack(track, list);
    this.currentTab = 2;
  }

  build() {
    Tabs({ barPosition: BarPosition.End, index: this.currentTab }) {
      TabContent() {
        HomeTabView({
          bridgeUrl: this.bridgeUrl,
          bridgeOnline: this.bridgeOnline,
          pluginCount: this.plugins.length,
          recommendTracks: this.recommendTracks,
          onConnect: () => {
            this.bridgeUrl = bridgeService.setBaseUrl(this.bridgeUrl);
            this.refreshBridge();
          },
          onPlayTrack: (track: TrackItem, list: TrackItem[]) => {
            this.playTrackAndOpenPlayer(track, list);
          }
        })
      }.tabBar('推荐')

      TabContent() {
        SearchTabView({
          searchKeyword: this.searchKeyword,
          searchResults: this.searchResults,
          onSearch: () => {
            this.handleSearch();
          },
          onPlayTrack: (track: TrackItem, list: TrackItem[]) => {
            this.playTrackAndOpenPlayer(track, list);
          }
        })
      }.tabBar('搜索')

      TabContent() {
        PlayerTabView({ playerState: this.playerState })
      }.tabBar('播放')

      TabContent() {
        LibraryTabView({
          playerState: this.playerState,
          onPlayTrack: (track: TrackItem, list: TrackItem[]) => {
            this.playTrackAndOpenPlayer(track, list);
          }
        })
      }.tabBar('音乐库')
    }
    .onChange((idx: number) => {
      this.currentTab = idx;
    })
    .backgroundColor('#111216')
    .barBackgroundColor('#99181B24')
    .barBackgroundBlurStyle(BlurStyle.COMPONENT_THIN)
    .width('100%')
    .height('100%')
  }
}
