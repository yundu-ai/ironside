// Domain 4: Notifications (@kit.NotificationKit).

import { notificationManager } from '@kit.NotificationKit';
import { IronsideOsCapabilityRuntime } from './IronsideOsCapabilityRuntime';
import {
  NotificationAuthData,
  NotificationCancelData,
  NotificationPostData,
  PushTokenData,
} from './IronsideOsCapabilityTypes';

export class IronsideOsNotificationsHandler {
  private runtime: IronsideOsCapabilityRuntime;

  constructor(runtime: IronsideOsCapabilityRuntime) {
    this.runtime = runtime;
  }

  handle(op: string, params: Record<string, Object>): string {
    try {
      if (op === 'authorize') {
        const enabled = notificationManager.isNotificationEnabledSync();
        const ctx = this.runtime.abilityContext;
        if (!enabled && ctx) {
          notificationManager.requestEnableNotification(ctx).catch(() => {});
        }
        const res: NotificationAuthData = {
          granted: enabled,
          status: enabled ? 'granted' : 'not_determined',
        };
        return this.runtime.encodeOk(res);
      }
      if (op === 'post') {
        const title = this.runtime.getStr(params, 'title');
        const body = this.runtime.getStr(params, 'body');
        if (title.trim().length === 0 && body.trim().length === 0) {
          return this.runtime.encodeError('invalid_input', 'empty notification payload');
        }
        const idStr = this.runtime.getStr(params, 'id') || `ironside-${Date.now()}`;
        const numericId = this.runtime.hashNotificationId(idStr);
        const req: notificationManager.NotificationRequest = {
          id: numericId,
          content: {
            notificationContentType: notificationManager.ContentType.NOTIFICATION_CONTENT_BASIC_TEXT,
            normal: {
              title,
              text: body,
              additionalText: this.runtime.getStr(params, 'subtitle'),
            },
          },
        };
        notificationManager.publish(req).catch(() => {});
        const res: NotificationPostData = { id: idStr, delivered: true };
        return this.runtime.encodeOk(res);
      }
      if (op === 'cancel') {
        const idStr = this.runtime.getStr(params, 'id').trim();
        if (idStr.length === 0) {
          return this.runtime.encodeError('invalid_input', 'missing notification id');
        }
        notificationManager.cancel(this.runtime.hashNotificationId(idStr)).catch(() => {});
        const res: NotificationCancelData = { cancelled: true };
        return this.runtime.encodeOk(res);
      }
      if (op === 'request_push_token') {
        if (this.runtime.pushToken) {
          const res: PushTokenData = { token: this.runtime.pushToken, provider: 'hms_push' };
          return this.runtime.encodeOk(res);
        }
        return this.runtime.encodeError('unavailable', 'HarmonyOS PushKit token not registered');
      }
      return this.runtime.encodeError('unsupported', `unknown notifications op: ${op}`);
    } catch (err) {
      return this.runtime.encodeOhosException(err, 'NotificationKit operation failed');
    }
  }
}
