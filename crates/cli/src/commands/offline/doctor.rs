use std::io::Write;
use std::path::PathBuf;

use ironside_devtools::cli_commands::registry_for;
use ironside_protocol::mcp::{MCP_PROTOCOL_VERSION, MCP_SUPPORTED_VERSIONS};
use ironside_protocol::schema::{SCHEMA_DRAFT_2020_12, export_core_schemas};
use serde_json::json;

use crate::cli::output::{IoContext, no_color_enabled};

pub fn run<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let registry = registry_for(discovery_dir);
    let discovery_path = registry.dir().display().to_string();
    let discovered_apps = registry.list().unwrap_or_default();
    let schemas = export_core_schemas();
    let http_feature = cfg!(feature = "http");

    let data = json!({
        "status": "ok",
        "binary": "is",
        "cli_version": env!("CARGO_PKG_VERSION"),
        "mcp_protocol_version": MCP_PROTOCOL_VERSION,
        "mcp_supported_versions": MCP_SUPPORTED_VERSIONS,
        "schema_draft": SCHEMA_DRAFT_2020_12,
        "core_schema_count": schemas.len(),
        "http_transport_enabled": http_feature,
        "no_color": no_color_enabled(),
        "auth_required": false,
        "offline_ready": true,
        "readiness_model": ["buildable", "packageable", "device_ready"],
        "supported_targets": [
            "desktop", "macos", "linux", "windows", "ios", "android", "harmonyos", "esp32", "embedded"
        ],
        "discovery": {
            "dir": discovery_path,
            "live_app_count": discovered_apps.len(),
        }
    });

    let human = format!(
        "Ironside CLI (`is`) v{}\n\
         - Status: ok (offline ready, no auth required)\n\
         - MCP protocol: {} (supported: {})\n\
         - JSON Schema: {} ({} core schemas)\n\
         - Streamable HTTP transport: {}\n\
         - Discovery dir: {} ({} live app(s))\n\
         - Target diagnostics: use `is doctor --target <desktop|ios|android|harmonyos|esp32>` for buildable / packageable / device_ready checks\n",
        env!("CARGO_PKG_VERSION"),
        MCP_PROTOCOL_VERSION,
        MCP_SUPPORTED_VERSIONS.join(", "),
        SCHEMA_DRAFT_2020_12,
        schemas.len(),
        if http_feature { "enabled" } else { "disabled" },
        discovery_path,
        discovered_apps.len(),
    );

    ctx.succeed("doctor", data, &human)
}
