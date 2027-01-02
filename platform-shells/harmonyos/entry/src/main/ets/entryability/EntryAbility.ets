// EntryAbility.ets
// Pure-native HarmonyOS UIAbility entry hosting Ironside's ArkUI node/surface page (zero ArkWeb).

import { AbilityConstant, Configuration, UIAbility, Want } from '@kit.AbilityKit';
import { hilog } from '@kit.PerformanceAnalysisKit';
import { window } from '@kit.ArkUI';

const DOMAIN = 0x0000;
const TAG = 'IronsideEntryAbility';

export default class EntryAbility extends UIAbility {
  onCreate(want: Want, _launchParam: AbilityConstant.LaunchParam): void {
    hilog.info(DOMAIN, TAG, 'EntryAbility onCreate uri=%{public}s', want.uri ?? '');
    if (want.uri && want.uri.length > 0) {
      AppStorage.setOrCreate<string>('ironside_pending_deep_link', want.uri);
    }
    const colorMode = this.context.config?.colorMode;
    if (colorMode !== undefined) {
      AppStorage.setOrCreate<number>('ironside_system_color_mode', colorMode);
    }
  }

  onNewWant(want: Want, _launchParam: AbilityConstant.LaunchParam): void {
    if (want.uri && want.uri.length > 0) {
      hilog.info(DOMAIN, TAG, 'EntryAbility onNewWant uri=%{public}s', want.uri);
      AppStorage.setOrCreate<string>('ironside_pending_deep_link', want.uri);
    }
  }

  onConfigurationUpdate(newConfig: Configuration): void {
    if (newConfig.colorMode !== undefined) {
      AppStorage.setOrCreate<number>('ironside_system_color_mode', newConfig.colorMode);
    }
  }

  onWindowStageCreate(windowStage: window.WindowStage): void {
    hilog.info(DOMAIN, TAG, 'EntryAbility onWindowStageCreate');
    windowStage.getMainWindow().then((mainWin: window.Window) => {
      mainWin.setWindowLayoutFullScreen(true).catch(() => {});
      try {
        const sysArea = mainWin.getWindowAvoidArea(window.AvoidAreaType.TYPE_SYSTEM);
        const navArea = mainWin.getWindowAvoidArea(window.AvoidAreaType.TYPE_NAVIGATION_INDICATOR);
        AppStorage.setOrCreate<number>('ironside_safe_top_px', sysArea.topRect.height);
        AppStorage.setOrCreate<number>('ironside_safe_bottom_px', navArea.bottomRect.height);
      } catch {
        // Fallback to zero safe area when window avoid API is unavailable.
      }
    }).catch(() => {});

    windowStage.loadContent('pages/Index', (err) => {
      if (err.code) {
        hilog.error(DOMAIN, TAG, 'Failed to load pages/Index: %{public}s', JSON.stringify(err));
      }
    });
  }

  onForeground(): void {
    AppStorage.setOrCreate<boolean>('ironside_app_foreground', true);
  }

  onBackground(): void {
    AppStorage.setOrCreate<boolean>('ironside_app_foreground', false);
  }
}
