// 鸿蒙元服务聚合搜索标签组件：关键词检索输入与跨平台歌曲结果列表。

import { TrackItem } from '../models/MusicModels';
import { TrackRowItem } from './TrackRowItem';

@Component
export struct SearchTabView {
  @Link searchKeyword: string;
  @Link searchResults: TrackItem[];
  onSearch: () => void = () => {};
  onPlayTrack: (track: TrackItem, list: TrackItem[]) => void = () => {};

  build() {
    Column({ space: 14 }) {
      Row({ space: 8 }) {
        TextInput({ text: this.searchKeyword, placeholder: '搜索曲目、歌手或专辑' })
          .layoutWeight(1)
          .height(42)
          .fontColor('#F2F3F6')
          .backgroundColor('#141418')
          .borderRadius(21)
          .onChange((val: string) => {
            this.searchKeyword = val;
          })

        Button('搜索')
          .height(42)
          .backgroundColor('#F2F3F6')
          .fontColor('#0E0F12')
          .borderRadius(21)
          .onClick(() => {
            this.onSearch();
          })
      }

      List({ space: 10 }) {
        ForEach(this.searchResults, (track: TrackItem) => {
          ListItem() {
            TrackRowItem({
              track: track,
              onSelect: () => {
                this.onPlayTrack(track, this.searchResults);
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
