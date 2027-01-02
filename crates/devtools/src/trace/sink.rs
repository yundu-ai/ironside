//! Human-readable ANSI terminal [`DebugSink`] for local debugging.

use std::fmt::Write as _;
use std::io::{self, Write};

use ironside_debug::{DebugEvent, DebugLayer, DebugSeverity, DebugSink};

const ANSI_RESET: &str = "\x1b[0m";
const ANSI_DIM: &str = "\x1b[2m";
const ANSI_BOLD: &str = "\x1b[1m";

fn layer_ansi_color(layer: DebugLayer) -> &'static str {
    match layer {
        DebugLayer::Reactivity => "\x1b[36m", // Cyan
        DebugLayer::Core => "\x1b[37m",       // White
        DebugLayer::Kernel => "\x1b[34m",     // Blue
        DebugLayer::Engine => "\x1b[94m",     // Bright blue
        DebugLayer::Layout => "\x1b[33m",     // Yellow
        DebugLayer::Scene => "\x1b[93m",      // Bright yellow
        DebugLayer::Render => "\x1b[35m",     // Magenta
        DebugLayer::Platform => "\x1b[95m",   // Bright magenta
        DebugLayer::Widget => "\x1b[32m",     // Green
        DebugLayer::Protocol => "\x1b[96m",   // Bright cyan
        DebugLayer::Plugin => "\x1b[92m",     // Bright green
    }
}

fn severity_ansi_color(severity: DebugSeverity) -> &'static str {
    match severity {
        DebugSeverity::Trace => "\x1b[90m",
        DebugSeverity::Debug => "\x1b[37m",
        DebugSeverity::Info => "\x1b[32m",
        DebugSeverity::Warn => "\x1b[33m",
        DebugSeverity::Error => "\x1b[31m",
    }
}

fn append_fields(line: &mut String, event: &DebugEvent, ansi_color: bool) {
    if event.fields.is_empty() {
        return;
    }
    if ansi_color {
        line.push_str(&format!(" {ANSI_DIM}{{"));
    } else {
        line.push_str(" {");
    }
    for (idx, (key, val)) in event.fields.iter().enumerate() {
        if idx > 0 {
            line.push_str(", ");
        }
        let _ = write!(line, "{key}={val}");
    }
    if ansi_color {
        line.push_str(&format!("}}{ANSI_RESET}"));
    } else {
        line.push('}');
    }
}

/// Formats a single [`DebugEvent`] as an indented, frame/severity/layer-tagged line with optional ANSI colors.
pub fn format_debug_event(event: &DebugEvent, ansi_color: bool, indent: usize) -> String {
    let mut line = String::with_capacity(128 + event.target.len() + event.detail.len());
    for _ in 0..indent {
        line.push(' ');
    }

    let ms = event.timestamp_us / 1_000;
    let rem_us = event.timestamp_us % 1_000;
    let layer_tag = event.layer.as_str().to_ascii_uppercase();
    let severity_tag = event.severity.as_str().to_ascii_uppercase();

    if ansi_color {
        let layer_color = layer_ansi_color(event.layer);
        let sev_color = severity_ansi_color(event.severity);
        let _ = write!(
            line,
            "{ANSI_DIM}#{:<5} +{}.{:03}ms [frame#{}]{ANSI_RESET} {sev_color}[{:<5}]{ANSI_RESET} {layer_color}{ANSI_BOLD}[{:<10}]{ANSI_RESET} {:<14} {ANSI_BOLD}{}{ANSI_RESET}: {}",
            event.seq,
            ms,
            rem_us,
            event.frame_id,
            severity_tag,
            layer_tag,
            event.kind.as_str(),
            event.target,
            event.detail,
        );
        if let Some(dur_us) = event.duration_us {
            let _ = write!(line, " {ANSI_DIM}({dur_us}us){ANSI_RESET}");
        }
    } else {
        let _ = write!(
            line,
            "#{:<5} +{}.{:03}ms [frame#{}] [{:<5}] [{:<10}] {:<14} {}: {}",
            event.seq,
            ms,
            rem_us,
            event.frame_id,
            severity_tag,
            layer_tag,
            event.kind.as_str(),
            event.target,
            event.detail,
        );
        if let Some(dur_us) = event.duration_us {
            let _ = write!(line, " ({dur_us}us)");
        }
    }

    append_fields(&mut line, event, ansi_color);
    line
}

/// [`DebugSink`] that prints ANSI-colored, layer-tagged, indented diagnostic lines to any [`Write`].
pub struct TerminalPrettySink<W: Write = io::Stderr> {
    writer: W,
    ansi_color: bool,
    indent: usize,
}

impl TerminalPrettySink<io::Stderr> {
    /// Creates a sink writing colorized diagnostic logs to `stderr`.
    pub fn stderr() -> Self {
        Self::new(io::stderr())
    }
}

impl<W: Write> TerminalPrettySink<W> {
    /// Creates a sink writing to `writer` with ANSI colors enabled and zero base indentation.
    pub fn new(writer: W) -> Self {
        Self {
            writer,
            ansi_color: true,
            indent: 0,
        }
    }

    /// Enables or disables ANSI SGR color sequences.
    pub fn with_ansi_color(mut self, enabled: bool) -> Self {
        self.ansi_color = enabled;
        self
    }

    /// Sets the leading indentation in ASCII spaces for every logged event.
    pub fn with_indent(mut self, spaces: usize) -> Self {
        self.indent = spaces;
        self
    }

    pub fn writer(&self) -> &W {
        &self.writer
    }

    pub fn writer_mut(&mut self) -> &mut W {
        &mut self.writer
    }

    pub fn into_inner(self) -> W {
        self.writer
    }
}

impl<W: Write> DebugSink for TerminalPrettySink<W> {
    fn on_events(&mut self, events: &[DebugEvent]) {
        for event in events {
            let formatted = format_debug_event(event, self.ansi_color, self.indent);
            let _ = writeln!(self.writer, "{formatted}");
        }
        let _ = self.writer.flush();
    }
}
