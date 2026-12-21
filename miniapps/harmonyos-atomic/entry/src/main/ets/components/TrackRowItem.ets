// 鸿蒙元服务共享曲目行组件：展示封面缩略图、标题、艺人专辑与音质标签。

import { TrackItem, formatQualityLabel } from '../models/MusicModels';

@Component
export struct TrackRowItem {
  @Prop track: TrackItem = {
    id: '',
    title: '',
    artist: '',
    album: '',
    coverUrl: '',
    duration: 0,
    quality: 'high',
    pluginId: '',
    sourceName: ''
  };
  onSelect: () => void = () => {};

  build() {
    Row({ space: 12 }) {
      if (this.track.coverUrl.length > 0) {
        Image(this.track.coverUrl)
          .width(46)
          .height(46)
          .borderRadius(10)
          .objectFit(ImageFit.Cover)
      } else {
        Column() {
          Text('♪').fontSize(18).fontColor('#8E96A8')
        }
        .width(46)
        .height(46)
        .borderRadius(10)
        .backgroundColor('#1E1F25')
        .justifyContent(FlexAlign.Center)
      }

      Column({ space: 4 }) {
        Text(this.track.title)
          .fontSize(15)
          .fontWeight(FontWeight.Medium)
          .fontColor('#FFFFFF')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(`${this.track.artist} · ${this.track.album || '单曲'}`)
          .fontSize(12)
          .fontColor('#9AA3B8')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)

      Text(formatQualityLabel(this.track.quality))
        .fontSize(11)
        .fontColor('#FF7C93')
        .padding({ left: 8, right: 8, top: 4, bottom: 4 })
        .backgroundColor('#361A26')
        .borderRadius(8)
    }
    .width('100%')
    .padding(12)
    .backgroundColor('#17181D')
    .borderRadius(14)
    .onClick(() => {
      this.onSelect();
    })
  }
}
