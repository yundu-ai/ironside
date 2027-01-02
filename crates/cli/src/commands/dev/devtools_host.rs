//! Host-side local Web DevTools lifecycle wrapper for `is dev --devtools` / `--debug`.

use ironside_devtools::{DEVTOOLS_PANELS, DevToolsWebConfig, DevToolsWebServer};
use serde_json::{Value, json};

/// Starts a loopback-only [`DevToolsWebServer`] on `port` (`0` auto-assigns an ephemeral port).
pub(super) fn start_devtools_host(
    port: u16,
    preview_uri: Option<String>,
) -> Result<DevToolsWebServer, String> {
    DevToolsWebServer::start(DevToolsWebConfig {
        bind_addr: format!("127.0.0.1:{port}"),
        preview_uri,
    })
}

/// Formats the terminal startup banner pointing developers to the live Web DevTools URL.
pub(super) fn format_devtools_banner(server: &DevToolsWebServer) -> String {
    format!(
        "\n  Ironside Web DevTools (live hot-reload)\n  URL:    {}\n  Panels: {}\n\n",
        server.url(),
        DEVTOOLS_PANELS.join(" | ")
    )
}

/// Returns the structured JSON summary included in `is dev --json` output.
pub(super) fn devtools_json_summary(server: &DevToolsWebServer) -> Value {
    json!({
        "url": server.url(),
        "port": server.local_port(),
        "panels": DEVTOOLS_PANELS,
        "connected_clients": server.connected_clients(),
    })
}
