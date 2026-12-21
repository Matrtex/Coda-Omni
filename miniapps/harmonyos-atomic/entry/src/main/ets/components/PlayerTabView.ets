// 鸿蒙元服务沉浸播放标签组件：封面头部、歌词/队列/评论三态面板、进度条与睡眠定时播控。

import {
  CommentBrief,
  LyricLine,
  TrackItem,
  formatDuration,
  formatQualityLabel
} from '../models/MusicModels';
import { PlayerSnapshot, audioPlayerService } from '../services/AudioPlayerService';

@Component
export struct PlayerTabView {
  @Link playerState: PlayerSnapshot;
  @State playerSubTab: number = 0;

  private readonly sleepPresets: number[] = [0, 15, 30, 60];

  build() {
    Column({ space: 12 }) {
      if (this.playerState.currentTrack === null) {
        Text('暂无正在播放的曲目，请从“推荐”或“搜索”点播。')
          .fontSize(14)
          .fontColor('#9AA3B8')
          .margin({ top: 120 })
      } else {
        Row({ space: 10 }) {
          if (this.playerState.currentTrack.coverUrl.length > 0) {
            Image(this.playerState.currentTrack.coverUrl)
              .width(52)
              .height(52)
              .borderRadius(12)
              .objectFit(ImageFit.Cover)
          }
          Column({ space: 4 }) {
            Text(this.playerState.currentTrack.title)
              .fontSize(19)
              .fontWeight(FontWeight.Bold)
              .fontColor('#FFFFFF')
              .maxLines(1)
            Text(`${this.playerState.currentTrack.artist} · ${formatQualityLabel(this.playerState.currentTrack.quality)}`)
              .fontSize(12)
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
          Button('歌词')
            .height(28)
            .fontSize(11)
            .backgroundColor(this.playerSubTab === 0 ? '#FA2D48' : '#22273A')
            .onClick(() => { this.playerSubTab = 0; })
          Button(`队列 (${this.playerState.queue.length})`)
            .height(28)
            .fontSize(11)
            .backgroundColor(this.playerSubTab === 1 ? '#FA2D48' : '#22273A')
            .onClick(() => { this.playerSubTab = 1; })
          Button(`评论 (${this.playerState.comments.length})`)
            .height(28)
            .fontSize(11)
            .backgroundColor(this.playerSubTab === 2 ? '#FA2D48' : '#22273A')
            .onClick(() => { this.playerSubTab = 2; })
          Blank()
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

        if (this.playerSubTab === 1) {
          List({ space: 8 }) {
            ForEach(this.playerState.queue, (item: TrackItem, idx: number) => {
              ListItem() {
                Row() {
                  Text(`${idx + 1}. ${item.title}`)
                    .fontSize(14)
                    .fontColor(idx === this.playerState.currentIndex ? '#FA2D48' : '#FFFFFF')
                    .layoutWeight(1)
                    .maxLines(1)
                  Text(item.artist).fontSize(12).fontColor('#9AA3B8')
                }
                .padding(10)
                .backgroundColor('#1B2032')
                .borderRadius(10)
                .onClick(() => audioPlayerService.playTrack(item, this.playerState.queue))
              }
            }, (item: TrackItem) => item.id)
          }
          .layoutWeight(1).width('100%').padding(12).backgroundColor('#131724').borderRadius(18)
        } else if (this.playerSubTab === 2) {
          List({ space: 8 }) {
            ForEach(this.playerState.comments, (cmt: CommentBrief) => {
              ListItem() {
                Column({ space: 4 }) {
                  Row() {
                    Text(cmt.nickname).fontSize(12).fontColor('#AAB3C7').layoutWeight(1)
                    Text(`♥ ${cmt.likedCount}`).fontSize(11).fontColor('#7E879E')
                  }
                  Text(cmt.content).fontSize(13).fontColor('#FFFFFF')
                }
                .width('100%').padding(10).backgroundColor('#1B2032').borderRadius(10)
              }
            }, (cmt: CommentBrief) => cmt.id)
          }
          .layoutWeight(1).width('100%').padding(12).backgroundColor('#131724').borderRadius(18)
        } else {
          List({ space: 10 }) {
            ForEach(this.playerState.lyrics, (line: LyricLine, idx: number) => {
              ListItem() {
                Column({ space: 2 }) {
                  Text(line.text)
                    .width('100%')
                    .textAlign(TextAlign.Center)
                    .fontSize(idx === this.playerState.activeLyricIndex ? 17 : 14)
                    .fontWeight(idx === this.playerState.activeLyricIndex ? FontWeight.Bold : FontWeight.Normal)
                    .fontColor(idx === this.playerState.activeLyricIndex ? '#FFFFFF' : '#7E879E')
                  if (line.translation.length > 0) {
                    Text(line.translation)
                      .width('100%')
                      .textAlign(TextAlign.Center)
                      .fontSize(12)
                      .fontColor('#9AA3B8')
                  }
                }
              }
            }, (line: LyricLine) => `${line.time}-${line.text}`)
          }
          .layoutWeight(1).width('100%').padding(14).backgroundColor('#131724').borderRadius(18)
        }

        Column({ space: 4 }) {
          Slider({
            value: this.playerState.currentTimeSec,
            min: 0,
            max: this.playerState.durationSec > 0 ? this.playerState.durationSec : 100
          })
            .selectedColor('#FA2D48')
            .trackColor('#2C3349')
            .onChange((val: number, mode: SliderChangeMode) => {
              if (mode === SliderChangeMode.End) audioPlayerService.seekTo(val);
            })

          Row() {
            Text(formatDuration(this.playerState.currentTimeSec)).fontSize(11).fontColor('#9AA3B8')
            Blank()
            Text(formatDuration(this.playerState.durationSec)).fontSize(11).fontColor('#9AA3B8')
          }
          .width('100%')
        }

        Row({ space: 8 }) {
          Button(this.playerState.playMode)
            .height(34)
            .fontSize(11)
            .backgroundColor('#202537')
            .onClick(() => audioPlayerService.cyclePlayMode())
          Button('上一首')
            .height(38)
            .backgroundColor('#23293D')
            .onClick(() => audioPlayerService.playPrev())
          Button(this.playerState.isPlaying ? '暂停' : '播放')
            .height(44)
            .backgroundColor('#FA2D48')
            .fontColor('#FFFFFF')
            .onClick(() => audioPlayerService.togglePlay())
          Button('下一首')
            .height(38)
            .backgroundColor('#23293D')
            .onClick(() => audioPlayerService.playNext(false))
          Button(this.playerState.sleepMinutesLeft > 0 ? `${this.playerState.sleepMinutesLeft}m` : '定时')
            .height(34)
            .fontSize(11)
            .backgroundColor('#202537')
            .onClick(() => {
              const idx = this.sleepPresets.indexOf(this.playerState.sleepMinutesLeft);
              audioPlayerService.setSleepTimer(this.sleepPresets[(idx + 1) % this.sleepPresets.length]);
            })
        }
        .justifyContent(FlexAlign.Center)
        .width('100%')
      }
    }
    .width('100%')
    .height('100%')
    .padding(16)
  }
}
