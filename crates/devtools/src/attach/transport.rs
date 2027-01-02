//! Cross-platform local Debug Mode IPC transport: Unix Domain Sockets (macOS/Linux) and
//! Win32 Named Pipes (Windows), both supporting persistent multi-request attach sessions.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::doctor::UiDebugSnapshot;
use crate::mcp_inspector::{InspectorRpcState, handle_inspector_jsonrpc};
use crate::trace::TraceRecord;

pub(crate) struct ActiveClientGuard<'a>(&'a AtomicUsize);

impl<'a> ActiveClientGuard<'a> {
    pub(crate) fn enter(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self(counter)
    }
}

impl Drop for ActiveClientGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Optional callback forwarding non-inspector Agent Kernel MCP / JSON-RPC requests
/// (e.g. `observe`, `actions`, `invoke`, or `tools/call`) to the active child app process.
pub type KernelRpcForwarder = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Shared read-only inspection state passed to Unix Socket and Win32 Named Pipe attach servers.
#[derive(Clone)]
pub(crate) struct AttachServerContext {
    pub(crate) live_buffer: Arc<Mutex<VecDeque<TraceRecord>>>,
    pub(crate) snapshot_slot: Arc<Mutex<Option<UiDebugSnapshot>>>,
    pub(crate) highlight_slot: Arc<Mutex<Option<u64>>>,
    pub(crate) kernel_forwarder: Option<KernelRpcForwarder>,
    pub(crate) stop_flag: Arc<AtomicBool>,
    pub(crate) active_clients: Arc<AtomicUsize>,
}

