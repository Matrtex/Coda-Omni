// 鸿蒙元服务主 UIAbility：配置深色沉浸式窗口并加载原生首页。

import { UIAbility } from '@kit.AbilityKit';
import { window } from '@kit.ArkUI';

export default class EntryAbility extends UIAbility {
  public onWindowStageCreate(windowStage: window.WindowStage): void {
    windowStage.loadContent('pages/Index', () => {
      const mainWin = windowStage.getMainWindowSync();
      mainWin.setWindowBackgroundColor('#0B0D14');
    });
  }
}
