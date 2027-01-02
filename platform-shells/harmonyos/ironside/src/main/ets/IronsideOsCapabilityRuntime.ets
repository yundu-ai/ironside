// Shared state, parameter helpers, and canonical result encoding for OS capability handlers.

import { util } from '@kit.ArkTS';
import { common } from '@kit.AbilityKit';
import {
  DeepLinkEntry,
  ErrEnvelope,
  IronsideOsErrorCode,
  OkEnvelope,
  OhosBusinessError,
} from './IronsideOsCapabilityTypes';

export class IronsideOsCapabilityRuntime {
  abilityContext: common.UIAbilityContext | null = null;
  pushToken: string | null = null;
  pendingDeepLinks: DeepLinkEntry[] = [];
  readonly base64: util.Base64Helper = new util.Base64Helper();
  readonly textEncoder: util.TextEncoder = new util.TextEncoder();

  attachContext(context: common.UIAbilityContext | null): void {
    this.abilityContext = context;
  }

  setPushToken(token: string | null): void {
    this.pushToken = token && token.trim().length > 0 ? token.trim() : null;
  }

  enqueueIncomingUri(rawUrl: string): void {
    const trimmed = rawUrl.trim();
    if (trimmed.length === 0) {
      return;
    }
    const colonIdx = trimmed.indexOf(':');
    const scheme = colonIdx > 0 ? trimmed.slice(0, colonIdx).toLowerCase() : '';
    this.pendingDeepLinks.push({
      url: trimmed,
      scheme,
      is_universal: scheme === 'https' || scheme === 'http',
    });
  }

  isValidIdentifier(value: string): boolean {
    if (value.length === 0) {
      return false;
    }
    for (let i = 0; i < value.length; i++) {
      if (value.charCodeAt(i) < 0x20) {
        return false;
      }
    }
    return true;
  }

  getStr(obj: Record<string, Object>, key: string): string {
    const val = obj[key];
    return typeof val === 'string' ? val : '';
  }

  hashNotificationId(id: string): number {
    let h = 2166136261;
    for (let i = 0; i < id.length; i++) {
      h ^= id.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return Math.abs(h % 1000000) + 1;
  }

  encodeOk(data: Object): string {
    const env: OkEnvelope = { ok: true, data };
    return JSON.stringify(env);
  }

  encodeError(code: IronsideOsErrorCode, detail: string): string {
    const env: ErrEnvelope = { ok: false, code, error: detail };
    return JSON.stringify(env);
  }

  encodeOhosException(err: Object, fallback: string): string {
    const biz = err as OhosBusinessError;
    const code = typeof biz?.code === 'number'
      ? IronsideOsCapabilityRuntime.normalizeOhosError(biz.code)
      : 'internal';
    const msg = typeof biz?.message === 'string' && biz.message.length > 0 ? biz.message : fallback;
    return this.encodeError(code, msg);
  }

  /**
   * Maps HarmonyOS `abilityAccessCtrl` / HUKS / AssetStoreKit / UserAuthenticationKit error codes
   * into canonical cross-platform error tokens so failures never crash the ArkUI shell.
   */
  static normalizeOhosError(code: number): IronsideOsErrorCode {
    switch (code) {
      case 201:
      case 12100001:
      case 12500001:
      case 1600004:
      case 24000003:
        return 'denied';
      case 202:
      case 12100006:
      case 12500009:
        return 'restricted';
      case 12500003:
        return 'cancelled';
      case 12500005:
      case 12500010:
      case 24000005:
        return 'unavailable';
      case 801:
        return 'unsupported';
      case 401:
        return 'invalid_input';
      default:
        return 'internal';
    }
  }
}
