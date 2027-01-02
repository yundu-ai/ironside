//! Thread-safe UI update proxy decoupled from `AgentKernel` (issue 28, ADR-0018 §3).
//!
//! Works identically on native multi-threaded hosts and single-threaded wasm targets without
//! spawning threads.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::Runtime;

/// Boxed UI-thread closure executed against `&mut Runtime`.
pub type UiTask = Box<dyn FnOnce(&mut Runtime) + Send + 'static>;

/// Host-provided wakeup callback invoked whenever a task is posted to [`UiProxy`].
pub type WakeCallback = Arc<dyn Fn() + Send + Sync>;

struct SharedQueue {
    tasks: Mutex<VecDeque<UiTask>>,
    wakeup: Mutex<Option<WakeCallback>>,
}

/// `Send + Sync + Clone` proxy that posts closures or typed messages onto the UI thread and wakes
/// the host event loop.
#[derive(Clone)]
pub struct UiProxy {
    shared: Arc<SharedQueue>,
}

/// UI-thread consumer paired with [`UiProxy`].
pub struct UiTaskQueue {
    shared: Arc<SharedQueue>,
}

/// Creates a connected `(UiProxy, UiTaskQueue)` pair.
pub fn ui_channel() -> (UiProxy, UiTaskQueue) {
    let shared = Arc::new(SharedQueue {
        tasks: Mutex::new(VecDeque::new()),
        wakeup: Mutex::new(None),
    });
    (
        UiProxy {
            shared: Arc::clone(&shared),
        },
        UiTaskQueue { shared },
    )
}

impl UiProxy {
    /// Posts a closure to run on the UI thread against `&mut Runtime` and wakes the host.
    pub fn post(&self, task: impl FnOnce(&mut Runtime) + Send + 'static) {
        if let Ok(mut queue) = self.shared.tasks.lock() {
            queue.push_back(Box::new(task));
        }
        self.trigger_wakeup();
    }

    /// Posts a typed message paired with its UI-thread handler and wakes the host.
    pub fn post_message<M: Send + 'static>(
        &self,
        message: M,
        handler: impl FnOnce(M, &mut Runtime) + Send + 'static,
    ) {
        self.post(move |rt| handler(message, rt));
    }

    /// Installs or replaces the host wakeup callback invoked on every `post`.
    pub fn set_wakeup(&self, wakeup: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.shared.wakeup.lock() {
            *slot = Some(Arc::new(wakeup));
        }
    }

    /// Clears the installed host wakeup callback.
    pub fn clear_wakeup(&self) {
        if let Ok(mut slot) = self.shared.wakeup.lock() {
            *slot = None;
        }
    }

    /// Returns `true` when at least one queued task awaits UI-thread draining.
    pub fn has_pending(&self) -> bool {
        self.shared
            .tasks
            .lock()
            .map(|q| !q.is_empty())
            .unwrap_or(false)
    }

    fn trigger_wakeup(&self) {
        let cb = self.shared.wakeup.lock().ok().and_then(|g| g.clone());
        if let Some(wakeup) = cb {
            wakeup();
        }
    }
}

impl UiTaskQueue {
    /// Drains all currently queued tasks on the UI thread, running `runtime.update()` if any task
    /// executed. Returns the number of executed tasks.
    pub fn drain_into(&self, runtime: &mut Runtime) -> usize {
        let drained: Vec<UiTask> = match self.shared.tasks.lock() {
            Ok(mut queue) => queue.drain(..).collect(),
            Err(_) => return 0,
        };
        let count = drained.len();
        if count > 0 {
            ironside_reactivity::batch(|| {
                for task in drained {
                    task(runtime);
                }
            });
            runtime.update();
        }
        count
    }

    pub fn has_pending(&self) -> bool {
        self.shared
            .tasks
            .lock()
            .map(|q| !q.is_empty())
            .unwrap_or(false)
    }
}
