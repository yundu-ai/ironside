//! Process-wide reentrant permit serializing CPU software Vulkan drivers (e.g. Mesa Lavapipe).
//!
//! Concurrent `VkDevice` creation/destruction and LLVM JIT shader compilation across threads
//! in `libvulkan_lvp.so` can SIGSEGV under headless Linux test runners. Hardware GPU adapters
//! (`device_type != DeviceType::Cpu`) release the permit immediately after adapter probing.

use std::sync::{Condvar, Mutex, OnceLock};
use std::thread::{self, ThreadId};

struct GuardState {
    owner: Option<(ThreadId, usize)>,
}

static SOFTWARE_DRIVER_GUARD: OnceLock<(Mutex<GuardState>, Condvar)> = OnceLock::new();

fn guard() -> &'static (Mutex<GuardState>, Condvar) {
    SOFTWARE_DRIVER_GUARD.get_or_init(|| (Mutex::new(GuardState { owner: None }), Condvar::new()))
}

/// `Send` permit that serializes software-driver `GpuRenderer` lifecycles across threads while
/// remaining reentrant on the acquiring thread.
pub(crate) struct SoftwareDriverPermit {
    owner: ThreadId,
}

impl SoftwareDriverPermit {
    pub(crate) fn acquire_for_probe() -> Option<Self> {
        cfg!(target_os = "linux").then(Self::acquire)
    }

    pub(crate) fn finalize_for_adapter(
        probe_permit: Option<Self>,
        adapter_info: &wgpu::AdapterInfo,
    ) -> Option<Self> {
        if adapter_info.device_type == wgpu::DeviceType::Cpu {
            probe_permit.or_else(|| Some(Self::acquire()))
        } else {
            drop(probe_permit);
            None
        }
    }

    pub(crate) fn acquire() -> Self {
        let me = thread::current().id();
        let (lock, cv) = guard();
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            match state.owner {
                None => {
                    state.owner = Some((me, 1));
                    return Self { owner: me };
                }
                Some((id, count)) if id == me => {
                    state.owner = Some((me, count + 1));
                    return Self { owner: me };
                }
                Some(_) => {
                    state = cv.wait(state).unwrap_or_else(|e| e.into_inner());
                }
            }
        }
    }
}

impl Drop for SoftwareDriverPermit {
    fn drop(&mut self) {
        let (lock, cv) = guard();
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, count)) = state.owner
            && id == self.owner
        {
            if count <= 1 {
                state.owner = None;
                cv.notify_all();
            } else {
                state.owner = Some((id, count - 1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SoftwareDriverPermit;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    #[test]
    fn reentrant_on_same_thread_and_exclusive_across_threads() {
        let p1 = SoftwareDriverPermit::acquire();
        let p2 = SoftwareDriverPermit::acquire();

        let entered = Arc::new(AtomicUsize::new(0));
        let entered_bg = Arc::clone(&entered);
        let handle = thread::spawn(move || {
            let _bg = SoftwareDriverPermit::acquire();
            entered_bg.fetch_add(1, Ordering::SeqCst);
        });

        thread::yield_now();
        assert_eq!(entered.load(Ordering::SeqCst), 0);
        drop(p2);
        thread::yield_now();
        assert_eq!(entered.load(Ordering::SeqCst), 0);
        drop(p1);

        handle.join().expect("worker joined");
        assert_eq!(entered.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn permit_can_be_dropped_on_another_thread() {
        let p = SoftwareDriverPermit::acquire();
        thread::spawn(move || drop(p))
            .join()
            .expect("drop thread joined");
        let _reacquired = SoftwareDriverPermit::acquire();
    }
}
