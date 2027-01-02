//! `.ironside-trace` NDJSON recording/export, terminal pretty sink, and read-only Revision time-travel.

pub mod recorder;
pub mod sink;
pub mod time_travel;

pub use recorder::{
    LayerSummary, TraceRecord, TraceRecorder, debug_value_to_json, export_chrome_trace_json,
    layer_tid, read_trace_ndjson, read_trace_ndjson_file, summarize_trace, write_trace_ndjson,
};
pub use sink::{TerminalPrettySink, format_debug_event};
pub use time_travel::{TimeTravelReplayer, TimeTravelSnapshot};
