// 鸿蒙元服务推荐主页标签组件：桥接地址配置卡片与推荐曲目列表。

import { TrackItem } from '../models/MusicModels';
import { TrackRowItem } from './TrackRowItem';

@Component
export struct HomeTabView {
  @Link bridgeUrl: string;
  @Prop bridgeOnline: boolean = false;
  @Prop pluginCount: number = 0;
  @Link recommendTracks: TrackItem[];
  onConnect: () => void = () => {};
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
              this.onConnect();
            })
        }

        Text(`已启用插件 ${this.pluginCount} 个 · 纯净宿主不内置或分发任何商业平台插件。`)
          .fontSize(11)
          .fontColor('#8E96A8')
      }
      .width('100%')
      .padding(16)
      .backgroundColor('#17181D')
      .borderRadius(18)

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
