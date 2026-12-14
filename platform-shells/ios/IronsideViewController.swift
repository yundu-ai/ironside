import UIKit
import QuartzCore

/// Ironside iOS 最小薄壳模板：仅向 Rust `AppController` C-FFI 转发生命周期与单指触摸。
final class IronsideViewController: UIViewController {
    private var appHandle: OpaquePointer?
    private var displayLink: CADisplayLink?

    override func viewDidLoad() {
        super.viewDidLoad()
        appHandle = ironside_app_create_todo()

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
            // 接入真实 CAMetalLayer 时替换为 attach_surface(metalLayer) 导出函数
            _ = ironside_app_attach_headless(handle, w, h, scale)
        } else {
            _ = ironside_app_resize(handle, w, h, scale)
        }
        _ = ironside_app_render_frame(handle)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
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

    private func forwardTouch(_ touch: UITouch?, phase: Int32) {
        guard let handle = appHandle, let touch = touch else { return }
        let scale = Float(UIScreen.main.scale)
        let loc = touch.location(in: view)
        _ = ironside_app_on_touch(handle, phase, Float(loc.x) * scale, Float(loc.y) * scale)
        _ = ironside_app_render_frame(handle)
    }

    @objc private func handleDidEnterBackground() {
        if let handle = appHandle {
            _ = ironside_app_detach_surface(handle)
        }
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
            ironside_app_destroy(handle)
        }
    }
}
