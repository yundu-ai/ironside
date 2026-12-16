use std::io::{self, BufRead, BufReader, Write};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::jsonrpc::{
    ERR_INVALID_REQUEST, ERR_PARSE_ERROR, JsonRpcRequest, JsonRpcResponse, read_json_line,
    write_json_line,
};

use super::server::McpServerAdapter;

/// Runs the MCP JSON-RPC 2.0 server loop over an abstract duplex stream, flushing subscribed resource-update notifications between frames.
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
    let pending_events: Arc<Mutex<Vec<ironside_kernel::KernelChangeEvent>>> =
        Arc::new(Mutex::new(Vec::new()));
    let event_sink = Arc::clone(&pending_events);

    let _sub = adapter.kernel().subscribe(move |event| {
        if let Ok(mut queue) = event_sink.lock() {
            queue.push(event.clone());
        }
    });

    while let Some(raw_line) = read_json_line(&mut reader)? {
        flush_pending_notifications(adapter, &pending_events, &shared_writer)?;

        let response = match serde_json::from_str::<Value>(&raw_line) {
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
        };

        if let Some(resp) = response {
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

fn flush_pending_notifications<W: Write>(
    adapter: &McpServerAdapter,
    pending_events: &Arc<Mutex<Vec<ironside_kernel::KernelChangeEvent>>>,
    shared_writer: &Arc<Mutex<W>>,
) -> io::Result<()> {
    let drained: Vec<_> = {
        let mut queue = pending_events
            .lock()
            .map_err(|_| io::Error::other("event queue mutex poisoned"))?;
        std::mem::take(&mut *queue)
    };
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
    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_stream(adapter, BufReader::new(stdin.lock()), stdout)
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
    serve_stream(adapter, reader, stream)
}
