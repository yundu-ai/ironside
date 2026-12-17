/// Result of reading text from a [`Clipboard`] implementation.
///
/// Browser hosts cannot synchronously read the system clipboard; they return [`Self::Deferred`]
/// and deliver the pasted text shortly afterward via `ImeEventKind::Commit` (ADR-0016 §3,
/// ADR-0018 §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardText {
    Ready(Option<String>),
    Deferred,
}

/// Platform-agnostic clipboard seam injected by hosts or tests into the runtime.
pub trait Clipboard {
    fn read_text(&self) -> ClipboardText;
    fn write_text(&self, text: &str);
}
