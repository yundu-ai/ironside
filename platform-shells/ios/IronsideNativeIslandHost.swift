// IronsideNativeIslandHost.swift
// Dual-mode mobile Native View Island coordinator for iOS (ADR-0011 / ADR-0035 §3).
// Supports OverlayHost (managed UIView container layer with cornerRadius/clipsToBounds, safe-area
// alignment, modal occlusion hide, and resignFirstResponder focus handoff) plus TextureBacked
// external IOSurface/MTLTexture registration hooks. Strictly excludes WebView factories.

#if canImport(UIKit)
import UIKit

public enum IronsideIslandCompositionMode: String, Codable {
    case overlayHost = "overlay_host"
    case textureBacked = "texture_backed"
}

public protocol IronsideNativeIslandFactory: AnyObject {
    func makeView(id: UInt64, kind: String, mode: IronsideIslandCompositionMode) -> UIView
}

public final class IronsideNativeIslandHost {
    private weak var containerView: UIView?
    private var factories: [String: IronsideNativeIslandFactory] = [:]
    private var liveViews: [UInt64: UIView] = [:]
    private var externalTextures: [UInt64: UInt64] = [:]
    private var occludedIds: Set<UInt64> = []
    private var focusedId: UInt64?

    public var onIslandFocused: ((UInt64) -> Void)?
    public var onIslandBlurred: ((UInt64) -> Void)?
    public var onExternalTextureAttached: ((UInt64, UInt64) -> Void)?

    public init(containerView: UIView) {
        self.containerView = containerView
    }

    public func registerFactory(kind: String, factory: IronsideNativeIslandFactory) -> Bool {
        let lower = kind.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if lower.isEmpty || lower.contains("webview") || lower.contains("web_view") {
            return false
        }
        factories[kind] = factory
        return true
    }

    public func mount(
        id: UInt64,
        kind: String,
        mode: IronsideIslandCompositionMode,
        frame: CGRect,
        cornerRadius: CGFloat
    ) -> Bool {
        guard let container = containerView, let factory = factories[kind] else {
            return false
        }
        unmount(id: id)
        let view = factory.makeView(id: id, kind: kind, mode: mode)
        view.frame = frame
        view.layer.cornerRadius = cornerRadius
        view.clipsToBounds = cornerRadius > 0
        view.isHidden = (mode == .textureBacked) || occludedIds.contains(id)
        container.addSubview(view)
        liveViews[id] = view
        return true
    }

    public func updateGeometry(
        id: UInt64,
        frame: CGRect,
        cornerRadius: CGFloat,
        scaleFactor: CGFloat = 1.0,
        safeArea: UIEdgeInsets = .zero
    ) {
        guard let view = liveViews[id] else { return }
        view.frame = frame
        view.contentScaleFactor = max(scaleFactor, 1.0)
        view.additionalSafeAreaInsetsOrLayoutMargins(safeArea)
        view.layer.cornerRadius = cornerRadius
        view.clipsToBounds = cornerRadius > 0
    }

    public func attachExternalTexture(id: UInt64, textureHandleId: UInt64) {
        externalTextures[id] = textureHandleId
        onExternalTextureAttached?(id, textureHandleId)
    }

    public func setOccluded(id: UInt64, occluded: Bool) {
        if occluded {
            occludedIds.insert(id)
            if focusedId == id {
                blur(id: id)
            }
        } else {
            occludedIds.remove(id)
        }
        liveViews[id]?.isHidden = occluded
    }

    public func focus(id: UInt64) {
        if let prev = focusedId, prev != id {
            blur(id: prev)
        }
        guard let view = liveViews[id], !view.isHidden else { return }
        focusedId = id
        _ = view.becomeFirstResponder()
        onIslandFocused?(id)
    }

    public func blur(id: UInt64) {
        guard let view = liveViews[id] else { return }
        view.endEditing(true)
        _ = view.resignFirstResponder()
        if focusedId == id {
            focusedId = nil
        }
        onIslandBlurred?(id)
    }

    public func onGpuSurfaceTouch() {
        if let current = focusedId {
            blur(id: current)
        }
    }

    public func suspendBackground() {
        onGpuSurfaceTouch()
        for view in liveViews.values {
            view.isHidden = true
        }
    }

    public func unmount(id: UInt64) {
        if focusedId == id {
            blur(id: id)
        }
        occludedIds.remove(id)
        externalTextures.removeValue(forKey: id)
        if let view = liveViews.removeValue(forKey: id) {
            view.removeFromSuperview()
        }
    }

    public func unmountAll() {
        for id in Array(liveViews.keys) {
            unmount(id: id)
        }
    }
}

private extension UIView {
    func additionalSafeAreaInsetsOrLayoutMargins(_ insets: UIEdgeInsets) {
        layoutMargins = insets
    }
}
#endif
