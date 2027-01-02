//! Production desktop OS print bridge: macOS/Linux CUPS `lp`/`lpr` (shell-free) and Windows
//! Win32 `ShellExecuteW` `"print"` / `"printto"` submission with atomic temporary PDF spooling.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::encoder::PdfDocumentBytes;

use super::{NativePrintBridge, PrintJobSpec, PrintOutcome, validate_job_spec, validate_pdf_bytes};

static SPOOL_SEQ: AtomicU64 = AtomicU64::new(1);

/// Production desktop OS print bridge routing vector PDFs through:
/// - macOS / Linux: atomic temp PDF spool + CUPS `lp` (with `lpr` fallback), zero shell invocation;
/// - Windows: atomic temp PDF spool + Win32 `ShellExecuteW` `"print"` / `"printto"` verb.
#[derive(Debug, Clone, Default)]
pub struct SystemPrintBridge {
    dry_run: bool,
    spool_dir: Option<PathBuf>,
}

impl SystemPrintBridge {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enables dry-run validation mode: validates PDF + spec, writes and cleans up the atomic
    /// spool PDF, builds OS command arguments, and returns a `dry-run-*` receipt without touching
    /// any physical printer queue.
    pub fn with_dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    /// Overrides the directory used for atomic temporary PDF spool files (defaults to OS temp dir).
    pub fn with_spool_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.spool_dir = Some(dir.into());
        self
    }

    /// Builds sanitized, shell-free CUPS `lp` arguments for `spec` and `pdf_path`.
    pub fn build_cups_lp_args(spec: &PrintJobSpec, pdf_path: &Path) -> Result<Vec<String>, String> {
        validate_job_spec(spec)?;
        let path_str = pdf_path
            .to_str()
            .ok_or_else(|| "print spool path contains invalid UTF-8".to_string())?;
        let mut args = Vec::with_capacity(12);
        args.push("-n".to_string());
        args.push(spec.copies.to_string());
        if !spec.job_name.trim().is_empty() {
            args.push("-t".to_string());
            args.push(spec.job_name.clone());
        }
        if let Some(printer) = &spec.printer_name {
            args.push("-d".to_string());
            args.push(printer.clone());
        }
        args.push("-o".to_string());
        args.push(if spec.duplex {
            "sides=two-sided-long-edge".to_string()
        } else {
            "sides=one-sided".to_string()
        });
        if let Some(media) = &spec.media_size {
            args.push("-o".to_string());
            args.push(format!("media={}", media.cups_media_option()?));
        }
        args.push("--".to_string());
        args.push(path_str.to_string());
        Ok(args)
    }

    /// Builds sanitized, shell-free CUPS `lpr` fallback arguments for `spec` and `pdf_path`.
    pub fn build_cups_lpr_args(
        spec: &PrintJobSpec,
        pdf_path: &Path,
    ) -> Result<Vec<String>, String> {
        validate_job_spec(spec)?;
        let path_str = pdf_path
            .to_str()
            .ok_or_else(|| "print spool path contains invalid UTF-8".to_string())?;
        let mut args = Vec::with_capacity(12);
        args.push("-#".to_string());
        args.push(spec.copies.to_string());
        if !spec.job_name.trim().is_empty() {
            args.push("-T".to_string());
            args.push(spec.job_name.clone());
        }
        if let Some(printer) = &spec.printer_name {
            args.push("-P".to_string());
            args.push(printer.clone());
        }
        args.push("-o".to_string());
        args.push(if spec.duplex {
            "sides=two-sided-long-edge".to_string()
        } else {
            "sides=one-sided".to_string()
        });
        if let Some(media) = &spec.media_size {
            args.push("-o".to_string());
            args.push(format!("media={}", media.cups_media_option()?));
        }
        args.push("--".to_string());
        args.push(path_str.to_string());
        Ok(args)
    }

    fn resolve_spool_dir(&self) -> PathBuf {
        self.spool_dir.clone().unwrap_or_else(std::env::temp_dir)
    }
}

impl NativePrintBridge for SystemPrintBridge {
    fn submit_pdf(
        &self,
        spec: &PrintJobSpec,
        pdf: &PdfDocumentBytes,
    ) -> Result<PrintOutcome, String> {
        validate_pdf_bytes(pdf)?;
        validate_job_spec(spec)?;

        let dir = self.resolve_spool_dir();
        let spool = SpoolPdfFile::write_atomic(&dir, &pdf.bytes)?;
        let lp_args = Self::build_cups_lp_args(spec, spool.path())?;
        let _lpr_args = Self::build_cups_lpr_args(spec, spool.path())?;

        if self.dry_run {
            let seq = SPOOL_SEQ.fetch_add(1, Ordering::Relaxed);
            return Ok(PrintOutcome::Submitted {
                job_id: format!("dry-run-{seq}"),
                pages: pdf.page_count,
                bytes: pdf.bytes.len(),
            });
        }

        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            submit_via_cups(&lp_args, &_lpr_args, pdf)
        }

