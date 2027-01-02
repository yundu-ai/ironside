// Domain 5: Share & Picker (@kit.AbilityKit Want).

import { Want } from '@kit.AbilityKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import { CompletedData } from './IronsideOsCapabilityTypes';

export class IronsideOsSharePickerHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handle(op: string, params: Record<string, Object>): string {
    if (op === 'share' || op === 'share_text' || op === 'share_url') {
      const text = this.runtime.getStr(params, 'text');
      const url = this.runtime.getStr(params, 'url');
      const title = this.runtime.getStr(params, 'title');
      const combined = [text, url].filter((s: string) => s.length > 0).join('\n');
      if (combined.length === 0) {
        return this.runtime.encodeError('invalid_input', 'empty share payload');
      }
      const ctx = this.runtime.abilityContext;
      if (!ctx) {
        return this.runtime.encodeError('unavailable', 'UIAbilityContext required for system share');
      }
      try {
        const want: Want = {
          action: 'ohos.want.action.sendData',
          type: 'text/plain',
          parameters: {
            'ability.params.stream': combined,
            title,
          },
        };
        ctx.startAbility(want).catch(() => {});
        const res: CompletedData = { completed: true };
        return this.runtime.encodeOk(res);
      } catch (err) {
        return this.runtime.encodeOhosException(err, 'share Want dispatch failed');
      }
    }
    if (op === 'pick_files' || op === 'pick_media' || op === 'save_file') {
      return this.runtime.encodeError(
        'unavailable',
        'HarmonyOS DocumentViewPicker / PhotoViewPicker requires async UIAbility picker bridge'
      );
    }
    return this.runtime.encodeError('unsupported', `unknown share_picker op: ${op}`);
  }
}
