// 鸿蒙元服务桌面卡片扩展 Ability：响应卡片创建与播控消息交互。

import { FormExtensionAbility, formBindingData, formInfo } from '@kit.FormKit';
import { Want } from '@kit.AbilityKit';
import { audioPlayerService } from '../services/AudioPlayerService';

export default class EntryFormAbility extends FormExtensionAbility {
  public onAddForm(_want: Want): formBindingData.FormBindingData {
    const snap = audioPlayerService.getSnapshot();
    const data: Record<string, Object> = {
      'title': snap.currentTrack ? snap.currentTrack.title : 'Coda-Omni',
      'artist': snap.currentTrack ? snap.currentTrack.artist : '免安装原生音乐宿主',
      'isPlaying': snap.isPlaying
    };
    return formBindingData.createFormBindingData(data);
  }

  public onFormEvent(_formId: string, message: string): void {
    if (message.includes('toggle')) {
      audioPlayerService.togglePlay();
    } else if (message.includes('next')) {
      audioPlayerService.playNext(false);
    }
  }

  public onAcquireFormState(_want: Want): formInfo.FormState {
    return formInfo.FormState.READY;
  }
}
