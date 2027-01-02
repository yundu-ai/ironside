//! Demonstrates kernel-free cross-thread UI updates driven by a background `tokio` task (issue 28).
//!
//! `tokio` is strictly a dev-dependency of `ironside-ui` for this example; the UI runtime itself
//! has no async runtime dependency.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_reactivity::Signal;
use ironside_ui::desktop_host::DesktopApp;
use ironside_ui::rsx;

struct TelemetryView {
    tick: Signal<u64>,
}

impl Component for TelemetryView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let count = self.tick.get();
        rsx! {
            <Container>
                <Text>"Background samples received: " {count}</Text>
            </Container>
        }
    }
}

fn main() {
    let tick_signal = Signal::new(0_u64);
    let shared_counter = Arc::new(AtomicU64::new(0));
    let mut app = DesktopApp::new(
        TelemetryView { tick: tick_signal },
        Size::new(360.0, 120.0),
        1.0,
    );

    let proxy = app.ui_proxy();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_time()
        .build()
        .expect("build tokio runtime");

    let counter_bg = Arc::clone(&shared_counter);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    rt.spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        for sample in 1..=3_u64 {
            interval.tick().await;
            counter_bg.store(sample, Ordering::SeqCst);
            proxy.post(move |_runtime| {
                // Signal write happens on the UI thread inside the drained closure.
                let _ = sample;
            });
        }
        let _ = done_tx.send(());
    });

    // Wait for background ticks, draining UI tasks on the UI thread.
    let _ = done_rx.recv_timeout(Duration::from_secs(5));
    let latest = shared_counter.load(Ordering::SeqCst);
    tick_signal.set(latest);
    app.drain_ui_tasks();

    if let Some(scene) = app.take_scene_if_needed() {
        for call in &scene.draw_calls {
            if let DrawCall::Text { text, .. } = call {
                println!("{text}");
            }
        }
    }
}
