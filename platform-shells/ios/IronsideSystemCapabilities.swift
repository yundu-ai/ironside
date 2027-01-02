import Foundation
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

/// Runtime-discoverable bridge contract for the 8-domain native iOS OS capabilities executor
/// (`IronsideOsCapabilitiesBridge`). Declared here so `IronsideViewController` stays decoupled
/// from optional packaging targets while binding directly to the real native implementation.
@objc public protocol IronsideOsCapabilitiesHost: AnyObject {
    @objc func attachViewController(_ viewController: UIViewController?)
    @objc func handleIncomingUrl(_ url: URL)
    @objc func executeNativeRequestJson(_ requestJson: String) -> String
}

/// Bridges iOS system-level capabilities into the Rust engine via declarative Layer B bindings:
/// Dynamic Type scaling, Reduce Motion, dark/light color scheme, low-memory warning eviction,
/// dynamic status-bar foreground style, native haptics, and system CJK/Latin font registration.
final class IronsideSystemCapabilities: NSObject {
    static func makeDefaultOsCapabilitiesHost(
        viewController: UIViewController
    ) -> IronsideOsCapabilitiesHost? {
        guard let cls = NSClassFromString("IronsideOsCapabilitiesBridge") as? NSObject.Type,
              let host = cls.init() as? IronsideOsCapabilitiesHost
        else { return nil }
        host.attachViewController(viewController)
        return host
    }
    private var appHandle: OpaquePointer?
    private let onNeedsRedraw: () -> Void
    private let onStatusBarStyleChanged: () -> Void

    private static var fontsRegistered = false

    init(
        onNeedsRedraw: @escaping () -> Void,
        onStatusBarStyleChanged: @escaping () -> Void
    ) {
        self.onNeedsRedraw = onNeedsRedraw
        self.onStatusBarStyleChanged = onStatusBarStyleChanged
        super.init()
        Self.registerSystemFontsOnce()

        let nc = NotificationCenter.default
        nc.addObserver(
            self,
            selector: #selector(handleContentSizeCategoryChanged),
            name: UIContentSizeCategory.didChangeNotification,
            object: nil
        )
        nc.addObserver(
            self,
            selector: #selector(handleReduceMotionChanged),
            name: UIAccessibility.reduceMotionStatusDidChangeNotification,
            object: nil
        )
        nc.addObserver(
            self,
            selector: #selector(handleMemoryWarning),
            name: UIApplication.didReceiveMemoryWarningNotification,
            object: nil
        )
    }

    func attach(handle: OpaquePointer?, traitCollection: UITraitCollection) {
        appHandle = handle
        syncAll(traitCollection: traitCollection)
    }

    func syncAll(traitCollection: UITraitCollection) {
        syncColorScheme(traitCollection: traitCollection)
        syncDynamicTypeScale()
        syncReduceMotion()
        onStatusBarStyleChanged()
    }

    func syncColorScheme(traitCollection: UITraitCollection) {
        guard let handle = appHandle else { return }
        let isDark = traitCollection.userInterfaceStyle == .dark
        if IronsideControlPlane.setSystemColorScheme(handle, isDark: isDark) == 1 {
            onNeedsRedraw()
        }
        onStatusBarStyleChanged()
    }

    func preferredStatusBarStyle() -> UIStatusBarStyle {
        guard let handle = appHandle else { return .default }
        let code = IronsideControlPlane.preferredStatusBarStyle(handle)
        switch IronsideStatusBarStyle(rawValue: code) {
        case .darkContent:
            return .darkContent
        case .lightContent:
            return .lightContent
        default:
            return .default
        }
    }

    func triggerHaptic(kindCode: Int32) {
        switch IronsideHapticFeedbackKind(rawValue: kindCode) {
        case .light:
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
        case .medium:
            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
        case .heavy:
            UIImpactFeedbackGenerator(style: .heavy).impactOccurred()
        case .selection:
            UISelectionFeedbackGenerator().selectionChanged()
        case .success:
            UINotificationFeedbackGenerator().notificationOccurred(.success)
        case .warning:
            UINotificationFeedbackGenerator().notificationOccurred(.warning)
        case .error:
            UINotificationFeedbackGenerator().notificationOccurred(.error)
        case .none:
            break
        }
    }

    @objc private func handleContentSizeCategoryChanged() {
        syncDynamicTypeScale()
    }

    @objc private func handleReduceMotionChanged() {
        syncReduceMotion()
    }

    @objc private func handleMemoryWarning() {
        guard let handle = appHandle else { return }
        if IronsideControlPlane.onMemoryWarning(handle) == 1 {
            onNeedsRedraw()
        }
    }

    private func syncDynamicTypeScale() {
        guard let handle = appHandle else { return }
        let bodyPt = UIFont.preferredFont(forTextStyle: .body).pointSize
        let scale = Float(max(0.5, min(3.0, bodyPt / 17.0)))
        if IronsideControlPlane.setDynamicTypeScale(handle, scale: scale) == 1 {
            onNeedsRedraw()
        }
    }

    private func syncReduceMotion() {
        guard let handle = appHandle else { return }
        let enabled = UIAccessibility.isReduceMotionEnabled
        if IronsideControlPlane.setReduceMotion(handle, enabled: enabled) == 1 {
            onNeedsRedraw()
        }
    }

    private static func registerSystemFontsOnce() {
        guard !fontsRegistered else { return }
        fontsRegistered = true
        let candidates = [
            "/System/Library/Fonts/LanguageSupport/PingFang.ttc",
            "/System/Library/Fonts/Core/PingFang.ttc",
            "/System/Library/Fonts/CoreUI/PingFang.ttc",
            "/System/Library/Fonts/Core/HelveticaNeue.ttc",
            "/System/Library/Fonts/Core/SFUI.ttf",
        ]
        for path in candidates {
            if let data = try? Data(contentsOf: URL(fileURLWithPath: path)) {
                _ = IronsideControlPlane.registerFontBytes(bytes: data)
            }
        }
    }

    func installEngineCallbacks(
        handle: OpaquePointer,
        onKernelSync: @escaping () -> Void
    ) {
        final class Token {
            let onSync: () -> Void
            let onHaptic: (Int32) -> Void
            init(onSync: @escaping () -> Void, onHaptic: @escaping (Int32) -> Void) {
                self.onSync = onSync
                self.onHaptic = onHaptic
            }
        }
        let token = Token(onSync: onKernelSync, onHaptic: { [weak self] code in
            self?.triggerHaptic(kindCode: code)
        })
        let redrawCtx = Unmanaged.passRetained(token).toOpaque()
        if ironside_app_set_redraw_callback(handle, { ud in
            guard let ud else { return }
            let t = Unmanaged<Token>.fromOpaque(ud).takeUnretainedValue()
            DispatchQueue.main.async { t.onSync() }
        }, redrawCtx, { ud in
            if let ud { Unmanaged<Token>.fromOpaque(ud).release() }
        }) != 0 {
            Unmanaged<Token>.fromOpaque(redrawCtx).release()
        }

        let hapticCtx = Unmanaged.passRetained(token).toOpaque()
        if ironside_app_set_haptic_callback(handle, { code, ud in
            guard let ud else { return }
            let t = Unmanaged<Token>.fromOpaque(ud).takeUnretainedValue()
            DispatchQueue.main.async { t.onHaptic(code) }
        }, hapticCtx, { ud in
            if let ud { Unmanaged<Token>.fromOpaque(ud).release() }
        }) != 0 {
            Unmanaged<Token>.fromOpaque(hapticCtx).release()
        }
    }

    deinit {
        NotificationCenter.default.removeObserver(self)
    }
}
