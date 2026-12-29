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
  @State pluginUpdateState: string = 'idle';
  @State pluginUpdateMessage: string = '';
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
      const updateStatus = await bridgeService.getPluginUpdateStatus();
      this.applyForceUpdateStatus(updateStatus);
      this.plugins = await bridgeService.listPlugins();
      this.recommendTracks = await bridgeService.fetchRecommend('');
    } catch (_err) {
      this.recommendTracks = [];
    }
  }

  private applyForceUpdateStatus(status: Record<string, Object>): void {
    const stateVal = status['state'];
    const msgVal = status['message'];
    const state = typeof stateVal === 'string' ? stateVal : 'idle';
    this.pluginUpdateState = state;
    this.pluginUpdateMessage = typeof msgVal === 'string' && msgVal.length > 0
      ? msgVal
      : (state === 'failed' ? '插件更新失败，请重试' : '正在更新必要插件…');
  }

  private async retryForceUpdate(): Promise<void> {
    this.pluginUpdateState = 'updating';
    this.pluginUpdateMessage = '正在更新必要插件…';
    try {
      const next = await bridgeService.triggerForcePluginUpdate();
      this.applyForceUpdateStatus(next);
      if (this.pluginUpdateState !== 'failed') {
        await this.refreshBridge();
      }
    } catch (_err) {
      this.pluginUpdateState = 'failed';
      this.pluginUpdateMessage = '插件更新失败，请重试';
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

  @Builder
  private buildCodaTab(index: number, label: string, commands: string) {
    Column({ space: 3 }) {
      Path()
        .width(20)
        .height(20)
        .commands(commands)
        .fill(this.currentTab === index ? '#26F2F3F6' : '#1A8E9099')
        .stroke(this.currentTab === index ? '#F2F3F6' : '#8E9099')
        .strokeWidth(1.8)
        .strokeLineCap(LineCapStyle.Round)
        .strokeLineJoin(LineJoinStyle.Round)
      Text(label)
        .fontSize(10)
        .fontWeight(this.currentTab === index ? FontWeight.Medium : FontWeight.Normal)
        .fontColor(this.currentTab === index ? '#F2F3F6' : '#8E9099')
    }
    .justifyContent(FlexAlign.Center)
    .width('100%')
    .height('100%')
  }

  build() {
    Tabs({ barPosition: BarPosition.End, index: this.currentTab }) {
      TabContent() {
        HomeTabView({
          bridgeUrl: this.bridgeUrl,
          bridgeOnline: this.bridgeOnline,
          pluginCount: this.plugins.length,
          pluginUpdateState: this.pluginUpdateState,
          pluginUpdateMessage: this.pluginUpdateMessage,
          recommendTracks: this.recommendTracks,
          onConnect: () => {
            this.bridgeUrl = bridgeService.setBaseUrl(this.bridgeUrl);
            this.refreshBridge();
          },
          onRetryForceUpdate: () => {
            this.retryForceUpdate();
          },
          onPlayTrack: (track: TrackItem, list: TrackItem[]) => {
            this.playTrackAndOpenPlayer(track, list);
          }
        })
      }.tabBar(this.buildCodaTab(0, '主页', 'M 4 10 C 4 6 7 3 10 3 C 13 3 16 6 16 10 V 15 C 16 16.4 15 17.2 13.6 17.2 H 6.4 C 5 17.2 4 16.4 4 15 Z'))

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
      }.tabBar(this.buildCodaTab(1, '搜索', 'M 9 3.5 A 5.5 5.5 0 1 0 9 14.5 A 5.5 5.5 0 1 0 9 3.5 Z M 13.2 13.2 L 17 17'))

      TabContent() {
        PlayerTabView({ playerState: this.playerState })
      }.tabBar(this.buildCodaTab(2, '播放', 'M 6.5 4 H 13.5 A 3.2 3.2 0 0 1 16.7 7.2 V 12.8 A 3.2 3.2 0 0 1 13.5 16 H 6.5 A 3.2 3.2 0 0 1 3.3 12.8 V 7.2 A 3.2 3.2 0 0 1 6.5 4 Z'))

      TabContent() {
        LibraryTabView({
          playerState: this.playerState,
          onPlayTrack: (track: TrackItem, list: TrackItem[]) => {
            this.playTrackAndOpenPlayer(track, list);
          }
        })
      }.tabBar(this.buildCodaTab(3, '音乐库', 'M 5.5 4 H 11.5 A 2.2 2.2 0 0 1 13.7 6.2 V 13.8 A 2.2 2.2 0 0 1 11.5 16 H 5.5 A 2.2 2.2 0 0 1 3.3 13.8 V 6.2 A 2.2 2.2 0 0 1 5.5 4 Z'))
    }
    .onChange((idx: number) => {
      this.currentTab = idx;
    })
    .backgroundColor('#0B0B0D')
    .barBackgroundColor('#CC111114')
    .barBackgroundBlurStyle(BlurStyle.COMPONENT_THIN)
    .width('100%')
    .height('100%')
  }
}
