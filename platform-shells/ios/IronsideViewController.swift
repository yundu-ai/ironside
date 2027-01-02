import QuartzCore
import UIKit
#if canImport(CIronsideBridge)
import CIronsideBridge
#endif

/// Thin iOS Platform Embedder lifecycle coordinator (ADR-0041, < 180 lines).
///
/// Composes the 6 dedicated embedder modules: `IronsideMetalView`, `IronsideKeyboardInsetAnimator`,
/// `IronsidePlatformViewHost`, `IronsideTextInputBridge`, `IronsideAccessibilityBridge`, and
/// `IronsideSystemCapabilities`.
public final class IronsideViewController: UIViewController {
    private let registeredAppName: String?
    private var appHandle: OpaquePointer?
    private let clockStart = CACurrentMediaTime()

    private lazy var metalView = IronsideMetalView(frame: .zero)
    private lazy var textInputBridge = IronsideTextInputBridge(frame: .zero)
    private var keyboardAnimator: IronsideKeyboardInsetAnimator?
    private var platformViewHost: IronsidePlatformViewHost?
    private var accessibilityBridge: IronsideAccessibilityBridge?
    private var systemCapabilities: IronsideSystemCapabilities?
    public private(set) var osCapabilitiesBridge: IronsideOsCapabilitiesHost?
    /// Optional app-shell hook invoked once the embedder's root view is ready for custom overlays.
    public var onHostViewReady: ((UIView, IronsideViewController) -> Void)?
    /// Optional app-shell hook notified whenever `.native()` overlay visibility changes.
    public var onVisibleNativeControlsChanged: ((Bool) -> Void)?
    private var pendingIncomingUrls: [URL] = []
    private var nativeSelectionRevision: UInt64 = 0
    private var needsRender: Bool = false
    #if DEBUG
    private var previewHost: IronsidePreviewHost?
    private var lastPreviewFrame: PreviewCoalescedFrame?
    private var deviceSelfTest: IronsideDeviceSelfTest?
    #endif

