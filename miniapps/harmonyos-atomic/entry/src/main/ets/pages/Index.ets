// 鸿蒙元服务纯原生主界面：四标签页（推荐、聚合搜索、沉浸正在播放与听歌报告），零 Web 套壳。

import {
  LyricLine,
  PluginBrief,
  TrackItem,
  formatDuration,
  formatQualityLabel
} from '../models/MusicModels';
import { bridgeService } from '../services/BridgeService';
import { PlayerSnapshot, audioPlayerService } from '../services/AudioPlayerService';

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

  @Builder
  TrackRow(track: TrackItem, list: TrackItem[]) {
    Row({ space: 12 }) {
      Column({ space: 4 }) {
        Text(track.title)
          .fontSize(15)
          .fontWeight(FontWeight.Medium)
          .fontColor('#FFFFFF')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(`${track.artist} · ${track.album || '单曲'}`)
          .fontSize(12)
          .fontColor('#9AA3B8')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)

      Text(formatQualityLabel(track.quality))
        .fontSize(11)
        .fontColor('#FF7C93')
        .padding({ left: 8, right: 8, top: 4, bottom: 4 })
        .backgroundColor('#361A26')
        .borderRadius(8)
    }
    .width('100%')
    .padding(14)
    .backgroundColor('#161A28')
    .borderRadius(16)
    .onClick(() => {
      audioPlayerService.playTrack(track, list);
      this.currentTab = 2;
    })
  }

  @Builder
  HomeTab() {
    Column({ space: 14 }) {
      Column({ space: 10 }) {
        Row() {
          Column({ space: 2 }) {
            Text('Coda-Omni')
              .fontSize(22)
              .fontWeight(FontWeight.Bold)
              .fontColor('#FFFFFF')
            Text('鸿蒙元服务纯原生轻应用')
              .fontSize(12)
              .fontColor('#9AA3B8')
          }
          .alignItems(HorizontalAlign.Start)
          .layoutWeight(1)

          Text(this.bridgeOnline ? '桥接在线' : '未连接')
            .fontSize(12)
            .fontColor(this.bridgeOnline ? '#64E68B' : '#FFBA5A')
            .padding({ left: 10, right: 10, top: 4, bottom: 4 })
            .backgroundColor(this.bridgeOnline ? '#1B3A29' : '#3C2A14')
            .borderRadius(12)
        }

        Row({ space: 8 }) {
          TextInput({ text: this.bridgeUrl, placeholder: '自托管 Bridge 地址' })
            .layoutWeight(1)
            .height(40)
            .fontColor('#FFFFFF')
            .backgroundColor('#0D1018')
            .borderRadius(12)
            .onChange((val: string) => {
              this.bridgeUrl = val;
            })

          Button('连接')
            .height(40)
            .backgroundColor('#FA2D48')
            .fontColor('#FFFFFF')
            .borderRadius(12)
            .onClick(() => {
              this.bridgeUrl = bridgeService.setBaseUrl(this.bridgeUrl);
              this.refreshBridge();
            })
        }

        Text(`已启用插件 ${this.plugins.length} 个 · 纯净宿主不内置或分发任何商业平台插件。`)
          .fontSize(11)
          .fontColor('#8E96A8')
      }
      .width('100%')
      .padding(16)
      .backgroundColor('#161B2B')
      .backdropBlur(20)
      .borderRadius(20)

      List({ space: 10 }) {
        ForEach(this.recommendTracks, (track: TrackItem) => {
          ListItem() {
            this.TrackRow(track, this.recommendTracks);
          }
        }, (track: TrackItem) => track.id)
      }
      .layoutWeight(1)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .padding(16)
  }

  @Builder
  SearchTab() {
    Column({ space: 14 }) {
      Row({ space: 8 }) {
        TextInput({ text: this.searchKeyword, placeholder: '搜索曲目、歌手或专辑' })
          .layoutWeight(1)
          .height(42)
          .fontColor('#FFFFFF')
          .backgroundColor('#161A28')
          .borderRadius(21)
          .onChange((val: string) => {
            this.searchKeyword = val;
          })

        Button('搜索')
          .height(42)
          .backgroundColor('#FA2D48')
          .fontColor('#FFFFFF')
          .borderRadius(21)
          .onClick(() => {
            this.handleSearch();
          })
      }

      List({ space: 10 }) {
        ForEach(this.searchResults, (track: TrackItem) => {
          ListItem() {
            this.TrackRow(track, this.searchResults);
          }
        }, (track: TrackItem) => track.id)
      }
      .layoutWeight(1)
      .width('100%')
    }
    .width('100%')
    .height('100%')
    .padding(16)
  }

  @Builder
  PlayerTab() {
    Column({ space: 14 }) {
      if (this.playerState.currentTrack === null) {
        Text('暂无正在播放的曲目，请从“推荐”或“搜索”点播。')
          .fontSize(14)
          .fontColor('#9AA3B8')
          .margin({ top: 120 })
      } else {
        Row() {
          Column({ space: 4 }) {
            Text(this.playerState.currentTrack.title)
              .fontSize(20)
              .fontWeight(FontWeight.Bold)
              .fontColor('#FFFFFF')
              .maxLines(1)
            Text(`${this.playerState.currentTrack.artist} · ${this.playerState.currentTrack.album || '单曲'}`)
              .fontSize(13)
              .fontColor('#AAB3C7')
              .maxLines(1)
          }
          .layoutWeight(1)
          .alignItems(HorizontalAlign.Start)

          Button(audioPlayerService.isFavorite(this.playerState.currentTrack.id) ? '♥' : '♡')
            .backgroundColor('#23283B')
            .fontColor('#FA2D48')
            .borderRadius(20)
            .onClick(() => audioPlayerService.toggleFavorite())
        }
        .width('100%')

        Row({ space: 8 }) {
          Text(`歌词偏移 ${this.playerState.lyricOffsetSec}s`)
            .fontSize(12)
            .fontColor('#9AA3B8')
            .layoutWeight(1)
          Button('-0.5s')
            .height(28)
            .fontSize(11)
            .backgroundColor('#22273A')
            .onClick(() => audioPlayerService.adjustLyricOffset(-0.5))
          Button('+0.5s')
            .height(28)
            .fontSize(11)
            .backgroundColor('#22273A')
            .onClick(() => audioPlayerService.adjustLyricOffset(0.5))
        }
        .width('100%')

        List({ space: 10 }) {
          ForEach(this.playerState.lyrics, (line: LyricLine, idx: number) => {
            ListItem() {
              Text(line.text)
                .width('100%')
                .textAlign(TextAlign.Center)
                .fontSize(idx === this.playerState.activeLyricIndex ? 17 : 14)
                .fontWeight(idx === this.playerState.activeLyricIndex ? FontWeight.Bold : FontWeight.Normal)
                .fontColor(idx === this.playerState.activeLyricIndex ? '#FFFFFF' : '#7E879E')
            }
          }, (line: LyricLine) => `${line.time}-${line.text}`)
        }
        .layoutWeight(1)
        .width('100%')
        .padding(14)
        .backgroundColor('#131724')
        .borderRadius(18)

        Column({ space: 4 }) {
          Slider({
            value: this.playerState.currentTimeSec,
            min: 0,
            max: this.playerState.durationSec > 0 ? this.playerState.durationSec : 100
          })
            .selectedColor('#FA2D48')
            .trackColor('#2C3349')
            .onChange((val: number, mode: SliderChangeMode) => {
              if (mode === SliderChangeMode.End) {
                audioPlayerService.seekTo(val);
              }
            })

          Row() {
            Text(formatDuration(this.playerState.currentTimeSec)).fontSize(11).fontColor('#9AA3B8')
            Blank()
            Text(formatDuration(this.playerState.durationSec)).fontSize(11).fontColor('#9AA3B8')
          }
          .width('100%')
        }

        Row({ space: 12 }) {
          Button(this.playerState.playMode)
            .height(36)
            .fontSize(12)
            .backgroundColor('#202537')
            .onClick(() => audioPlayerService.cyclePlayMode())
          Button('上一首')
            .height(40)
            .backgroundColor('#23293D')
            .onClick(() => audioPlayerService.playPrev())
          Button(this.playerState.isPlaying ? '暂停' : '播放')
            .height(46)
            .backgroundColor('#FA2D48')
            .fontColor('#FFFFFF')
            .onClick(() => audioPlayerService.togglePlay())
          Button('下一首')
            .height(40)
            .backgroundColor('#23293D')
            .onClick(() => audioPlayerService.playNext(false))
        }
        .justifyContent(FlexAlign.Center)
        .width('100%')
      }
    }
    .width('100%')
    .height('100%')
    .padding(16)
  }

  @Builder
  LibraryTab() {
    Column({ space: 14 }) {
      Column({ space: 10 }) {
        Text('我的听歌报告')
          .fontSize(18)
          .fontWeight(FontWeight.Bold)
          .fontColor('#FFFFFF')
        Row({ space: 10 }) {
          Column({ space: 4 }) {
            Text(`${this.playerState.stats.totalPlays}`).fontSize(18).fontWeight(FontWeight.Bold).fontColor('#FF6D86')
            Text('累计播放次').fontSize(11).fontColor('#9AA3B8')
          }.layoutWeight(1).padding(12).backgroundColor('#1E2436').borderRadius(14)

          Column({ space: 4 }) {
            Text(`${Math.round(this.playerState.stats.totalSeconds / 60)}`).fontSize(18).fontWeight(FontWeight.Bold).fontColor('#FF6D86')
            Text('收听分钟').fontSize(11).fontColor('#9AA3B8')
          }.layoutWeight(1).padding(12).backgroundColor('#1E2436').borderRadius(14)

          Column({ space: 4 }) {
            Text(this.playerState.stats.topArtist).fontSize(15).fontWeight(FontWeight.Bold).fontColor('#FF6D86').maxLines(1)
            Text('最常听歌手').fontSize(11).fontColor('#9AA3B8')
          }.layoutWeight(1).padding(12).backgroundColor('#1E2436').borderRadius(14)
        }
      }
      .width('100%')
      .padding(16)
      .backgroundColor('#161B2B')
      .borderRadius(20)

      Text(`我喜欢 (${this.playerState.favorites.length})`)
        .fontSize(16)
        .fontWeight(FontWeight.Bold)
        .fontColor('#FFFFFF')
        .width('100%')

      List({ space: 10 }) {
        ForEach(this.playerState.favorites, (track: TrackItem) => {
          ListItem() {
            this.TrackRow(track, this.playerState.favorites);
          }
        }, (track: TrackItem) => track.id)
      }
      .layoutWeight(1)
      .width('100%')

      Text('遵循 PolyForm Noncommercial License 1.0.0（严禁商用）· 全端原生零 WebView 套壳。')
        .fontSize(11)
        .fontColor('#8E96A8')
    }
    .width('100%')
    .height('100%')
    .padding(16)
  }

  build() {
    Tabs({ barPosition: BarPosition.End, index: this.currentTab }) {
      TabContent() {
        this.HomeTab();
      }.tabBar('推荐')

      TabContent() {
        this.SearchTab();
      }.tabBar('搜索')

      TabContent() {
        this.PlayerTab();
      }.tabBar('播放')

      TabContent() {
        this.LibraryTab();
      }.tabBar('音乐库')
    }
    .onChange((idx: number) => {
      this.currentTab = idx;
    })
    .backgroundColor('#0B0D14')
    .barBackgroundColor('#111420')
    .width('100%')
    .height('100%')
  }
}
