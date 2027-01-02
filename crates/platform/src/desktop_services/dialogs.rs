//! Native desktop file & folder dialogs with main-thread-safe async scheduling (ADR-0027 §1).
//!
//! Uses `rfd::AsyncFileDialog` so macOS dispatches `NSOpenPanel`/`NSSavePanel` onto the AppKit
//! main queue via `dispatch2::run_on_main`, preventing background-thread AppKit exceptions while
//! keeping UI rendering non-blocking. On Linux (`xdg-portal` + `ashpd` with `tokio`), futures are
//! driven inside a dedicated single-threaded Tokio runtime so portal I/O always has an active
//! reactor.

use std::path::PathBuf;

#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
use std::future::Future;
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
use std::sync::{Arc, Condvar, Mutex};
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
use std::task::{Context, Poll, Wake, Waker};

/// Extension filter pair passed to native file open/save dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDialogFilter {
    pub name: String,
    pub extensions: Vec<String>,
}

impl FileDialogFilter {
    pub fn new(
        name: impl Into<String>,
        extensions: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            extensions: extensions.into_iter().map(Into::into).collect(),
        }
    }
}

/// Pure-data configuration for native open/save file and folder dialogs.
///
/// Intentionally `Send + 'static` without storing a raw OS parent window handle
/// (`RawWindowHandle` is `!Send` and tied to UI-thread window lifetimes). Dialogs launched from
/// this descriptor therefore present as detached application-level panels rather than
/// window-modal sheets; callers requiring parent-window attachment (macOS sheet, Win32 owner
/// `HWND`, or Wayland `xdg-foreign`) should construct and bind `rfd` directly on the UI thread
/// while borrowing the live parent window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileDialogRequest {
    pub title: Option<String>,
    pub default_file_name: Option<String>,
    pub default_directory: Option<PathBuf>,
    pub filters: Vec<FileDialogFilter>,
}

impl FileDialogRequest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn default_file_name(mut self, name: impl Into<String>) -> Self {
        self.default_file_name = Some(name.into());
        self
    }

    pub fn default_directory(mut self, dir: impl Into<PathBuf>) -> Self {
        self.default_directory = Some(dir.into());
        self
    }

    pub fn filter(mut self, filter: FileDialogFilter) -> Self {
        self.filters.push(filter);
        self
    }
}

#[cfg(all(
    feature = "desktop-dialogs",
    not(target_arch = "wasm32"),
    not(target_os = "linux")
))]
fn build_rfd_dialog(req: &FileDialogRequest) -> rfd::FileDialog {
    let mut dialog = rfd::FileDialog::new();
    if let Some(title) = &req.title {
        dialog = dialog.set_title(title);
    }
    if let Some(file_name) = &req.default_file_name {
        dialog = dialog.set_file_name(file_name);
    }
    if let Some(dir) = &req.default_directory {
        dialog = dialog.set_directory(dir);
    }
    for f in &req.filters {
        let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(&f.name, &exts);
    }
    dialog
}

#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
fn build_rfd_async_dialog(req: &FileDialogRequest) -> rfd::AsyncFileDialog {
    let mut dialog = rfd::AsyncFileDialog::new();
    if let Some(title) = &req.title {
        dialog = dialog.set_title(title);
    }
    if let Some(file_name) = &req.default_file_name {
        dialog = dialog.set_file_name(file_name);
    }
    if let Some(dir) = &req.default_directory {
        dialog = dialog.set_directory(dir);
    }
    for f in &req.filters {
        let exts: Vec<&str> = f.extensions.iter().map(String::as_str).collect();
        dialog = dialog.add_filter(&f.name, &exts);
    }
    dialog
}

/// Opens a native single-file chooser dialog synchronously on the UI thread.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn pick_file(req: &FileDialogRequest) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        drive_future_blocking(pick_file_future(req.clone()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        build_rfd_dialog(req).pick_file()
    }
}

/// Opens a native multi-file chooser dialog synchronously on the UI thread.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn pick_files(req: &FileDialogRequest) -> Option<Vec<PathBuf>> {
    #[cfg(target_os = "linux")]
    {
        drive_future_blocking(pick_files_future(req.clone()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        build_rfd_dialog(req).pick_files()
    }
}

/// Opens a native folder chooser dialog synchronously on the UI thread.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn pick_folder(req: &FileDialogRequest) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        drive_future_blocking(pick_folder_future(req.clone()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        build_rfd_dialog(req).pick_folder()
    }
}

/// Opens a native save-file chooser dialog synchronously on the UI thread.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn save_file(req: &FileDialogRequest) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        drive_future_blocking(save_file_future(req.clone()))
    }
    #[cfg(not(target_os = "linux"))]
    {
        build_rfd_dialog(req).save_file()
    }
}

/// Main-thread-safe async future opening a native single-file chooser (`rfd::AsyncFileDialog`).
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub async fn pick_file_future(req: FileDialogRequest) -> Option<PathBuf> {
    build_rfd_async_dialog(&req)
        .pick_file()
        .await
        .map(|h| h.path().to_path_buf())
}

