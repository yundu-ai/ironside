// IronsideDeviceSelfTest.ets
// Debug-only on-device 6-stage verification harness for physical HarmonyOS devices.
// Lives strictly under `entry/src/debug/ets/` so Release HAP builds contain zero test code.

import { hilog } from '@kit.PerformanceAnalysisKit';

const DOMAIN = 0x0000;
const TAG = 'IRONSIDE_SELFTEST';

export interface HarmonySelfTestHooks {
  getAppState: () => number;
  renderFrame: () => void;
  selectTab: (tabValue: string) => void;
  getNativeControlCount: () => number;
  dispatchImePreeditAndCommit: (preedit: string, committed: string) => boolean;
  exportA11yNodeCount: () => number;
  executeOsCapabilityJson: (requestJson: string) => string;
  simulateBackgroundAndResume: (onDone: (bgState: number, fgState: number) => void) => void;
}

export function runHarmonyDeviceSelfTest(hooks: HarmonySelfTestHooks): void {
  hilog.info(DOMAIN, TAG, 'Starting 6-stage physical HarmonyOS E2E self-test...');
  let passed = 0;
  let failed = 0;

  const check = (name: string, cond: boolean, detail: string): void => {
    if (cond) {
      passed += 1;
    } else {
      failed += 1;
    }
    const level = cond ? 'PASS' : 'FAIL';
    hilog.info(DOMAIN, TAG, '[%{public}s] %{public}s: %{public}s', level, name, detail);
  };

  // Stage 1: Native XComponent Vulkan/GLES surface active
  hooks.renderFrame();
  const state1 = hooks.getAppState();
  check('stage1_xcomponent_surface', state1 === 2, `app_state=${state1}`);

  // Stage 2: Native tab switch + .native() ArkUI control mount
  hooks.selectTab('tab:sheet');
  setTimeout(() => {
    hooks.renderFrame();
    const nativeCount = hooks.getNativeControlCount();
    check('stage2_native_controls_mount', nativeCount > 0, `native_controls=${nativeCount}`);

    // Stage 3: Chinese IME preedit + commit round-trip
    const imeOk = hooks.dispatchImePreeditAndCommit('tiebi', '铁壁鸿蒙测试');
    check('stage3_chinese_ime', imeOk, `ime_roundtrip=${imeOk}`);

    // Stage 4: Accessibility semantic tree export
    const a11yCount = hooks.exportA11yNodeCount();
    check('stage4_a11y_tree', a11yCount > 5, `a11y_nodes=${a11yCount}`);

    // Stage 5: Real HarmonyOS native OS capability (device_state)
    const devResp = hooks.executeOsCapabilityJson(
      '{"domain":"device_state","op":"sample","params":{}}'
    );
    const osOk = devResp.indexOf('"ok":true') >= 0;
    check('stage5_native_os_capabilities', osOk, `device_state=${devResp.slice(0, 80)}`);

    // Stage 6: Background 3s -> Foreground surface resume
    hooks.selectTab('tab:today');
    hooks.renderFrame();
    hooks.simulateBackgroundAndResume((bgState: number, fgState: number) => {
      check(
        'stage6_background_3s_foreground_resume',
        bgState !== 2 && fgState === 2,
        `bg_state=${bgState} resumed_state=${fgState}`
      );
      hilog.info(DOMAIN, TAG, 'SUMMARY passed=%{public}d failed=%{public}d', passed, failed);
    });
  }, 500);
}
