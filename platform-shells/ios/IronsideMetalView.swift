import QuartzCore
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

private final class IronsideDisplayLinkTarget: NSObject {
    weak var owner: IronsideMetalView?

    init(_ owner: IronsideMetalView) {
        self.owner = owner
        super.init()
    }

    @objc func onTick(_ link: CADisplayLink) {
        guard let owner else {
            link.invalidate()
            return
        }
        owner.onDisplayLinkTick?()
    }
}

/// Dedicated Metal presentation host owning the `CAMetalLayer` (3x Retina, sRGB),
/// 120Hz `CADisplayLink` pacing, and background/foreground safe surface transitions.
final class IronsideMetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    var metalLayer: CAMetalLayer {
        // swiftlint:disable:next force_cast
        layer as! CAMetalLayer
    }

    var onDisplayLinkTick: (() -> Void)?

    private var displayLink: CADisplayLink?
    private var attachedHandle: OpaquePointer?

    override init(frame: CGRect) {
        super.init(frame: frame)
        backgroundColor = .systemBackground
        isMultipleTouchEnabled = true
        isAccessibilityElement = false

        metalLayer.pixelFormat = .bgra8Unorm_srgb
        metalLayer.framebufferOnly = false
        metalLayer.isOpaque = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    func currentDisplayScale() -> CGFloat {
        let traitScale = traitCollection.displayScale
        if traitScale > 0 { return traitScale }
        if let scale = window?.windowScene?.screen.scale, scale > 0 { return scale }
        return 3.0
    }

    func attachSurface(handle: OpaquePointer) {
        attachedHandle = handle
        let scale = Float(currentDisplayScale())
        let (w, h) = physicalDimensions(scale: scale)
        configureMetalLayer(width: w, height: h, scale: scale)

        let layerPtr = Unmanaged.passUnretained(metalLayer).toOpaque()
        if ironside_app_attach_native_surface(handle, layerPtr, w, h, scale) != 0 {
            _ = ironside_app_attach_headless(handle, w, h, scale)
        }
        startDisplayLinkIfNeeded()
    }

    func resizeSurface(handle: OpaquePointer) {
        let scale = Float(currentDisplayScale())
        let (w, h) = physicalDimensions(scale: scale)
        configureMetalLayer(width: w, height: h, scale: scale)
        ironside_app_resize(handle, w, h, scale)
        ensureDisplayLinkRunning()
    }

    func resumeSurface(handle: OpaquePointer) {
        attachedHandle = handle
        let scale = Float(currentDisplayScale())
        let (w, h) = physicalDimensions(scale: scale)
        configureMetalLayer(width: w, height: h, scale: scale)

        let layerPtr = Unmanaged.passUnretained(metalLayer).toOpaque()
        if ironside_app_resume_native_surface(handle, layerPtr, w, h, scale) != 0 {
            _ = ironside_app_resume_headless(handle, w, h, scale)
        }
        setPaused(false)
    }

    func enterBackground(handle: OpaquePointer) {
        setPaused(true)
        _ = ironside_app_on_background(handle)
    }

    func setPaused(_ paused: Bool) {
        displayLink?.isPaused = paused
    }

    func invalidate() {
        displayLink?.invalidate()
        displayLink = nil
        attachedHandle = nil
    }

    private func physicalDimensions(scale: Float) -> (UInt32, UInt32) {
        let w = UInt32(max(1.0, (bounds.width * CGFloat(scale)).rounded()))
        let h = UInt32(max(1.0, (bounds.height * CGFloat(scale)).rounded()))
        return (w, h)
    }

    private func configureMetalLayer(width: UInt32, height: UInt32, scale: Float) {
        metalLayer.contentsScale = CGFloat(scale)
        metalLayer.drawableSize = CGSize(width: CGFloat(width), height: CGFloat(height))
    }

    func ensureDisplayLinkRunning() {
        if let link = displayLink {
            link.isPaused = false
            return
        }
        startDisplayLinkIfNeeded()
    }

    private func startDisplayLinkIfNeeded() {
        guard displayLink == nil else { return }
        let target = IronsideDisplayLinkTarget(self)
        let link = CADisplayLink(target: target, selector: #selector(IronsideDisplayLinkTarget.onTick))
        if #available(iOS 15.0, *) {
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 120, preferred: 120)
        }
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    deinit {
        displayLink?.invalidate()
    }
}
