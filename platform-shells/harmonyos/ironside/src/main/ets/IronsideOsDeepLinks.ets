// Domain 6: DeepLink (@kit.AbilityKit Want + pending queue).

import { Want } from '@kit.AbilityKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import {
  DeepLinksData,
  OpenedData,
} from './IronsideOsCapabilityTypes';

export class IronsideOsDeepLinksHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handle(op: string, params: Record<string, Object>): string {
    if (op === 'consume_pending') {
      const links = this.runtime.pendingDeepLinks.slice();
      this.runtime.pendingDeepLinks = [];
      const res: DeepLinksData = { links };
      return this.runtime.encodeOk(res);
    }
    if (op === 'open_url') {
      const raw = this.runtime.getStr(params, 'url').trim();
      if (raw.length === 0 || !raw.includes(':')) {
        return this.runtime.encodeError('invalid_input', 'invalid url');
      }
      const scheme = raw.slice(0, raw.indexOf(':')).toLowerCase();
      if (scheme === 'javascript' || scheme === 'file' || scheme === 'data' || scheme === 'vbscript') {
        return this.runtime.encodeError('denied', `blocked unsafe scheme: ${scheme}`);
      }
      const ctx = this.runtime.abilityContext;
      if (!ctx) {
        return this.runtime.encodeError('unavailable', 'UIAbilityContext required to open external URL');
      }
      try {
        const want: Want = {
          action: 'ohos.want.action.viewData',
          uri: raw,
        };
        ctx.startAbility(want).catch(() => {});
        const res: OpenedData = { opened: true };
        return this.runtime.encodeOk(res);
      } catch (err) {
        return this.runtime.encodeOhosException(err, 'open_url Want failed');
      }
    }
    if (op === 'register_scheme') {
      return this.runtime.encodeError(
        'unsupported',
        'URL schemes must be declared statically in HarmonyOS module.json5 skills'
      );
    }
    return this.runtime.encodeError('unsupported', `unknown deep_links op: ${op}`);
  }
}