/// Main-thread-safe async future opening a native multi-file chooser (`rfd::AsyncFileDialog`).
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub async fn pick_files_future(req: FileDialogRequest) -> Option<Vec<PathBuf>> {
    build_rfd_async_dialog(&req)
        .pick_files()
        .await
        .map(|handles| {
            handles
                .into_iter()
                .map(|h| h.path().to_path_buf())
                .collect()
        })
}

/// Main-thread-safe async future opening a native folder chooser (`rfd::AsyncFileDialog`).
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub async fn pick_folder_future(req: FileDialogRequest) -> Option<PathBuf> {
    build_rfd_async_dialog(&req)
        .pick_folder()
        .await
        .map(|h| h.path().to_path_buf())
}

/// Main-thread-safe async future opening a native save-file chooser (`rfd::AsyncFileDialog`).
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub async fn save_file_future(req: FileDialogRequest) -> Option<PathBuf> {
    build_rfd_async_dialog(&req)
        .save_file()
        .await
        .map(|h| h.path().to_path_buf())
}

#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
struct SignalWaker {
    ready: Mutex<bool>,
    cv: Condvar,
}

#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
impl Wake for SignalWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let mut ready = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        *ready = true;
        self.cv.notify_one();
    }
}

#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub(super) fn drive_future_with_condvar<F: Future>(future: F) -> F::Output {
    let signal = Arc::new(SignalWaker {
        ready: Mutex::new(false),
        cv: Condvar::new(),
    });
    let waker = Waker::from(Arc::clone(&signal));
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(future);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => {
                let mut ready = signal.ready.lock().unwrap_or_else(|e| e.into_inner());
                while !*ready {
                    ready = signal.cv.wait(ready).unwrap_or_else(|e| e.into_inner());
                }
                *ready = false;
            }
        }
    }
}

#[cfg(all(feature = "desktop-dialogs", target_os = "linux"))]
pub(super) fn drive_future_blocking<F: Future>(future: F) -> F::Output {
    // `rfd`'s Linux `xdg-portal` + `tokio` backend drives `ashpd`/`zbus` I/O through Tokio's
    // reactor; running on a bare waker without a reactor panics with `there is no reactor running`.
    if tokio::runtime::Handle::try_current().is_err()
        && let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
    {
        return rt.block_on(future);
    }
    drive_future_with_condvar(future)
}

#[cfg(all(
    feature = "desktop-dialogs",
    not(target_arch = "wasm32"),
    not(target_os = "linux")
))]
pub(super) fn drive_future_blocking<F: Future>(future: F) -> F::Output {
    drive_future_with_condvar(future)
}

/// Spawns a lightweight waiter thread driving an `rfd::AsyncFileDialog` future.
///
/// On macOS `AsyncFileDialog` schedules the AppKit panel onto the main queue via `run_on_main`,
/// keeping both UI rendering non-blocking and AppKit main-thread rules strictly satisfied. If
/// spawning the waiter thread fails, logs the error and falls back synchronously via `fallback`.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
fn spawn_async_dialog<F, T>(
    future: F,
    fallback: impl FnOnce() -> T,
    on_complete: impl FnOnce(T) + Send + 'static,
) where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let callback = Arc::new(Mutex::new(Some(on_complete)));
    let thread_callback = Arc::clone(&callback);
    let spawned = std::thread::Builder::new()
        .name("ironside-async-file-dialog".into())
        .spawn(move || {
            let output = drive_future_blocking(future);
            if let Some(cb) = thread_callback
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            {
                cb(output);
            }
        });
    if let Err(err) = spawned {
        eprintln!(
            "ironside-platform: failed to spawn async file dialog thread ({err}); falling back to synchronous dialog"
        );
        if let Some(cb) = callback.lock().unwrap_or_else(|e| e.into_inner()).take() {
            cb(fallback());
        }
    }
}

/// Opens a native single-file chooser dialog asynchronously without blocking UI rendering or
/// violating macOS AppKit main-thread invariants.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn pick_file_async(
    req: FileDialogRequest,
    on_complete: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let fallback_req = req.clone();
    spawn_async_dialog(
        pick_file_future(req),
        move || pick_file(&fallback_req),
        on_complete,
    );
}

/// Opens a native multi-file chooser dialog asynchronously without blocking UI rendering.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn pick_files_async(
    req: FileDialogRequest,
    on_complete: impl FnOnce(Option<Vec<PathBuf>>) + Send + 'static,
) {
    let fallback_req = req.clone();
    spawn_async_dialog(
        pick_files_future(req),
        move || pick_files(&fallback_req),
        on_complete,
    );
}

/// Opens a native folder chooser dialog asynchronously without blocking UI rendering.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn pick_folder_async(
    req: FileDialogRequest,
    on_complete: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let fallback_req = req.clone();
    spawn_async_dialog(
        pick_folder_future(req),
        move || pick_folder(&fallback_req),
        on_complete,
    );
}

/// Opens a native save-file chooser dialog asynchronously without blocking UI rendering.
#[cfg(all(feature = "desktop-dialogs", not(target_arch = "wasm32")))]
pub fn save_file_async(
    req: FileDialogRequest,
    on_complete: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
    let fallback_req = req.clone();
    spawn_async_dialog(
        save_file_future(req),
        move || save_file(&fallback_req),
        on_complete,
    );
}
