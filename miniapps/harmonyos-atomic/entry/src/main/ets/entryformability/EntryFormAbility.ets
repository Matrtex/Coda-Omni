// 鸿蒙元服务桌面卡片扩展 Ability：持久化追踪卡片 ID 并在状态变更时调用 formProvider 实时更新桌面卡片。

import { FormExtensionAbility, formBindingData, formInfo, formProvider } from '@kit.FormKit';
import { Want } from '@kit.AbilityKit';
import { audioPlayerService } from '../services/AudioPlayerService';

export default class EntryFormAbility extends FormExtensionAbility {
  private activeFormIds: Set<string> = new Set();

  private pushCardUpdate(title: string, artist: string, isPlaying: boolean): void {
    const data: Record<string, Object> = {
      'title': title,
      'artist': artist,
      'isPlaying': isPlaying
    };
    const binding = formBindingData.createFormBindingData(data);
    this.activeFormIds.forEach((formId: string) => {
      formProvider.updateForm(formId, binding).catch(() => {});
    });
  }

  public onAddForm(want: Want): formBindingData.FormBindingData {
    const formId = want.parameters?.['ohos.extra.param.key.form_identity'] as string | undefined;
    if (formId) {
      this.activeFormIds.add(formId);
    }
    audioPlayerService.registerCardHook((title: string, artist: string, isPlaying: boolean) => {
      this.pushCardUpdate(title, artist, isPlaying);
    });

    const snap = audioPlayerService.getSnapshot();
    const data: Record<string, Object> = {
      'title': snap.currentTrack ? snap.currentTrack.title : 'Coda-Omni',
      'artist': snap.currentTrack ? snap.currentTrack.artist : '免安装原生音乐宿主',
      'isPlaying': snap.isPlaying
    };
    return formBindingData.createFormBindingData(data);
  }

  public onRemoveForm(formId: string): void {
    this.activeFormIds.delete(formId);
  }

  public onFormEvent(formId: string, message: string): void {
    this.activeFormIds.add(formId);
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