        #[cfg(target_os = "windows")]
        {
            let _ = lp_args;
            submit_via_win32_shell_execute(spec, spool, pdf)
        }

        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = (lp_args, spool);
            Err("system printing is unsupported on this target platform".to_string())
        }
    }
}

/// Extracts a CUPS job identifier from standard `lp` stdout (`request id is <id> (...)`).
#[cfg(any(target_os = "macos", target_os = "linux", test))]
pub(super) fn parse_cups_job_id(stdout: &str) -> Option<String> {
    let rest = stdout.split("request id is ").nth(1)?;
    let id = rest.split_whitespace().next()?.trim();
    (!id.is_empty()).then(|| id.to_string())
}

/// RAII temporary spool PDF file created atomically via `create_new(true)` (owner-only `0o600`
/// on Unix) and removed automatically on drop unless explicitly disarmed.
pub(super) struct SpoolPdfFile {
    path: PathBuf,
    cleanup_on_drop: bool,
}

impl SpoolPdfFile {
    pub(super) fn write_atomic(dir: &Path, bytes: &[u8]) -> Result<Self, String> {
        fs::create_dir_all(dir)
            .map_err(|err| format!("failed to prepare print spool directory: {err}"))?;
        let pid = std::process::id();
        for _ in 0..32 {
            let seq = SPOOL_SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = dir.join(format!("ironside-print-{pid}-{seq}.pdf"));
            let mut opts = OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            match opts.open(&candidate) {
                Ok(mut file) => {
                    if let Err(err) = file.write_all(bytes).and_then(|()| file.flush()) {
                        drop(file);
                        let _ = fs::remove_file(&candidate);
                        return Err(format!("failed to write temporary print PDF: {err}"));
                    }
                    return Ok(Self {
                        path: candidate,
                        cleanup_on_drop: true,
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(format!("failed to create temporary print PDF: {err}"));
                }
            }
        }
        Err("failed to allocate unique temporary print PDF path".to_string())
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(target_os = "windows")]
    fn disarm_cleanup(mut self) -> PathBuf {
        self.cleanup_on_drop = false;
        self.path.clone()
    }
}

impl Drop for SpoolPdfFile {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn submit_via_cups(
    lp_args: &[String],
    lpr_args: &[String],
    pdf: &PdfDocumentBytes,
) -> Result<PrintOutcome, String> {
    use std::io::ErrorKind;
    use std::process::Command;

    let output = match Command::new("lp").args(lp_args).output() {
        Ok(out) => out,
        Err(err) if err.kind() == ErrorKind::NotFound => Command::new("lpr")
            .args(lpr_args)
            .output()
            .map_err(|e| format!("failed to invoke CUPS `lp`/`lpr`: {e}"))?,
        Err(err) => return Err(format!("failed to invoke CUPS `lp`: {err}")),
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "CUPS print submission failed ({}): {stderr}",
            output.status
        ));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let seq = SPOOL_SEQ.fetch_add(1, Ordering::Relaxed);
    let job_id = parse_cups_job_id(&stdout).unwrap_or_else(|| format!("cups-print-{seq}"));
    Ok(PrintOutcome::Submitted {
        job_id,
        pages: pdf.page_count,
        bytes: pdf.bytes.len(),
    })
}

#[cfg(target_os = "windows")]
#[allow(unsafe_code)]
fn submit_via_win32_shell_execute(
    spec: &PrintJobSpec,
    spool: SpoolPdfFile,
    pdf: &PdfDocumentBytes,
) -> Result<PrintOutcome, String> {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let encode_wide =
        |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let path_str = spool
        .path()
        .to_str()
        .ok_or_else(|| "print spool path contains invalid UTF-8".to_string())?;
    let (verb_w, params_w) = match &spec.printer_name {
        Some(printer) => (
            encode_wide("printto"),
            Some(encode_wide(&format!("\"{printer}\""))),
        ),
        None => (encode_wide("print"), None),
    };
    let file_w = encode_wide(path_str);
    let params_ptr = params_w
        .as_ref()
        .map_or(std::ptr::null(), |buf| buf.as_ptr());

    // SAFETY: All UTF-16 buffers are NUL-terminated and live across the synchronous FFI call;
    // `ShellExecuteW` accepts null `hwnd` and `lp_directory`.
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb_w.as_ptr(),
            file_w.as_ptr(),
            params_ptr,
            std::ptr::null(),
            0, // SW_HIDE
        )
    };
    if rc <= 32 {
        return Err(format!("Win32 ShellExecuteW print failed with code {rc}"));
    }
    let _handed_off = spool.disarm_cleanup();
    let seq = SPOOL_SEQ.fetch_add(1, Ordering::Relaxed);
    Ok(PrintOutcome::Submitted {
        job_id: format!("win32-print-{seq}"),
        pages: pdf.page_count,
        bytes: pdf.bytes.len(),
    })
}
