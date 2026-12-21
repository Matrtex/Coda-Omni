// 鸿蒙元服务音乐库与听歌报告标签组件：统计面板、跨端快照同步与我喜欢的曲目列表。

import { TrackItem } from '../models/MusicModels';
import { PlayerSnapshot, audioPlayerService } from '../services/AudioPlayerService';
import { TrackRowItem } from './TrackRowItem';

@Component
export struct LibraryTabView {
  @Link playerState: PlayerSnapshot;
  @State syncTip: string = '';
  onPlayTrack: (track: TrackItem, list: TrackItem[]) => void = () => {};

  build() {
    Column({ space: 14 }) {
      Column({ space: 10 }) {
        Text('我的听歌报告')
          .fontSize(18)
          .fontWeight(FontWeight.Bold)
          .fontColor('#FFFFFF')
        Row({ space: 10 }) {
          Column({ space: 4 }) {
            Text(`${this.playerState.stats.totalPlays}`).fontSize(18).fontWeight(FontWeight.Bold).fontColor('#F2F3F6')
            Text('累计播放次').fontSize(11).fontColor('#8E9099')
          }.layoutWeight(1).padding(12).backgroundColor('#1A1B20').borderRadius(14)

          Column({ space: 4 }) {
            Text(`${Math.round(this.playerState.stats.totalSeconds / 60)}`).fontSize(18).fontWeight(FontWeight.Bold).fontColor('#F2F3F6')
            Text('收听分钟').fontSize(11).fontColor('#8E9099')
          }.layoutWeight(1).padding(12).backgroundColor('#1A1B20').borderRadius(14)

          Column({ space: 4 }) {
            Text(this.playerState.stats.topArtist).fontSize(15).fontWeight(FontWeight.Bold).fontColor('#F2F3F6').maxLines(1)
            Text('最常听歌手').fontSize(11).fontColor('#8E9099')
          }.layoutWeight(1).padding(12).backgroundColor('#1A1B20').borderRadius(14)
        }
      }
      .width('100%')
      .padding(16)
      .backgroundColor('#141418')
      .borderRadius(20)

      Row({ space: 10 }) {
        Button('推送跨端快照')
          .height(34).fontSize(12).backgroundColor('#F2F3F6').fontColor('#0E0F12')
          .onClick(async () => {
            const ok = await audioPlayerService.pushSync();
            this.syncTip = ok ? '已推送喜欢曲目至 Bridge' : '推送失败';
          })
        Button('拉取合并快照')
          .height(34).fontSize(12).backgroundColor('#1A1B20').fontColor('#F2F3F6')
          .onClick(async () => {
            const count = await audioPlayerService.pullSync();
            this.syncTip = `已从跨端快照合并 ${count} 首`;
          })
        if (this.syncTip.length > 0) {
          Text(this.syncTip).fontSize(11).fontColor('#8E9099').layoutWeight(1)
        }
      }
      .width('100%')

      Text(`我喜欢 (${this.playerState.favorites.length})`)
        .fontSize(16)
        .fontWeight(FontWeight.Bold)
        .fontColor('#FFFFFF')
        .width('100%')

      List({ space: 10 }) {
        ForEach(this.playerState.favorites, (track: TrackItem) => {
          ListItem() {
            TrackRowItem({
              track: track,
              onSelect: () => {
                this.onPlayTrack(track, this.playerState.favorites);
              }
            })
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
}
