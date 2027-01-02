// IronsideOsCapabilities.ets
// Real 8-domain native HarmonyOS NEXT OS capabilities executor & governed bridge (ADR-0035).

import { common } from '@kit.AbilityKit';
import { IronsideControlPlane } from './generated/IronsideControlPlane';
import { IronsideOsAccessControlHandler } from './IronsideOsAccessControl';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import {
  GovernedRequestEnvelope,
  IronsideOsCapabilityOutcome,
  IronsideOsErrorCode,
  NativeCapabilityEnvelope,
} from './IronsideOsCapabilityTypes';
import { IronsideOsClipboardHandler } from './IronsideOsClipboard';
import { IronsideOsDeepLinksHandler } from './IronsideOsDeepLinks';
import { IronsideOsDeviceStateHandler } from './IronsideOsDeviceState';
import { IronsideOsNotificationsHandler } from './IronsideOsNotifications';
import { IronsideOsSecureStorageHandler } from './IronsideOsSecureStorage';
import { IronsideOsSharePickerHandler } from './IronsideOsSharePicker';

export { IronsideOsCapabilityOutcome, IronsideOsErrorCode };

export class IronsideOsCapabilitiesBridge {
  private runtime: IronsideOsCapabilityRuntime;
  private secureStorage: IronsideOsSecureStorageHandler;
  private accessControl: IronsideOsAccessControlHandler;
  private notifications: IronsideOsNotificationsHandler;
  private sharePicker: IronsideOsSharePickerHandler;
  private deepLinks: IronsideOsDeepLinksHandler;
  private clipboard: IronsideOsClipboardHandler;
  private deviceState: IronsideOsDeviceStateHandler;

  constructor() {
    this.runtime = new IronsideOsCapabilityRuntime();
    this.secureStorage = new IronsideOsSecureStorageHandler(this.runtime);
    this.accessControl = new IronsideOsAccessControlHandler(this.runtime);
    this.notifications = new IronsideOsNotificationsHandler(this.runtime);
    this.sharePicker = new IronsideOsSharePickerHandler(this.runtime);
    this.deepLinks = new IronsideOsDeepLinksHandler(this.runtime);
    this.clipboard = new IronsideOsClipboardHandler(this.runtime);
    this.deviceState = new IronsideOsDeviceStateHandler(this.runtime);
  }

  attachContext(context: common.UIAbilityContext | null): void {
    this.runtime.attachContext(context);
  }

  setPushToken(token: string | null): void {
    this.runtime.setPushToken(token);
  }

  enqueueIncomingUri(rawUrl: string): void {
    this.runtime.enqueueIncomingUri(rawUrl);
  }

  dispatchGovernedAction(
    action: string,
    params: Record<string, Object>,
    actor: 'human' | 'agent' = 'human'
  ): IronsideOsCapabilityOutcome {
    const req: GovernedRequestEnvelope = {
      action,
      actor,
      params,
    };
    const requestJson = JSON.stringify(req);
    const rc = IronsideControlPlane.dispatchOsCapabilityJson(requestJson);
    const rawJson = IronsideControlPlane.takeOsCapabilityResultJson();
    return { rc, rawJson };
  }

  /**
   * Executes a canonical `CallbackOsCapabilityHost` JSON envelope
   * `{"domain":"...","op":"...","params":{...}}` against HarmonyOS NEXT standard Kit APIs.
   */
  executeNativeRequestJson(requestJson: string): string {
    let envelope: NativeCapabilityEnvelope;
    try {
      envelope = JSON.parse(requestJson) as NativeCapabilityEnvelope;
    } catch {
      return this.runtime.encodeError('invalid_input', 'malformed capability JSON envelope');
    }
    const domain = envelope.domain ?? '';
    const op = envelope.op ?? '';
    const params: Record<string, Object> = envelope.params ?? {};

    switch (domain) {
      case 'secure_storage':
        return this.secureStorage.handle(op, params);
      case 'permissions':
        return this.accessControl.handlePermissions(op, params);
      case 'biometrics':
        return this.accessControl.handleBiometrics(op, params);
      case 'notifications':
        return this.notifications.handle(op, params);
      case 'share_picker':
        return this.sharePicker.handle(op, params);
      case 'deep_links':
        return this.deepLinks.handle(op, params);
      case 'clipboard':
        return this.clipboard.handle(op, params);
      case 'device_state':
        return this.deviceState.handle(op);
      default:
        return this.runtime.encodeError('unsupported', `unknown domain: ${domain}`);
    }
  }

  /**
   * Maps HarmonyOS `abilityAccessCtrl` / HUKS / AssetStoreKit / UserAuthenticationKit error codes
   * into canonical cross-platform error tokens so failures never crash the ArkUI shell.
   */
  static normalizeOhosError(code: number): IronsideOsErrorCode {
    return IronsideOsCapabilityRuntime.normalizeOhosError(code);
  }
}
