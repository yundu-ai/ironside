// Domains 2 & 3: Permissions (@kit.AbilityKit abilityAccessCtrl) and Biometrics (@kit.UserAuthenticationKit).

import {
  abilityAccessCtrl,
  bundleManager,
  Permissions,
} from '@kit.AbilityKit';
import { notificationManager } from '@kit.NotificationKit';
import { userAuth } from '@kit.UserAuthenticationKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import {
  BiometricAvailability,
  BiometricAvailabilityData,
  StatusData,
} from './IronsideOsCapabilityTypes';

export class IronsideOsAccessControlHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handlePermissions(op: string, params: Record<string, Object>): string {
    const perm = this.runtime.getStr(params, 'permission');
    if (perm.length === 0) {
      return this.runtime.encodeError('invalid_input', 'missing permission');
    }
    if (op === 'check') {
      const res: StatusData = { status: this.checkPermissionStatus(perm) };
      return this.runtime.encodeOk(res);
    }
    if (op === 'request') {
      const current = this.checkPermissionStatus(perm);
      if (current === 'granted' || current === 'unsupported') {
        const res: StatusData = { status: current };
        return this.runtime.encodeOk(res);
      }
      const ohosPerm = this.mapToOhosPermission(perm);
      if (!ohosPerm) {
        const res: StatusData = { status: current };
        return this.runtime.encodeOk(res);
      }
      const ctx = this.runtime.abilityContext;
      if (!ctx) {
        return this.runtime.encodeError('unavailable', 'UIAbilityContext required to request permission');
      }
      try {
        const atManager = abilityAccessCtrl.createAtManager();
        atManager.requestPermissionsFromUser(ctx, [ohosPerm]).catch(() => {});
        const res: StatusData = { status: 'not_determined' };
        return this.runtime.encodeOk(res);
      } catch (err) {
        return this.runtime.encodeOhosException(err, 'abilityAccessCtrl request failed');
      }
    }
    return this.runtime.encodeError('unsupported', `unknown permissions op: ${op}`);
  }

  private checkPermissionStatus(perm: string): string {
    if (perm === 'files') {
      return 'granted';
    }
    if (perm === 'notifications') {
      try {
        return notificationManager.isNotificationEnabledSync() ? 'granted' : 'denied';
      } catch {
        return 'not_determined';
      }
    }
    if (perm === 'biometrics') {
      const avail = this.probeBiometricAvailability();
      return avail.available ? 'granted' : 'denied';
    }
    const ohosPerm = this.mapToOhosPermission(perm);
    if (!ohosPerm) {
      return 'unsupported';
    }
    try {
      const bundleInfo = bundleManager.getBundleInfoForSelfSync(
        bundleManager.BundleFlag.GET_BUNDLE_INFO_WITH_APPLICATION
      );
      const tokenId = bundleInfo.appInfo.accessTokenId;
      const atManager = abilityAccessCtrl.createAtManager();
      const grant = atManager.checkAccessTokenSync(tokenId, ohosPerm);
      return grant === abilityAccessCtrl.GrantStatus.PERMISSION_GRANTED ? 'granted' : 'denied';
    } catch {
      return 'not_determined';
    }
  }

  private mapToOhosPermission(perm: string): Permissions | null {
    switch (perm) {
      case 'camera':
        return 'ohos.permission.CAMERA';
      case 'microphone':
        return 'ohos.permission.MICROPHONE';
      case 'photos':
        return 'ohos.permission.READ_IMAGEVIDEO';
      case 'location_when_in_use':
        return 'ohos.permission.LOCATION';
      case 'location_always':
        return 'ohos.permission.LOCATION_IN_BACKGROUND';
      case 'contacts':
        return 'ohos.permission.READ_CONTACTS';
      case 'bluetooth':
        return 'ohos.permission.ACCESS_BLUETOOTH';
      default:
        return null;
    }
  }

  handleBiometrics(op: string, params: Record<string, Object>): string {
    if (op === 'availability') {
      const avail = this.probeBiometricAvailability();
      const res: BiometricAvailabilityData = {
        available: avail.available,
        enrolled: avail.enrolled,
        kind: avail.kind,
        fallback_available: avail.fallbackAvailable,
      };
      return this.runtime.encodeOk(res);
    }
    if (op === 'authenticate') {
      const reason = this.runtime.getStr(params, 'reason').trim();
      if (reason.length === 0) {
        return this.runtime.encodeError('invalid_input', 'biometric reason must not be empty');
      }
      const avail = this.probeBiometricAvailability();
      if (!avail.available && !avail.fallbackAvailable) {
        return this.runtime.encodeError('unavailable', 'no UserAuthenticationKit authenticator enrolled');
      }
      return this.runtime.encodeError(
        'unavailable',
        'HarmonyOS UserAuthInstance.start() is asynchronous; attach async callback bridge for interactive auth'
      );
    }
    return this.runtime.encodeError('unsupported', `unknown biometrics op: ${op}`);
  }

  private probeBiometricAvailability(): BiometricAvailability {
    const faceOk = this.isUserAuthTypeAvailable(userAuth.UserAuthType.FACE);
    const fingerOk = this.isUserAuthTypeAvailable(userAuth.UserAuthType.FINGERPRINT);
    const pinOk = this.isUserAuthTypeAvailable(userAuth.UserAuthType.PIN);
    const kind = faceOk && fingerOk
      ? 'multiple'
      : faceOk
        ? 'face'
        : fingerOk
          ? 'fingerprint'
          : 'none';
    const available = faceOk || fingerOk;
    return {
      available,
      enrolled: available,
      kind,
      fallbackAvailable: pinOk,
    };
  }

  private isUserAuthTypeAvailable(authType: userAuth.UserAuthType): boolean {
    try {
      userAuth.getAvailableStatus(authType, userAuth.AuthTrustLevel.ATL2);
      return true;
    } catch {
      return false;
    }
  }
}
