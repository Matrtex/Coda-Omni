// 鸿蒙元服务 2x4 桌面原生播控卡片：展示当前曲目并支持一键播放与切歌。

const localStorage = new LocalStorage();

@Entry(localStorage)
@Component
struct CodaOmniCard {
  @LocalStorageProp('title') trackTitle: string = 'Coda-Omni';
  @LocalStorageProp('artist') trackArtist: string = '全平台原生音乐宿主';
  @LocalStorageProp('isPlaying') isPlaying: boolean = false;

  build() {
    Row() {
      Column({ space: 6 }) {
        Text('CODA-OMNI')
          .fontSize(10)
          .fontWeight(FontWeight.Bold)
          .fontColor('#F2F3F6')
        Text(this.trackTitle)
          .fontSize(16)
          .fontWeight(FontWeight.Bold)
          .fontColor('#FFFFFF')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(this.trackArtist)
          .fontSize(12)
          .fontColor('#9AA3B8')
          .maxLines(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
      }
      .layoutWeight(1)
      .alignItems(HorizontalAlign.Start)
      .onClick(() => {
        postCardAction(this, {
          action: 'router',
          abilityName: 'EntryAbility',
          params: { target: 'player' }
        });
      })

      Row({ space: 8 }) {
        Button(this.isPlaying ? '暂停' : '播放')
          .height(34)
          .fontSize(12)
          .backgroundColor('#F2F3F6')
          .fontColor('#0E0F12')
          .borderRadius(17)
          .onClick(() => {
            postCardAction(this, {
              action: 'message',
              params: { command: 'toggle' }
            });
          })

        Button('下一首')
          .height(34)
          .fontSize(12)
          .backgroundColor('#1A1B20')
          .fontColor('#F2F3F6')
          .borderRadius(17)
          .onClick(() => {
            postCardAction(this, {
              action: 'message',
              params: { command: 'next' }
            });
          })
      }
    }
    .width('100%')
    .height('100%')
    .padding(16)
    .backgroundColor('#0B0B0D')
    .borderRadius(20)
  }
}
