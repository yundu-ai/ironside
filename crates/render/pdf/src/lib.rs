//! Optional Layer-4 pure-Rust searchable vector PDF 1.4 renderer and native OS print bridge
//! consuming paginated [`ironside_core::scene::RenderScene`] frames directly (ADR-0039 §3).
//!
//! **Stability Tier:** Tier 3 (Evolving Layer-4 Backend — opt-in, zero lateral Layer-4
//! dependencies, and excluded from default `ironside-ui` dependency trees).

pub mod encoder;
pub mod print;

pub use encoder::{
    MemoryImageProvider, PdfDocumentBytes, PdfDocumentMeta, PdfImageData, PdfImageEncoding,
    PdfImageProvider, PdfPageSpec, PdfRenderer,
};
pub use print::{
    MockPrintBridge, NativePrintBridge, PrintJobSpec, PrintMediaSize, PrintOutcome,
    SystemPrintBridge,
};