    public init(registeredAppName: String? = nil) { self.registeredAppName = registeredAppName; super.init(nibName: nil, bundle: nil) }
    @available(*, unavailable) public required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }
    public override var preferredStatusBarStyle: UIStatusBarStyle { systemCapabilities?.preferredStatusBarStyle() ?? .default }
    public override func loadView() { view = metalView }

    public override func viewDidLoad() {
        super.viewDidLoad()

        textInputBridge.frame = view.bounds
        textInputBridge.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        textInputBridge.onDidMutate = { [weak self] in self?.scheduleRender() }
        view.addSubview(textInputBridge)
        textInputBridge.installEditMenu(on: view)

        let a11y = IronsideAccessibilityBridge(hostView: view)
        a11y.onDidDispatchAction = { [weak self] in self?.scheduleRender() }
        accessibilityBridge = a11y
        let caps = IronsideSystemCapabilities(
            onNeedsRedraw: { [weak self] in self?.scheduleRender() },
            onStatusBarStyleChanged: { [weak self] in self?.setNeedsStatusBarAppearanceUpdate() }
        )
        systemCapabilities = caps
        if osCapabilitiesBridge == nil {
            osCapabilitiesBridge = IronsideSystemCapabilities.makeDefaultOsCapabilitiesHost(viewController: self)
        } else {
            osCapabilitiesBridge?.attachViewController(self)
        }
        if let bridge = osCapabilitiesBridge, !pendingIncomingUrls.isEmpty {
            let queued = pendingIncomingUrls
            pendingIncomingUrls.removeAll(keepingCapacity: false)
            for url in queued {
                bridge.handleIncomingUrl(url)
            }
        }
        let pvHost = IronsidePlatformViewHost(
            hostView: view,
            onDidDispatchEvent: { [weak self] in self?.scheduleRender() },
            onNativeFocusChanged: { [weak self] focused in if focused { self?.textInputBridge.syncFirstResponder(nativeControlFocused: true) } }
        )
        #if DEBUG
        pvHost.onOutboundControlEvent = { [weak self] payload in
            guard let self, let preview = self.previewHost, preview.isConnected else { return false }
            if let wid = (payload["widget_id"] as? NSNumber)?.uint64Value {
                let mountId = (payload["mount_instance_id"] as? NSNumber)?.uint64Value ?? 0
                let baseSyncRev = self.platformViewHost?.lastAppliedSyncRevision(for: wid) ?? 0
                if baseSyncRev > 0 {
                    preview.nativeSyncGuard.recordLocalEdit(
                        widgetId: wid,
                        mountInstanceId: mountId,
                        baseSyncRevision: baseSyncRev
                    )
                }
            }
            preview.enqueueInputEvent(.nativeControlJson(payload))
            preview.flushInputBatchIfNeeded()
            return true
        }
        #endif
        platformViewHost = pvHost
        keyboardAnimator = IronsideKeyboardInsetAnimator(hostView: view) { [weak self] height in
            guard let self else { return }
            #if DEBUG
            if let preview = self.previewHost, preview.isConnected {
                preview.enqueueInputEvent(.keyboardHeight(Float(height)))
                preview.flushInputBatchIfNeeded()
            }
            #endif
            guard let handle = self.appHandle else { return }
            _ = ironside_app_set_soft_keyboard_height(handle, Float(height))
            self.scheduleRender()
        }
        appHandle = createAppHandle()
        textInputBridge.appHandle = appHandle; a11y.attach(handle: appHandle); pvHost.attach(handle: appHandle)
        caps.attach(handle: appHandle, traitCollection: traitCollection)
        if let handle = appHandle {
            registerOsCapabilityHandler(handle: handle)
            caps.installEngineCallbacks(handle: handle) { [weak self] in
                guard let self, let h = self.appHandle, ironside_app_state(h) == 2 else { return }
                if ironside_app_sync_kernel(h) == 1 { self.scheduleRender() }
            }
        }

        metalView.onDisplayLinkTick = { [weak self] in self?.handleDisplayLinkTick() }
        onHostViewReady?(view, self)
        observeLifecycleNotifications()
        metalView.ensureDisplayLinkRunning()
        #if DEBUG
        installDebugPreviewHostIfNeeded()
        #endif
    }

    public override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        metalView.ensureDisplayLinkRunning()
        #if DEBUG
        deviceSelfTest?.runIfRequested()
        #endif
    }

    /// Explicitly attaches an `IronsideOsCapabilitiesHost` (e.g. `IronsideOsCapabilitiesBridge`)
    /// bound to this view controller and drains any early inbound Deep Links.
    public func attachOsCapabilitiesBridge(_ bridge: IronsideOsCapabilitiesHost) {
        bridge.attachViewController(self)
        osCapabilitiesBridge = bridge
        if !pendingIncomingUrls.isEmpty {
            let queued = pendingIncomingUrls
            pendingIncomingUrls.removeAll(keepingCapacity: false)
            for url in queued {
                bridge.handleIncomingUrl(url)
            }
        }
    }

    /// Deep Link / Universal Link intake hook called by `AppDelegate` / `SceneDelegate`.
    public func handleIncomingUrl(_ url: URL) {
        if let bridge = osCapabilitiesBridge {
            bridge.handleIncomingUrl(url)
        } else {
            pendingIncomingUrls.append(url)
        }
        renderFrameAndSync()
    }

    /// Dispatches a generic native control `selection_changed` event to the Rust engine.
    public func dispatchNativeControlSelection(widgetId: UInt64 = 0, value: String) {
        guard let handle = appHandle else { return }
        nativeSelectionRevision &+= 1
        let payload: [String: Any] = [
            "event": "selection_changed",
            "widget_id": widgetId,
            "value": value,
            "revision": nativeSelectionRevision,
        ]
        guard let data = try? JSONSerialization.data(withJSONObject: payload),
              let json = String(data: data, encoding: .utf8)
        else { return }
        _ = IronsideControlPlane.dispatchNativeControlEventJson(handle, eventJson: json)
        scheduleRender()
    }

    /// Native 8-domain OS capability callback entry invoked synchronously by Rust `AppController`.
    public func executeNativeOsCapabilityJson(_ requestJson: String) -> String {
        guard let bridge = osCapabilitiesBridge else {
            return "{\"ok\":false,\"code\":\"unsupported\",\"error\":\"os capabilities bridge not attached\"}"
        }
        return bridge.executeNativeRequestJson(requestJson)
    }

    private func registerOsCapabilityHandler(handle: OpaquePointer) {
        let userData = Unmanaged.passUnretained(self).toOpaque()
        _ = ironside_app_set_os_capability_handler(
            handle,
            { reqPtr, reqLen, ud in
                guard let ud else { return nil }
                let vc = Unmanaged<IronsideViewController>.fromOpaque(ud).takeUnretainedValue()
                let requestJson: String
                if let reqPtr, reqLen > 0 {
                    let bytes = UnsafeBufferPointer(start: reqPtr, count: reqLen)
                    requestJson = String(decoding: bytes, as: UTF8.self)
                } else {
                    requestJson = ""
                }
                let responseJson = vc.executeNativeOsCapabilityJson(requestJson)
                return strdup(responseJson)
            },
            { ptr in
                if let ptr { free(ptr) }
            },
            userData
        )
    }

    public override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard let handle = appHandle, view.bounds.width > 0, view.bounds.height > 0 else { return }
        let safe = view.safeAreaInsets
        _ = ironside_app_set_safe_area_insets(
            handle, Float(safe.top), Float(safe.right), Float(safe.bottom), Float(safe.left)
        )
        if ironside_app_state(handle) == 1 {
            metalView.attachSurface(handle: handle)
        } else if ironside_app_state(handle) == 2 {
            metalView.resizeSurface(handle: handle)
        }
        renderFrameAndSync()
        #if DEBUG
        previewHost?.sendViewportChanged()
        #endif
    }

    public override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        if traitCollection.hasDifferentColorAppearance(comparedTo: previousTraitCollection) {
            systemCapabilities?.syncColorScheme(traitCollection: traitCollection)
            #if DEBUG
            previewHost?.sendViewportChanged()
            #endif
        }
    }

    public override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        platformViewHost?.resignAllResponders()
        forwardTouches(touches, phase: 0)
        textInputBridge.syncFirstResponder(nativeControlFocused: platformViewHost?.hasFocusedNativeControl ?? false)
    }
    public override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { forwardTouches(touches, phase: 1) }
    public override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { forwardTouches(touches, phase: 2) }
    public override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { forwardTouches(touches, phase: 3) }

    private func forwardTouches(_ touches: Set<UITouch>, phase: Int32) {
        #if DEBUG
        if let previewHost, previewHost.isConnected {
            let kind: PreviewPointerKind = phase == 0 ? .down : (phase == 1 ? .move : (phase == 2 ? .up : .cancel))
            for touch in touches {
                let pt = touch.location(in: view)
                let ptrId = UInt64(bitPattern: Int64(ObjectIdentifier(touch).hashValue))
                previewHost.enqueueInputEvent(.pointer(pointerId: ptrId, kind: kind, position: PreviewPoint(x: Float(pt.x), y: Float(pt.y))))
            }
            if phase != 1 { previewHost.flushInputBatchIfNeeded() }
            return
        }
        #endif
        guard let handle = appHandle else { return }
        let scale = Float(metalView.currentDisplayScale())
        let nowMs = UInt64(max(0.0, (CACurrentMediaTime() - clockStart) * 1000.0))
        var dirty = false
        for (idx, touch) in touches.enumerated() {
            let pt = touch.location(in: view)
            let (px, py) = (Float(pt.x) * scale, Float(pt.y) * scale)
            if touches.count == 1 && idx == 0 {
                if ironside_app_on_touch_at(handle, phase, px, py, nowMs) == 1 { dirty = true }
            } else {
                let ptrId = UInt64(bitPattern: Int64(ObjectIdentifier(touch).hashValue))
                if ironside_app_on_multi_touch(handle, ptrId, phase, px, py, nowMs) == 1 { dirty = true }
            }
        }
        if dirty { scheduleRender() }
    }

    /// Coalesces multiple UIKit input/tab/kernel mutations within a single VSync interval into
    /// one Metal frame submission on the next `CADisplayLink` tick.
    private func scheduleRender() {
        needsRender = true
    }

    private func handleDisplayLinkTick() {
        #if DEBUG
        if let previewHost, previewHost.isConnected {
            previewHost.flushInputBatchIfNeeded()
            return
        }
        #endif
        guard let handle = appHandle, ironside_app_state(handle) == 2 else { return }
        let nowMs = UInt64(max(0.0, (CACurrentMediaTime() - clockStart) * 1000.0))
        let advanced = ironside_app_advance_time(handle, nowMs) == 1
        let synced = ironside_app_sync_if_dirty(handle) == 1
        if advanced || synced || needsRender {
            needsRender = false
            renderFrameAndSync()
        }
    }

    private func renderFrameAndSync() {
        guard let handle = appHandle, ironside_app_state(handle) == 2 else { return }
        _ = ironside_app_render_frame(handle)
        platformViewHost?.syncFromEngine()
        onVisibleNativeControlsChanged?(platformViewHost?.hasVisibleControls ?? false)
        accessibilityBridge?.refresh(handle: handle)
        setNeedsStatusBarAppearanceUpdate()
    }

    private func createAppHandle() -> OpaquePointer? {
        if let appName = registeredAppName, !appName.isEmpty,
           let ptr = IronsideControlPlane.createRegistered(name: appName) { return ptr }
        return IronsideControlPlane.createDefaultRegistered() ?? IronsideControlPlane.createTodoKernel()
    }

    private func observeLifecycleNotifications() {
        let nc = NotificationCenter.default
        nc.addObserver(self, selector: #selector(onResignActive), name: UIApplication.willResignActiveNotification, object: nil)
        nc.addObserver(self, selector: #selector(onBecomeActive), name: UIApplication.didBecomeActiveNotification, object: nil)
        nc.addObserver(self, selector: #selector(onEnterBackground), name: UIApplication.didEnterBackgroundNotification, object: nil)
        nc.addObserver(self, selector: #selector(onEnterForeground), name: UIApplication.willEnterForegroundNotification, object: nil)
    }

    @objc private func onResignActive() { metalView.setPaused(true) }
    @objc private func onBecomeActive() {
        guard let h = appHandle, ironside_app_state(h) == 2 else { return }
        metalView.ensureDisplayLinkRunning()
        scheduleRender()
        renderFrameAndSync()
    }
    @objc private func onEnterBackground() {
        textInputBridge.cancelMarkedTextForBackground()
        if let h = appHandle { metalView.enterBackground(handle: h) }
    }
    @objc private func onEnterForeground() {
        if let h = appHandle {
            metalView.resumeSurface(handle: h)
            scheduleRender()
            renderFrameAndSync()
        }
    }
    deinit {
        #if DEBUG
        previewHost?.disconnect()
        #endif
        NotificationCenter.default.removeObserver(self)
        metalView.invalidate()
        platformViewHost?.destroyAll()
        if let handle = appHandle {
            _ = ironside_app_set_os_capability_handler(handle, nil, nil, nil)
            _ = ironside_app_set_redraw_callback(handle, nil, nil, nil)
            _ = ironside_app_set_haptic_callback(handle, nil, nil, nil)
            ironside_app_destroy(handle)
        }
    }

    #if DEBUG
    private func installDebugPreviewHostIfNeeded() {
        let client = IronsidePreviewClient(hostViewController: self)
        client.onConnectionStateChanged = { [weak self] connected, _ in
            if !connected { self?.lastPreviewFrame = nil }
        }
        client.onAssetReceived = { [weak self] keyObj, payload in
            self?.handlePreviewAsset(keyObj: keyObj, payload: payload)
        }
        client.onFrameReady = { [weak self] frame in
            self?.handlePreviewFrame(frame)
        }
        client.installDebugLauncherButton(in: view)
        previewHost = client
        if let envUri = ProcessInfo.processInfo.environment["IRONSIDE_PREVIEW_URI"], !envUri.isEmpty {
            client.connect(uriString: envUri)
        }
        deviceSelfTest = IronsideDeviceSelfTest(hooks: .init(
            appHandle: { [weak self] in self?.appHandle },
            renderFrameAndSync: { [weak self] in self?.renderFrameAndSync() },
            selectTab: { [weak self] tabValue in
                self?.dispatchNativeControlSelection(value: tabValue)
            },
            hasVisibleNativeControls: { [weak self] in self?.platformViewHost?.hasVisibleControls ?? false },
            textInputBridge: { [weak self] in self?.textInputBridge ?? IronsideTextInputBridge(frame: .zero) },
            enterBackground: { [weak self] in self?.onEnterBackground() },
            enterForeground: { [weak self] in self?.onEnterForeground() },
            becomeActive: { [weak self] in self?.onBecomeActive() },
            executeOsCapability: { [weak self] req in self?.executeNativeOsCapabilityJson(req) ?? "" },
            safeAreaTop: { [weak self] in self?.view.safeAreaInsets.top ?? 0 }
        ))
    }

    private func handlePreviewAsset(keyObj: [String: Any], payload: [String: Any]) {
        guard let payloadKind = payload["payload_kind"] as? String else { return }
        var hydrated = false
        switch payloadKind {
        case "vector_graphic":
            #if IRONSIDE_PREVIEW_CLIENT
            guard let hash = (keyObj["content_hash"] as? NSNumber)?.uint64Value,
                  let dataObj = payload["data"],
                  let jsonData = try? JSONSerialization.data(withJSONObject: dataObj),
                  !jsonData.isEmpty
            else { return }
            let rc: Int32 = jsonData.withUnsafeBytes { raw in
                guard let ptr = raw.bindMemory(to: UInt8.self).baseAddress else { return -1 }
                return ironside_preview_register_vector_json(hash, ptr, jsonData.count)
            }
            hydrated = (rc == 0)
            #else
            _ = keyObj
            #endif
        case "image_rgba":
            #if IRONSIDE_PREVIEW_CLIENT
            guard let handle = appHandle,
                  let imageId = (keyObj["id"] as? NSNumber)?.uint64Value,
                  let width = (payload["width"] as? NSNumber)?.uint32Value,
                  let height = (payload["height"] as? NSNumber)?.uint32Value,
                  let b64 = payload["rgba_base64"] as? String,
                  let rgba = Data(base64Encoded: b64),
                  !rgba.isEmpty
            else { return }
            let rc: Int32 = rgba.withUnsafeBytes { raw in
                guard let ptr = raw.bindMemory(to: UInt8.self).baseAddress else { return -1 }
                return ironside_preview_upload_image_rgba(handle, imageId, width, height, ptr, rgba.count)
            }
            hydrated = (rc == 0)
            #else
            _ = keyObj
            #endif
        default:
            break
        }
        if hydrated, let frame = lastPreviewFrame {
            renderPreviewFrame(frame, reportMetrics: false)
        }
    }

    private func handlePreviewFrame(_ frame: PreviewCoalescedFrame) {
        lastPreviewFrame = frame
        renderPreviewFrame(frame, reportMetrics: true)
    }

    private func renderPreviewFrame(_ frame: PreviewCoalescedFrame, reportMetrics: Bool) {
        guard let handle = appHandle, ironside_app_state(handle) == 2 else { return }
        let startTime = CACurrentMediaTime()
        let wrapped: [String: Any] = [
            "scene": frame.sceneJson,
            "vector_refs": frame.vectorRefs,
        ]
        guard let payload = try? JSONSerialization.data(withJSONObject: wrapped), !payload.isEmpty else { return }
        #if IRONSIDE_PREVIEW_CLIENT
        let rc: Int32 = payload.withUnsafeBytes { raw in
            guard let ptr = raw.bindMemory(to: UInt8.self).baseAddress else { return -1 }
            return ironside_preview_render_scene_json(handle, ptr, payload.count)
        }
        guard let client = previewHost else { return }
        if rc == 0 {
            if reportMetrics {
                platformViewHost?.syncFromRemoteControls(frame.nativeControls, syncGuard: client.nativeSyncGuard)
                onVisibleNativeControlsChanged?(platformViewHost?.hasVisibleControls ?? false)
                let gpuUs = UInt64(max(0.0, (CACurrentMediaTime() - startTime) * 1_000_000.0))
                client.reportFrameMetrics(frameSeq: frame.frameSeq, gpuFrameUs: gpuUs)
            }
        } else {
            client.disconnect(reason: "Preview Error (render_failed): ironside_preview_render_scene_json returned \(rc)")
        }
        #else
        _ = (startTime, reportMetrics)
        previewHost?.disconnect(
            reason: "Preview Error (renderer_capability_missing): build without IRONSIDE_PREVIEW_CLIENT cannot render remote RenderScene"
        )
        #endif
    }
    #endif
}
