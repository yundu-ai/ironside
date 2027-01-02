//! Native OS print bridge seam consuming vector PDF output (ADR-0039 §3).

mod system;

#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex};

use crate::encoder::PdfDocumentBytes;

pub use system::SystemPrintBridge;

/// Standard or custom physical paper media size forwarded to OS print spoolers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintMediaSize {
    A4,
    Letter,
    Legal,
    Custom { width_mm: u16, height_mm: u16 },
}

impl PrintMediaSize {
    /// Returns the CUPS `media=<value>` option token.
    pub fn cups_media_option(&self) -> Result<String, String> {
        match *self {
            Self::A4 => Ok("A4".to_string()),
            Self::Letter => Ok("Letter".to_string()),
            Self::Legal => Ok("Legal".to_string()),
            Self::Custom {
                width_mm,
                height_mm,
            } => {
                if width_mm == 0 || height_mm == 0 {
                    return Err("custom print media dimensions must be non-zero".to_string());
                }
                Ok(format!("Custom.{width_mm}x{height_mm}mm"))
            }
        }
    }
}

/// Metadata for a native OS print job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintJobSpec {
    pub job_name: String,
    pub copies: u16,
    pub duplex: bool,
    pub printer_name: Option<String>,
    pub media_size: Option<PrintMediaSize>,
}

impl PrintJobSpec {
    pub fn new(job_name: impl Into<String>) -> Self {
        Self {
            job_name: job_name.into(),
            copies: 1,
            duplex: false,
            printer_name: None,
            media_size: None,
        }
    }

    pub fn with_copies(mut self, copies: u16) -> Self {
        self.copies = copies;
        self
    }

    pub fn with_duplex(mut self, duplex: bool) -> Self {
        self.duplex = duplex;
        self
    }

    pub fn with_printer(mut self, printer_name: impl Into<String>) -> Self {
        self.printer_name = Some(printer_name.into());
        self
    }

    pub fn with_media_size(mut self, media_size: PrintMediaSize) -> Self {
        self.media_size = Some(media_size);
        self
    }
}

/// Result returned by a [`NativePrintBridge`] implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrintOutcome {
    Submitted {
        job_id: String,
        pages: usize,
        bytes: usize,
    },
    Cancelled,
}

/// Platform-agnostic print submission bridge allowing desktop/mobile hosts to route generated
/// searchable vector PDFs into macOS/Linux CUPS or Windows Win32 print queues without leaking
/// heavy OS SDKs into Layer 4.
pub trait NativePrintBridge: Send + Sync {
    fn submit_pdf(
        &self,
        spec: &PrintJobSpec,
        pdf: &PdfDocumentBytes,
    ) -> Result<PrintOutcome, String>;
}

/// Deterministic headless in-memory print bridge for offline tests and previews.
#[derive(Debug, Default, Clone)]
pub struct MockPrintBridge {
    submitted: Arc<Mutex<Vec<(PrintJobSpec, usize, usize)>>>,
    cancel_next: Arc<Mutex<bool>>,
}

impl MockPrintBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_cancel_next(&self, cancel: bool) {
        if let Ok(mut guard) = self.cancel_next.lock() {
            *guard = cancel;
        }
    }

    pub fn submitted_jobs(&self) -> Vec<(PrintJobSpec, usize, usize)> {
        self.submitted.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl NativePrintBridge for MockPrintBridge {
    fn submit_pdf(
        &self,
        spec: &PrintJobSpec,
        pdf: &PdfDocumentBytes,
    ) -> Result<PrintOutcome, String> {
        validate_pdf_bytes(pdf)?;
        if self.cancel_next.lock().is_ok_and(|g| *g) {
            return Ok(PrintOutcome::Cancelled);
        }
        let mut guard = self
            .submitted
            .lock()
            .map_err(|_| "print bridge mutex poisoned".to_string())?;
        let seq = guard.len() + 1;
        guard.push((spec.clone(), pdf.page_count, pdf.bytes.len()));
        Ok(PrintOutcome::Submitted {
            job_id: format!("mock-print-{seq}"),
            pages: pdf.page_count,
            bytes: pdf.bytes.len(),
        })
    }
}

/// Validates PDF structure before handing bytes to any OS print spooler.
pub(super) fn validate_pdf_bytes(pdf: &PdfDocumentBytes) -> Result<(), String> {
    if pdf.page_count == 0 || pdf.bytes.is_empty() {
        return Err("cannot print an empty PDF document".to_string());
    }
    if !pdf.bytes.starts_with(b"%PDF-1.") {
        return Err("invalid PDF header submitted to print bridge".to_string());
    }
    let tail_start = pdf.bytes.len().saturating_sub(64);
    if !pdf.bytes[tail_start..].windows(5).any(|w| w == b"%%EOF") {
        return Err("malformed PDF missing %%EOF trailer".to_string());
    }
    Ok(())
}

/// Validates print job fields to prevent option/control-character injection.
pub(super) fn validate_job_spec(spec: &PrintJobSpec) -> Result<(), String> {
    if spec.copies == 0 {
        return Err("print job copies must be at least 1".to_string());
    }
    if has_forbidden_control_chars(&spec.job_name) {
        return Err("print job name contains forbidden control characters".to_string());
    }
    if let Some(printer) = &spec.printer_name {
        if printer.trim().is_empty() {
            return Err("printer name must not be blank".to_string());
        }
        if printer.starts_with('-') {
            return Err("printer name must not start with '-'".to_string());
        }
        if has_forbidden_control_chars(printer) {
            return Err("printer name contains forbidden control characters".to_string());
        }
    }
    if let Some(media) = &spec.media_size {
        let _ = media.cups_media_option()?;
    }
    Ok(())
}

fn has_forbidden_control_chars(s: &str) -> bool {
    s.chars()
        .any(|c| c == '\0' || c == '\r' || c == '\n' || c.is_control())
}
