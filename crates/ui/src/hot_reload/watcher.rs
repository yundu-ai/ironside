//! Pure-`std` file change stamping and background polling notifier (`<= 50ms` budget).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use super::fnv1a64;

/// Default polling interval (`20ms`), comfortably inside the `<= 50ms` Level 1 refresh budget.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Maximum recommended Level 1 polling interval (`50ms`) per ADR-0038 §2.
pub const MAX_POLL_INTERVAL_BUDGET: Duration = Duration::from_millis(50);

#[derive(Debug, Clone)]
pub(crate) struct FileStamp {
    pub(crate) mtime: Option<SystemTime>,
    pub(crate) len: u64,
    pub(crate) content_hash: u64,
}

pub(crate) fn clamp_poll_interval(interval: Duration) -> Duration {
    interval.clamp(Duration::from_millis(1), MAX_POLL_INTERVAL_BUDGET)
}

pub(crate) fn read_if_changed(
    path: &Path,
    previous: Option<&FileStamp>,
) -> Result<Option<(Vec<u8>, FileStamp)>, String> {
    let meta =
        fs::metadata(path).map_err(|e| format!("failed to stat `{}`: {e}", path.display()))?;
    let mtime = meta.modified().ok();
    let len = meta.len();
    let bytes = fs::read(path).map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let content_hash = fnv1a64(&bytes);
    if let Some(prev) = previous
        && prev.content_hash == content_hash
        && prev.len == len
        && prev.mtime == mtime
    {
        return Ok(None);
    }
    Ok(Some((
        bytes,
        FileStamp {
            mtime,
            len,
            content_hash,
        },
    )))
}

/// Background file poller that wakes the UI thread when watched files change without moving
/// `!Send` reactive `Signal`s across threads.
pub struct FilePollWatcher {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FilePollWatcher {
    pub fn spawn(
        paths: Vec<PathBuf>,
        interval: Duration,
        on_change: impl Fn() + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let sleep_step = clamp_poll_interval(interval);

        let handle = thread::spawn(move || {
            let mut stamps: Vec<Option<FileStamp>> = paths
                .iter()
                .map(|p| read_if_changed(p, None).ok().flatten().map(|(_, s)| s))
                .collect();

            while !stop_flag.load(Ordering::Relaxed) {
                thread::sleep(sleep_step);
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                let mut changed = false;
                for (path, slot) in paths.iter().zip(stamps.iter_mut()) {
                    if let Ok(Some((_, next_stamp))) = read_if_changed(path, slot.as_ref()) {
                        *slot = Some(next_stamp);
                        changed = true;
                    }
                }
                if changed {
                    on_change();
                }
            }
        });

        Self {
            stop,
            handle: Some(handle),
        }
    }

    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FilePollWatcher {
    fn drop(&mut self) {
        self.stop_inner();
    }
}
