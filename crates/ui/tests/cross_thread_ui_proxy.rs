use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_render_terminal::{TerminalApp, TerminalColorMode};
use ironside_ui::app_controller::AppController;
use ironside_ui::desktop_host::DesktopApp;

struct SharedStatusView {
    status: Arc<Mutex<String>>,
}

impl Component for SharedStatusView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let text = self.status.lock().unwrap().clone();
        WidgetNode::container(vec![WidgetNode::text(text)])
    }
}

#[test]
fn desktop_terminal_and_app_controller_receive_cross_thread_ui_proxy_updates() {
    // 1. DesktopApp
    let desktop_status = Arc::new(Mutex::new("init".to_string()));
    let mut desktop = DesktopApp::new(
        SharedStatusView {
            status: Arc::clone(&desktop_status),
        },
        Size::new(300.0, 100.0),
        1.0,
    );
    let _ = desktop.take_scene_if_needed();

    let desktop_wakes = Arc::new(AtomicUsize::new(0));
    let desktop_wakes_cb = Arc::clone(&desktop_wakes);
    let desktop_proxy = desktop.ui_proxy();
    desktop_proxy.set_wakeup(move || {
        desktop_wakes_cb.fetch_add(1, Ordering::SeqCst);
    });

    let status_for_thread = Arc::clone(&desktop_status);
    let proxy_for_thread = desktop_proxy.clone();
    std::thread::spawn(move || {
        proxy_for_thread.post_message("from-worker-desktop".to_string(), move |msg, rt| {
            *status_for_thread.lock().unwrap() = msg;
            rt.mount(SharedStatusView {
                status: status_for_thread,
            });
        });
    })
    .join()
    .expect("desktop worker thread");

    assert_eq!(desktop_wakes.load(Ordering::SeqCst), 1);
    assert!(desktop.drain_ui_tasks());
    let scene = desktop.take_scene_if_needed().expect("desktop redraw");
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text == "from-worker-desktop"
    )));

    // 2. TerminalApp
    let term_status = Arc::new(Mutex::new("term-init".to_string()));
    let mut term = TerminalApp::new(
        SharedStatusView {
            status: Arc::clone(&term_status),
        },
        24,
        4,
        TerminalColorMode::Ansi16,
    );
    let term_wakes = Arc::new(AtomicUsize::new(0));
    let term_wakes_cb = Arc::clone(&term_wakes);
    let term_proxy = term.ui_proxy();
    term_proxy.set_wakeup(move || {
        term_wakes_cb.fetch_add(1, Ordering::SeqCst);
    });

    let term_status_bg = Arc::clone(&term_status);
    let term_proxy_bg = term_proxy.clone();
    std::thread::spawn(move || {
        term_proxy_bg.post(move |rt| {
            *term_status_bg.lock().unwrap() = "from-worker-term".to_string();
            rt.mount(SharedStatusView {
                status: term_status_bg,
            });
        });
    })
    .join()
    .expect("terminal worker thread");

    assert_eq!(term_wakes.load(Ordering::SeqCst), 1);
    assert!(term.drain_ui_tasks());
    assert!(term.to_plain_text().contains("from-worker-term"));

    // 3. AppController (mobile/HarmonyOS host)
    let mobile_status = Arc::new(Mutex::new("mobile-init".to_string()));
    let mut controller = AppController::new();
    controller.start(SharedStatusView {
        status: Arc::clone(&mobile_status),
    });
    let mobile_wakes = Arc::new(AtomicUsize::new(0));
    let mobile_wakes_cb = Arc::clone(&mobile_wakes);
    controller.set_redraw_callback(move || {
        mobile_wakes_cb.fetch_add(1, Ordering::SeqCst);
    });

    let mobile_proxy = controller.ui_proxy().expect("controller ui proxy");
    let mobile_status_bg = Arc::clone(&mobile_status);
    std::thread::spawn(move || {
        mobile_proxy.post_message("from-worker-mobile".to_string(), move |msg, rt| {
            *mobile_status_bg.lock().unwrap() = msg;
            rt.mount(SharedStatusView {
                status: mobile_status_bg,
            });
        });
    })
    .join()
    .expect("mobile worker thread");

    assert_eq!(mobile_wakes.load(Ordering::SeqCst), 1);
    assert!(controller.drain_ui_tasks());
    assert_eq!(*mobile_status.lock().unwrap(), "from-worker-mobile");
}
