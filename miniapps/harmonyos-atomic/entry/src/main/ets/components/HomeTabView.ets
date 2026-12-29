// 鸿蒙元服务推荐主页标签组件：桥接地址配置卡片与推荐曲目列表。

import { TrackItem } from '../models/MusicModels';
import { TrackRowItem } from './TrackRowItem';

@Component
export struct HomeTabView {
  @Link bridgeUrl: string;
  @Prop bridgeOnline: boolean = false;
  @Prop pluginCount: number = 0;
  @Prop pluginUpdateState: string = 'idle';
  @Prop pluginUpdateMessage: string = '';
  @Link recommendTracks: TrackItem[];
  onConnect: () => void = () => {};
  onRetryForceUpdate: () => void = () => {};
  onPlayTrack: (track: TrackItem, list: TrackItem[]) => void = () => {};

  build() {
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
            .fontColor('#F2F3F6')
            .backgroundColor('#0B0B0D')
            .borderRadius(20)
            .onChange((val: string) => {
              this.bridgeUrl = val;
            })

          Button('连接')
            .height(40)
            .backgroundColor('#F2F3F6')
            .fontColor('#0E0F12')
            .borderRadius(20)
            .onClick(() => {
              this.onConnect();
            })
        }

        Text(`已接入 ${this.pluginCount} 个音乐服务 · 全端原生轻应用，免登录即听公开访客音源。`)
          .fontSize(11)
          .fontColor('#8E9099')
      }
      .width('100%')
      .padding(16)
      .backgroundColor('#141418')
      .borderRadius(18)

      if (this.pluginUpdateState === 'updating' || this.pluginUpdateState === 'failed') {
        Row({ space: 10 }) {
          Text(this.pluginUpdateMessage)
            .fontSize(12)
            .fontWeight(FontWeight.Medium)
            .fontColor('#FFFFFF')
            .layoutWeight(1)
          if (this.pluginUpdateState === 'failed') {
            Button('重试')
              .height(30)
              .fontSize(12)
              .backgroundColor('#FA2D48')
              .fontColor('#FFFFFF')
              .borderRadius(15)
              .onClick(() => {
                this.onRetryForceUpdate();
              })
          }
        }
        .width('100%')
        .padding({ left: 14, right: 14, top: 10, bottom: 10 })
        .backgroundColor(this.pluginUpdateState === 'failed' ? '#3A1620' : '#16263D')
        .borderRadius(14)
      }

      List({ space: 10 }) {
        ForEach(this.recommendTracks, (track: TrackItem) => {
          ListItem() {
            TrackRowItem({
              track: track,
              onSelect: () => {
                this.onPlayTrack(track, this.recommendTracks);
              }
            })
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
}
