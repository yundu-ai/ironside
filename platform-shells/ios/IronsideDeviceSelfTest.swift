#if DEBUG
import Foundation
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

/// Debug-only on-device end-to-end verification harness triggered when
/// `IRONSIDE_IOS_SELFTEST=1` is passed via `xcrun devicectl device process launch`.
/// Completely stripped from Release builds (`#if DEBUG`).
final class IronsideDeviceSelfTest {
    struct Hooks {
        let appHandle: () -> OpaquePointer?
        let renderFrameAndSync: () -> Void
        let selectTab: (String) -> Void
        let hasVisibleNativeControls: () -> Bool
        let textInputBridge: () -> IronsideTextInputBridge
        let enterBackground: () -> Void
        let enterForeground: () -> Void
        let becomeActive: () -> Void
        let executeOsCapability: (String) -> String
        let safeAreaTop: () -> CGFloat
    }

    private let hooks: Hooks
    private var started = false

    init(hooks: Hooks) {
        self.hooks = hooks
    }

    func runIfRequested() {
        guard !started,
              ProcessInfo.processInfo.environment["IRONSIDE_IOS_SELFTEST"] == "1"
        else { return }
        started = true
        NSLog("[IRONSIDE_SELFTEST] Starting 6-stage physical iPhone E2E self-test...")
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6) { [weak self] in
            self?.runStage1To4()
        }
    }

    private func report(_ name: String, _ ok: Bool, _ detail: String) {
        let tag = ok ? "PASS" : "FAIL"
        NSLog("[IRONSIDE_SELFTEST] [\(tag)] \(name): \(detail)")
    }

    private func runStage1To4() {
        var passed = 0
        var failed = 0
        func check(_ name: String, _ cond: Bool, _ detail: String) {
            if cond { passed += 1 } else { failed += 1 }
            report(name, cond, detail)
        }

        // 1. First-frame Metal GPU surface + Dynamic Island safe area
        guard let handle = hooks.appHandle() else {
            check("stage1_metal_surface", false, "appHandle is nil")
            return
        }
        hooks.renderFrameAndSync()
        let state1 = ironside_app_state(handle)
        let topInset = hooks.safeAreaTop()
        check(
            "stage1_metal_surface",
            state1 == 2 && topInset > 0,
            "app_state=\(state1) safe_area_top=\(topInset)"
        )

        // 2. Native tab switch to sheet + let real 120Hz ProMotion CADisplayLink finish spring
        hooks.selectTab("tab:sheet")
        hooks.renderFrameAndSync()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
            guard let self else { return }
            self.hooks.renderFrameAndSync()
            let rawNative = IronsideControlPlane.exportNativeControlsJson(handle) ?? "nil"
            let nativeMounted = self.hooks.hasVisibleNativeControls()
            check(
                "stage2_native_controls_mount",
                nativeMounted,
                "sheet native controls visible=\(nativeMounted) json_len=\(rawNative.count)"
            )
            self.runStage3To6(handle: handle, passed: passed, failed: failed)
        }
    }

    private func runStage3To6(handle: OpaquePointer, passed initialPassed: Int, failed initialFailed: Int) {
        var passed = initialPassed
        var failed = initialFailed
        func check(_ name: String, _ cond: Bool, _ detail: String) {
            if cond { passed += 1 } else { failed += 1 }
            report(name, cond, detail)
        }

        // 3. Chinese Pinyin IME preedit cursor mapping + candidate commit + edit menu actions
        let ime = hooks.textInputBridge()
        ime.setMarkedText("tiebi", selectedRange: NSRange(location: 3, length: 0))
        let hasMarked = ime.markedTextRange != nil
        ime.insertText("铁壁测试")
        let clearedAfterCommit = ime.markedTextRange == nil
        ime.setMarkedText("ceshi", selectedRange: NSRange(location: 5, length: 0))
        ime.cancelMarkedTextForBackground()
        let clearedForBg = ime.markedTextRange == nil
        ime.selectAll(nil)
        hooks.renderFrameAndSync()
        check(
            "stage3_chinese_pinyin_ime",
            hasMarked && clearedAfterCommit && clearedForBg,
            "marked=\(hasMarked) commit_cleared=\(clearedAfterCommit) bg_cleared=\(clearedForBg)"
        )

        // 4. VoiceOver Accessibility snapshot export + node count + semantic key check
        _ = ironside_app_set_screen_reader_active(handle, 1)
        hooks.renderFrameAndSync()
        var a11yNodeCount = 0
        var hasSemanticKeys = false
        if let rawPtr = ironside_app_export_a11y_snapshot_json(handle) {
            defer { ironside_string_free(rawPtr) }
            let jsonStr = String(cString: rawPtr)
            if let data = jsonStr.data(using: .utf8),
               let snap = try? JSONDecoder().decode(A11ySnapshotDto.self, from: data)
            {
                a11yNodeCount = snap.nodes.count
                hasSemanticKeys = snap.nodes.contains(where: { !($0.semanticKey?.isEmpty ?? true) })
            }
        }
        _ = ironside_app_set_screen_reader_active(handle, 0)
        check(
            "stage4_voiceover_a11y_tree",
            a11yNodeCount > 5 && hasSemanticKeys,
            "nodes=\(a11yNodeCount) has_semantic_keys=\(hasSemanticKeys)"
        )

        // 5. Real iOS native OS capabilities (device_state + Keychain round-trip)
        let devResp = hooks.executeOsCapability("{\"domain\":\"device_state\",\"op\":\"sample\",\"params\":{}}")
        let kcSet = hooks.executeOsCapability("{\"domain\":\"secure_storage\",\"op\":\"set\",\"params\":{\"service\":\"ai.yundu.ironside.selftest\",\"account\":\"probe\",\"secret_base64\":\"aXJvbnNpZGU=\"}}")
        let kcGet = hooks.executeOsCapability("{\"domain\":\"secure_storage\",\"op\":\"get\",\"params\":{\"service\":\"ai.yundu.ironside.selftest\",\"account\":\"probe\"}}")
        let kcDel = hooks.executeOsCapability("{\"domain\":\"secure_storage\",\"op\":\"delete\",\"params\":{\"service\":\"ai.yundu.ironside.selftest\",\"account\":\"probe\"}}")
        let osOk = devResp.contains("\"ok\":true")
            && kcSet.contains("\"ok\":true")
            && kcGet.contains("aXJvbnNpZGU=")
            && kcDel.contains("\"ok\":true")
        check(
            "stage5_native_os_capabilities",
            osOk,
            "device_state=\(devResp.prefix(80)) keychain_roundtrip=\(osOk)"
        )

        // 6. Background 3s -> Foreground Metal surface resume
        hooks.selectTab("tab:today")
        hooks.renderFrameAndSync()
        hooks.enterBackground()
        let bgState = ironside_app_state(handle)
        DispatchQueue.main.asyncAfter(deadline: .now() + 3.0) { [weak self] in
            guard let self else { return }
            self.hooks.enterForeground()
            self.hooks.becomeActive()
            let fgState = ironside_app_state(handle)
            let ok = bgState != 2 && fgState == 2
            if ok { passed += 1 } else { failed += 1 }
            self.report(
                "stage6_background_3s_foreground_resume",
                ok,
                "bg_state=\(bgState) resumed_state=\(fgState)"
            )
            NSLog("[IRONSIDE_SELFTEST] SUMMARY passed=\(passed) failed=\(failed)")
        }
    }
}
#endif