fn should_forward_to_kernel(request_line: &str) -> bool {
    let Ok(val) = serde_json::from_str::<Value>(request_line) else {
        return false;
    };
    let Some(method) = val.get("method").and_then(Value::as_str) else {
        return false;
    };
    if matches!(
        method,
        "observe" | "actions" | "invoke" | "kernel/observe" | "kernel/actions" | "kernel/invoke"
    ) {
        return true;
    }
    if method == "tools/call" {
        let tool_name = val
            .get("params")
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        return !tool_name.starts_with("ironside_");
    }
    if method == "resources/read" {
        let uri = val
            .get("params")
            .and_then(|p| p.get("uri"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        return !uri.starts_with("ironside://debug/");
    }
    false
}

/// Serves multiple newline-delimited JSON-RPC / MCP requests over a single persistent stream.
pub(crate) fn serve_persistent_stream<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    ctx: &AttachServerContext,
) {
    let _guard = ActiveClientGuard::enter(&ctx.active_clients);
    let mut line = String::new();
    loop {
        if ctx.stop_flag.load(Ordering::SeqCst) {
            break;
        }
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                if line.trim().is_empty() {
                    continue;
                }
                if let Some(forwarder) = &ctx.kernel_forwarder
                    && should_forward_to_kernel(&line)
                    && let Some(forwarded) = forwarder(line.trim())
                {
                    if writeln!(writer, "{forwarded}").is_err() || writer.flush().is_err() {
                        break;
                    }
                    continue;
                }
                let records: Vec<TraceRecord> = ctx
                    .live_buffer
                    .lock()
                    .map(|b| b.iter().cloned().collect())
                    .unwrap_or_default();
                let state = InspectorRpcState::with_shared_slots(
                    records,
                    Arc::clone(&ctx.snapshot_slot),
                    Arc::clone(&ctx.highlight_slot),
                );
                let resp = handle_inspector_jsonrpc(&state, &line);
                if writeln!(writer, "{resp}").is_err() || writer.flush().is_err() {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
}

/// Persistent client connection to a live local Debug Mode endpoint (Unix Socket or Windows Named Pipe)
/// supporting multiple sequential JSON-RPC / MCP requests without reconnecting.
pub struct LocalAttachSession {
    #[cfg(unix)]
    reader: BufReader<std::os::unix::net::UnixStream>,
    #[cfg(unix)]
    writer: std::os::unix::net::UnixStream,
    #[cfg(windows)]
    reader: BufReader<std::fs::File>,
    #[cfg(windows)]
    writer: std::fs::File,
    #[cfg(not(any(unix, windows)))]
    _unsupported: (),
}

impl LocalAttachSession {
    /// Connects to a live local Debug Mode endpoint (`*.sock` on Unix or `\\.\pipe\ironside-*` on Windows).
    pub fn connect(endpoint: &str) -> Result<Self, String> {
        #[cfg(unix)]
        {
            use std::os::unix::net::UnixStream;
            use std::time::Duration;

            let stream = UnixStream::connect(endpoint)
                .map_err(|e| format!("failed to connect to {endpoint}: {e}"))?;
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let writer = stream
                .try_clone()
                .map_err(|e| format!("failed to clone unix stream: {e}"))?;
            Ok(Self {
                reader: BufReader::new(stream),
                writer,
            })
        }
        #[cfg(windows)]
        {
            use std::fs::OpenOptions;

            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(endpoint)
                .map_err(|e| format!("failed to connect to named pipe {endpoint}: {e}"))?;
            let writer = file
                .try_clone()
                .map_err(|e| format!("failed to clone named pipe handle: {e}"))?;
            Ok(Self {
                reader: BufReader::new(file),
                writer,
            })
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = endpoint;
            Err("local attach is only supported on Unix and Windows".to_string())
        }
    }

    /// Sends one JSON-RPC / MCP request line on this persistent session and reads the response.
    pub fn send_raw(&mut self, request_line: &str) -> Result<Value, String> {
        #[cfg(any(unix, windows))]
        {
            writeln!(self.writer, "{}", request_line.trim())
                .map_err(|e| format!("failed to send request: {e}"))?;
            self.writer
                .flush()
                .map_err(|e| format!("failed to flush request: {e}"))?;
            let mut line = String::new();
            self.reader
                .read_line(&mut line)
                .map_err(|e| format!("failed to read response: {e}"))?;
            serde_json::from_str(&line).map_err(|e| format!("invalid JSON response: {e}"))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = request_line;
            Err("local attach is only supported on Unix and Windows".to_string())
        }
    }

    /// Sends a JSON-RPC method call with `params` over this persistent session.
    pub fn query(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });
        let line =
            serde_json::to_string(&req).map_err(|e| format!("failed to serialize request: {e}"))?;
        let resp = self.send_raw(&line)?;
        if let Some(err) = resp.get("error") {
            return Err(format!("inspector RPC error: {err}"));
        }
        Ok(resp.get("result").cloned().unwrap_or(Value::Null))
    }
}

#[cfg(unix)]
pub(crate) fn spawn_unix_server(
    endpoint: &str,
    ctx: AttachServerContext,
) -> (
    Option<std::path::PathBuf>,
    Option<std::thread::JoinHandle<()>>,
) {
    use std::fs;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;

    let path = PathBuf::from(endpoint);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else {
        return (None, None);
    };
    let _ = listener.set_nonblocking(true);

    let handle = std::thread::spawn(move || {
        while !ctx.stop_flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(100)));
                    let Ok(writer) = stream.try_clone() else {
                        continue;
                    };
                    let reader = BufReader::new(stream);
                    let worker_ctx = ctx.clone();
                    std::thread::spawn(move || {
                        serve_persistent_stream(reader, writer, &worker_ctx);
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    (Some(path), Some(handle))
}

#[cfg(windows)]
pub(crate) fn spawn_windows_pipe_server(
    endpoint: &str,
    ctx: AttachServerContext,
) -> Option<std::thread::JoinHandle<()>> {
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;
    use std::ptr;

    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_NOWAIT: u32 = 0x0000_0001;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const ERROR_PIPE_CONNECTED: u32 = 535;
    const ERROR_PIPE_LISTENING: u32 = 536;
    const INVALID_HANDLE_VALUE: isize = -1;

    #[allow(unsafe_code)]
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            lp_name: *const u16,
            dw_open_mode: u32,
            dw_pipe_mode: u32,
            n_max_instances: u32,
            n_out_buffer_size: u32,
            n_in_buffer_size: u32,
            n_default_time_out: u32,
            lp_security_attributes: *mut c_void,
        ) -> *mut c_void;
        fn ConnectNamedPipe(h_named_pipe: *mut c_void, lp_overlapped: *mut c_void) -> i32;
        fn DisconnectNamedPipe(h_named_pipe: *mut c_void) -> i32;
        fn SetNamedPipeHandleState(
            h_named_pipe: *mut c_void,
            lp_mode: *const u32,
            lp_max_collection_count: *const u32,
            lp_collect_data_timeout: *const u32,
        ) -> i32;
        fn GetLastError() -> u32;
    }

    let wide_name: Vec<u16> = endpoint.encode_utf16().chain(std::iter::once(0)).collect();

    let handle = std::thread::spawn(move || {
        while !ctx.stop_flag.load(Ordering::SeqCst) {
            #[allow(unsafe_code)]
            let pipe = unsafe {
                CreateNamedPipeW(
                    wide_name.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    65_536,
                    65_536,
                    0,
                    ptr::null_mut(),
                )
            };
            if pipe.is_null() || (pipe as isize) == INVALID_HANDLE_VALUE {
                break;
            }
            let mut connected = false;
            while !ctx.stop_flag.load(Ordering::SeqCst) {
                #[allow(unsafe_code)]
                let rc = unsafe { ConnectNamedPipe(pipe, ptr::null_mut()) };
                if rc != 0 {
                    connected = true;
                    break;
                }
                #[allow(unsafe_code)]
                let err = unsafe { GetLastError() };
                if err == ERROR_PIPE_CONNECTED {
                    connected = true;
                    break;
                }
                if err == ERROR_PIPE_LISTENING {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                }
                break;
            }
            if ctx.stop_flag.load(Ordering::SeqCst) || !connected {
                #[allow(unsafe_code)]
                unsafe {
                    if connected {
                        let _ = DisconnectNamedPipe(pipe);
                    }
                    drop(File::from_raw_handle(pipe));
                }
                break;
            }
            // Switch the connected instance back to blocking mode for standard synchronous I/O.
            let blocking_mode = PIPE_READMODE_BYTE | PIPE_WAIT;
            #[allow(unsafe_code)]
            unsafe {
                let _ = SetNamedPipeHandleState(pipe, &blocking_mode, ptr::null(), ptr::null());
            }
            // SAFETY: `pipe` is a valid, connected named pipe handle owned exclusively here.
            #[allow(unsafe_code)]
            let file = unsafe { File::from_raw_handle(pipe) };
            if let Ok(writer) = file.try_clone() {
                let reader = BufReader::new(file);
                let worker_ctx = ctx.clone();
                std::thread::spawn(move || {
                    serve_persistent_stream(reader, writer, &worker_ctx);
                });
            }
        }
    });

    Some(handle)
}
