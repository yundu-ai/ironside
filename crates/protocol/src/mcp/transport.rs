use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use ironside_kernel::KernelChangeEvent;
use serde_json::Value;

use crate::jsonrpc::{
    ERR_INVALID_REQUEST, ERR_PARSE_ERROR, JsonRpcRequest, JsonRpcResponse, read_json_line,
    write_json_line,
};

use super::server::McpServerAdapter;

/// Maximum number of kernel change events buffered per MCP transport before the oldest
/// unprocessed event is evicted to prevent unbounded memory growth under burst load.
pub const MAX_PENDING_MCP_EVENTS: usize = 1024;

#[cfg(not(target_arch = "wasm32"))]
const MAX_WAKE_CHANNEL_CAPACITY: usize = 256;

#[cfg(not(target_arch = "wasm32"))]
const PUSH_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Bounded FIFO queue for pending [`KernelChangeEvent`] notifications.
///
/// When the queue reaches `capacity`, the oldest queued event is deterministically evicted
/// and [`BoundedEventQueue::dropped_events`] is incremented so burst load never causes OOM.
pub struct BoundedEventQueue {
    capacity: usize,
    events: Mutex<VecDeque<KernelChangeEvent>>,
    dropped: AtomicU64,
}

impl BoundedEventQueue {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            events: Mutex::new(VecDeque::with_capacity(
                capacity.min(MAX_PENDING_MCP_EVENTS),
            )),
            dropped: AtomicU64::new(0),
        }
    }

    pub fn push(&self, event: KernelChangeEvent) {
        if self.capacity == 0 {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        if let Ok(mut queue) = self.events.lock() {
            if queue.len() >= self.capacity {
                queue.pop_front();
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
            queue.push_back(event);
        }
    }

    pub fn drain_all(&self) -> io::Result<Vec<KernelChangeEvent>> {
        let mut queue = self
            .events
            .lock()
            .map_err(|_| io::Error::other("event queue mutex poisoned"))?;
        if queue.is_empty() {
            return Ok(Vec::new());
        }
        Ok(queue.drain(..).collect())
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.events.lock().map(|q| q.len()).unwrap_or(0)
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[cfg(test)]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns the cumulative number of oldest events evicted due to queue backpressure.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn dropped_events(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

#[cfg(not(target_arch = "wasm32"))]
enum WakeSignal {
    Line(io::Result<Option<String>>),
    KernelEvent,
}

fn dispatch_raw_line(adapter: &mut McpServerAdapter, raw_line: &str) -> Option<JsonRpcResponse> {
    match serde_json::from_str::<Value>(raw_line) {
        Err(err) => Some(JsonRpcResponse::err(
            Value::Null,
            ERR_PARSE_ERROR,
            format!("JSON-RPC parse error: {err}"),
            None,
        )),
        Ok(raw_val) => {
            let raw_id = raw_val.get("id").cloned().unwrap_or(Value::Null);
            match serde_json::from_value::<JsonRpcRequest>(raw_val) {
                Ok(req) => adapter.handle_request(req),
                Err(err) => Some(JsonRpcResponse::err(
                    raw_id,
                    ERR_INVALID_REQUEST,
                    format!("invalid JSON-RPC 2.0 request object: {err}"),
                    None,
                )),
            }
        }
    }
}

/// Runs the MCP JSON-RPC 2.0 server loop synchronously over an abstract duplex stream, flushing
/// subscribed resource-update notifications between frames. Works on all targets including `wasm32`.
pub fn serve_stream<R, W>(
    adapter: &mut McpServerAdapter,
    mut reader: R,
    writer: W,
) -> io::Result<()>
where
    R: BufRead,
    W: Write + Send + 'static,
{
    let shared_writer = Arc::new(Mutex::new(writer));
    let pending_events = Arc::new(BoundedEventQueue::new(MAX_PENDING_MCP_EVENTS));
    let event_sink = Arc::clone(&pending_events);

    let _sub = adapter.kernel().subscribe(move |event| {
        event_sink.push(event.clone());
    });

    while let Some(raw_line) = read_json_line(&mut reader)? {
        flush_pending_notifications(adapter, &pending_events, &shared_writer)?;

        if let Some(resp) = dispatch_raw_line(adapter, &raw_line) {
            let mut guard = shared_writer
                .lock()
                .map_err(|_| io::Error::other("writer mutex poisoned"))?;
            write_json_line(&mut *guard, &resp)?;
        }

        flush_pending_notifications(adapter, &pending_events, &shared_writer)?;
    }

    flush_pending_notifications(adapter, &pending_events, &shared_writer)?;
    Ok(())
}

/// Runs the MCP JSON-RPC 2.0 server loop with a dedicated reader thread so subscribed
/// `notifications/resources/updated` frames are flushed promptly to `writer` even while the
/// client stays idle waiting on the stream without sending another request or EOF.
#[cfg(not(target_arch = "wasm32"))]
pub fn serve_stream_with_push<R, W>(
    adapter: &mut McpServerAdapter,
    mut reader: R,
    mut writer: W,
) -> io::Result<()>
where
    R: BufRead + Send + 'static,
    W: Write,
{
    let pending_events = Arc::new(BoundedEventQueue::new(MAX_PENDING_MCP_EVENTS));
    let (wake_tx, wake_rx) = mpsc::sync_channel::<WakeSignal>(MAX_WAKE_CHANNEL_CAPACITY);

    let event_sink = Arc::clone(&pending_events);
    let kernel_wake = wake_tx.clone();
    let _sub = adapter.kernel().subscribe(move |event| {
        event_sink.push(event.clone());
        let _ = kernel_wake.try_send(WakeSignal::KernelEvent);
    });

    let reader_wake = wake_tx;
    let reader_thread = std::thread::Builder::new()
        .name("ironside-mcp-reader".to_string())
        .spawn(move || {
            loop {
                match read_json_line(&mut reader) {
                    Ok(Some(line)) => {
                        if reader_wake.send(WakeSignal::Line(Ok(Some(line)))).is_err() {
                            break;
                        }
                    }
                    Ok(None) => {
                        let _ = reader_wake.send(WakeSignal::Line(Ok(None)));
                        break;
                    }
                    Err(err) => {
                        let _ = reader_wake.send(WakeSignal::Line(Err(err)));
                        break;
                    }
                }
            }
        })?;

    loop {
        match wake_rx.recv_timeout(PUSH_POLL_INTERVAL) {
            Ok(WakeSignal::KernelEvent) | Err(mpsc::RecvTimeoutError::Timeout) => {
                flush_pending_to_writer(adapter, &pending_events, &mut writer)?;
            }
            Ok(WakeSignal::Line(Ok(Some(raw_line)))) => {
                flush_pending_to_writer(adapter, &pending_events, &mut writer)?;
                if let Some(resp) = dispatch_raw_line(adapter, &raw_line) {
                    write_json_line(&mut writer, &resp)?;
                }
                flush_pending_to_writer(adapter, &pending_events, &mut writer)?;
            }
            Ok(WakeSignal::Line(Ok(None))) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                flush_pending_to_writer(adapter, &pending_events, &mut writer)?;
                break;
            }
            Ok(WakeSignal::Line(Err(err))) => {
                let _ = reader_thread.join();
                return Err(err);
            }
        }
    }

    let _ = reader_thread.join();
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn flush_pending_to_writer<W: Write>(
    adapter: &McpServerAdapter,
    pending_events: &BoundedEventQueue,
    writer: &mut W,
) -> io::Result<()> {
    let drained = pending_events.drain_all()?;
    for event in &drained {
        for note in adapter.notifications_for_change(event) {
            write_json_line(writer, &note)?;
        }
    }
    Ok(())
}

fn flush_pending_notifications<W: Write>(
    adapter: &McpServerAdapter,
    pending_events: &BoundedEventQueue,
    shared_writer: &Arc<Mutex<W>>,
) -> io::Result<()> {
    let drained = pending_events.drain_all()?;
    if drained.is_empty() {
        return Ok(());
    }
    let mut guard = shared_writer
        .lock()
        .map_err(|_| io::Error::other("writer mutex poisoned"))?;
    for event in &drained {
        for note in adapter.notifications_for_change(event) {
            write_json_line(&mut *guard, &note)?;
        }
    }
    Ok(())
}

pub fn serve_stdio(adapter: &mut McpServerAdapter) -> io::Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        serve_stream_with_push(adapter, BufReader::new(io::stdin()), io::stdout())
    }
    #[cfg(target_arch = "wasm32")]
    {
        let stdin = io::stdin();
        let stdout = io::stdout();
        serve_stream(adapter, BufReader::new(stdin.lock()), stdout)
    }
}

/// Binds a Unix domain socket at `socket_path` (replacing any existing file), accepts a single connection, and serves MCP over it.
#[cfg(unix)]
pub fn serve_unix_socket(
    adapter: &mut McpServerAdapter,
    socket_path: impl AsRef<std::path::Path>,
) -> io::Result<()> {
    use std::os::unix::net::UnixListener;

    let path = socket_path.as_ref();
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    let listener = UnixListener::bind(path)?;
    let (stream, _) = listener.accept()?;
    let reader = BufReader::new(stream.try_clone()?);
    serve_stream_with_push(adapter, reader, stream)
}

/// Creates a Win32 Named Pipe at `pipe_name` (for example `\\.\pipe\ironside-1234`), accepts a
/// client connection, and serves MCP over it using the same push-capable framing as Unix sockets.
#[cfg(windows)]
pub fn serve_named_pipe(adapter: &mut McpServerAdapter, pipe_name: &str) -> io::Result<()> {
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::windows::io::FromRawHandle;
    use std::ptr;

    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_BYTE: u32 = 0x0000_0000;
    const PIPE_READMODE_BYTE: u32 = 0x0000_0000;
    const PIPE_WAIT: u32 = 0x0000_0000;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;
    const ERROR_PIPE_CONNECTED: u32 = 535;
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
        fn GetLastError() -> u32;
    }

    let wide_name: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
    #[allow(unsafe_code)]
    let pipe = unsafe {
        CreateNamedPipeW(
            wide_name.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            65_536,
            65_536,
            0,
            ptr::null_mut(),
        )
    };
    if pipe.is_null() || (pipe as isize) == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    #[allow(unsafe_code)]
    let connected = unsafe {
        let rc = ConnectNamedPipe(pipe, ptr::null_mut());
        rc != 0 || GetLastError() == ERROR_PIPE_CONNECTED
    };
    if !connected {
        let err = io::Error::last_os_error();
        #[allow(unsafe_code)]
        unsafe {
            drop(File::from_raw_handle(pipe));
        }
        return Err(err);
    }
    // SAFETY: `pipe` is a valid, connected Win32 named pipe handle owned exclusively here.
    #[allow(unsafe_code)]
    let file = unsafe { File::from_raw_handle(pipe) };
    let writer = file.try_clone()?;
    serve_stream_with_push(adapter, BufReader::new(file), writer)
}

#[cfg(test)]
mod tests {
    use ironside_core::agent::Revision;

    use super::*;

    fn sample_event(rev: u64) -> KernelChangeEvent {
        KernelChangeEvent {
            revision: Revision(rev),
            patch: None,
            pending_approvals: 0,
        }
    }

    #[test]
    fn bounded_event_queue_evicts_oldest_under_burst_and_tracks_drops() {
        let queue = BoundedEventQueue::new(4);
        assert_eq!(queue.capacity(), 4);
        assert!(queue.is_empty());

        for rev in 1..=10 {
            queue.push(sample_event(rev));
        }

        assert_eq!(queue.len(), 4);
        assert_eq!(queue.dropped_events(), 6);

        let drained = queue.drain_all().expect("drain succeeds");
        let revisions: Vec<u64> = drained.iter().map(|e| e.revision.0).collect();
        assert_eq!(revisions, vec![7, 8, 9, 10]);
        assert!(queue.is_empty());

        // Subsequent bursts accumulate dropped count accurately without growing past capacity.
        for rev in 11..=16 {
            queue.push(sample_event(rev));
        }
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.dropped_events(), 8);
    }

    #[test]
    fn bounded_event_queue_handles_default_capacity_burst_and_zero_capacity() {
        let queue = BoundedEventQueue::new(MAX_PENDING_MCP_EVENTS);
        let burst = MAX_PENDING_MCP_EVENTS * 3 + 17;
        for rev in 0..burst as u64 {
            queue.push(sample_event(rev));
        }
        assert_eq!(queue.len(), MAX_PENDING_MCP_EVENTS);
        assert_eq!(
            queue.dropped_events(),
            (burst - MAX_PENDING_MCP_EVENTS) as u64
        );

        let zero = BoundedEventQueue::new(0);
        for rev in 0..5 {
            zero.push(sample_event(rev));
        }
        assert!(zero.is_empty());
        assert_eq!(zero.dropped_events(), 5);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn wake_sync_channel_applies_backpressure_without_blocking_kernel_callback() {
        let (tx, rx) = mpsc::sync_channel::<WakeSignal>(MAX_WAKE_CHANNEL_CAPACITY);
        let mut accepted = 0usize;
        let mut coalesced = 0usize;
        for _ in 0..(MAX_WAKE_CHANNEL_CAPACITY * 4) {
            match tx.try_send(WakeSignal::KernelEvent) {
                Ok(()) => accepted += 1,
                Err(mpsc::TrySendError::Full(_)) => coalesced += 1,
                Err(mpsc::TrySendError::Disconnected(_)) => panic!("unexpected disconnect"),
            }
        }
        assert_eq!(accepted, MAX_WAKE_CHANNEL_CAPACITY);
        assert_eq!(coalesced, MAX_WAKE_CHANNEL_CAPACITY * 3);
        drop(rx);
    }
}
