import UIKit
import QuartzCore

/// Weak indirection token passed as `user_data` to `ironside_app_set_redraw_callback`.
/// Owned by the Rust FFI layer via `Unmanaged.passRetained` and released exactly once
/// inside `ironsideReleaseRedrawToken` after `KernelSubscription` unsubscribes.
private final class RedrawToken {
    weak var controller: IronsideViewController?

    init(controller: IronsideViewController) {
        self.controller = controller
    }
}

/// Non-blocking C callback invoked on the `ironside-agent-kernel` worker thread.
/// NEVER call `DispatchQueue.main.sync` or any `ironside_app_*` FFI directly here.
private func ironsideOnRedrawWakeup(_ userData: UnsafeMutableRawPointer?) {
    guard let raw = userData else { return }
    let token = Unmanaged<RedrawToken>.fromOpaque(raw).takeUnretainedValue()
    DispatchQueue.main.async { [weak controller = token.controller] in
        controller?.handleKernelRedrawOnMainThread()
    }
}

private func ironsideReleaseRedrawToken(_ userData: UnsafeMutableRawPointer?) {
    guard let raw = userData else { return }
    Unmanaged<RedrawToken>.fromOpaque(raw).release()
}

final class IronsideViewController: UIViewController, UIKeyInput {
    private var appHandle: OpaquePointer?
    private var displayLink: CADisplayLink?

    override var canBecomeFirstResponder: Bool { true }
    var hasText: Bool { true }

    override func viewDidLoad() {
        super.viewDidLoad()
        let handle = ironside_app_create_todo_kernel()
        appHandle = handle

        if let handle = handle {
            let token = RedrawToken(controller: self)
            let userData = Unmanaged.passRetained(token).toOpaque()
            let rc = ironside_app_set_redraw_callback(
                handle,
                ironsideOnRedrawWakeup,
                userData,
                ironsideReleaseRedrawToken
            )
            if rc != 0 {
                Unmanaged<RedrawToken>.fromOpaque(userData).release()
            }
        }

        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleDidEnterBackground),
            name: UIApplication.didEnterBackgroundNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleWillEnterForeground),
            name: UIApplication.willEnterForegroundNotification,
            object: nil
        )
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard let handle = appHandle else { return }
        let scale = Float(UIScreen.main.scale)
        let w = UInt32(view.bounds.width * CGFloat(scale))
        let h = UInt32(view.bounds.height * CGFloat(scale))
        if ironside_app_state(handle) == 1 {
            // Placeholder headless FFI until a platform-gated `attach_surface(CAMetalLayer)` export
            // is enabled in the on-device Xcode packaging phase.
            _ = ironside_app_attach_headless(handle, w, h, scale)
        } else {
            _ = ironside_app_resize(handle, w, h, scale)
        }
        _ = ironside_app_render_frame(handle)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        becomeFirstResponder()
        forwardTouch(touches.first, phase: 0)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        forwardTouch(touches.first, phase: 1)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        forwardTouch(touches.first, phase: 2)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        forwardTouch(touches.first, phase: 3)
    }

    // MARK: - UIKeyInput (Soft Keyboard / Committed IME Text)

    func insertText(_ text: String) {
        guard let handle = appHandle else { return }
        if text == "\n" || text == "\r" {
            _ = ironside_app_submit(handle)
        } else {
            let bytes = Array(text.utf8)
            bytes.withUnsafeBufferPointer { buf in
                _ = ironside_app_text_input(handle, buf.baseAddress, buf.count)
            }
        }
        _ = ironside_app_render_frame(handle)
    }

    func deleteBackward() {
        guard let handle = appHandle else { return }
        _ = ironside_app_backspace(handle)
        _ = ironside_app_render_frame(handle)
    }

    // MARK: - Kernel Wakeup & Approval Helpers (Main Thread Only)

    fileprivate func handleKernelRedrawOnMainThread() {
        guard let handle = appHandle else { return }
        _ = ironside_app_sync_kernel(handle)
        _ = ironside_app_render_frame(handle)
        _ = readPendingApprovalsJson()
    }

    func readPendingApprovalsJson() -> String? {
        guard let handle = appHandle else { return nil }
        guard let raw = ironside_app_pending_approvals_json(handle) else { return nil }
        defer { ironside_string_free(raw) }
        return String(cString: raw)
    }

    @discardableResult
    func decideApproval(id: UInt64, approve: Bool, reason: String = "") -> Int32 {
        guard let handle = appHandle else { return -1 }
        let bytes = Array(reason.utf8)
        let rc = bytes.withUnsafeBufferPointer { buf in
            ironside_app_decide_approval(handle, id, approve ? 1 : 0, buf.baseAddress, buf.count)
        }
        _ = ironside_app_render_frame(handle)
        return rc
    }

    private func forwardTouch(_ touch: UITouch?, phase: Int32) {
        guard let handle = appHandle, let touch = touch else { return }
        let scale = Float(UIScreen.main.scale)
        let loc = touch.location(in: view)
        _ = ironside_app_on_touch(handle, phase, Float(loc.x) * scale, Float(loc.y) * scale)
        _ = ironside_app_render_frame(handle)
    }

    @objc private func handleDidEnterBackground() {
        guard let handle = appHandle else { return }
        // Clears focus, releases active EditLeases, and drops the GPU surface while keeping KernelHandle alive.
        _ = ironside_app_on_background(handle)
    }

    @objc private func handleWillEnterForeground() {
        guard let handle = appHandle else { return }
        let scale = Float(UIScreen.main.scale)
        let w = UInt32(view.bounds.width * CGFloat(scale))
        let h = UInt32(view.bounds.height * CGFloat(scale))
        _ = ironside_app_resume_headless(handle, w, h, scale)
        _ = ironside_app_render_frame(handle)
    }

    deinit {
        displayLink?.invalidate()
        NotificationCenter.default.removeObserver(self)
        if let handle = appHandle {
            _ = ironside_app_set_redraw_callback(handle, nil, nil, nil)
            ironside_app_destroy(handle)
            appHandle = nil
        }
    }
}
