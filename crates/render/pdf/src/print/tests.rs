use std::fs;
use std::path::Path;

use ironside_core::scene::RenderScene;

use super::system::{SpoolPdfFile, parse_cups_job_id};
use super::{
    NativePrintBridge, PrintJobSpec, PrintMediaSize, PrintOutcome, SystemPrintBridge,
    validate_job_spec, validate_pdf_bytes,
};
use crate::encoder::{PdfDocumentBytes, PdfPageSpec, PdfRenderer};

fn sample_pdf() -> PdfDocumentBytes {
    let scene = RenderScene::new();
    PdfRenderer::new()
        .render_document(&[PdfPageSpec::a4_portrait(&scene)])
        .expect("render sample pdf")
}

#[test]
fn cups_args_encode_copies_duplex_printer_media_and_end_of_options() {
    let spec = PrintJobSpec::new("Q4 Financial Report")
        .with_copies(3)
        .with_duplex(true)
        .with_printer("Office_LaserJet")
        .with_media_size(PrintMediaSize::A4);
    let path = Path::new("/tmp/ironside-print-1.pdf");

    let lp = SystemPrintBridge::build_cups_lp_args(&spec, path).expect("lp args");
    assert_eq!(
        lp,
        vec![
            "-n",
            "3",
            "-t",
            "Q4 Financial Report",
            "-d",
            "Office_LaserJet",
            "-o",
            "sides=two-sided-long-edge",
            "-o",
            "media=A4",
            "--",
            "/tmp/ironside-print-1.pdf",
        ]
    );

    let lpr = SystemPrintBridge::build_cups_lpr_args(&spec, path).expect("lpr args");
    assert_eq!(
        lpr,
        vec![
            "-#",
            "3",
            "-T",
            "Q4 Financial Report",
            "-P",
            "Office_LaserJet",
            "-o",
            "sides=two-sided-long-edge",
            "-o",
            "media=A4",
            "--",
            "/tmp/ironside-print-1.pdf",
        ]
    );
}

#[test]
fn custom_media_and_cups_job_id_parsing_work() {
    let custom = PrintMediaSize::Custom {
        width_mm: 210,
        height_mm: 297,
    };
    assert_eq!(custom.cups_media_option().unwrap(), "Custom.210x297mm");
    assert!(
        PrintMediaSize::Custom {
            width_mm: 0,
            height_mm: 297
        }
        .cups_media_option()
        .is_err()
    );
    assert_eq!(
        parse_cups_job_id("request id is Office_LaserJet-42 (1 file(s))\n"),
        Some("Office_LaserJet-42".to_string())
    );
    assert_eq!(parse_cups_job_id("unexpected output"), None);
}

#[test]
fn validation_rejects_empty_malformed_pdf_and_unsafe_arguments() {
    let empty = PdfDocumentBytes {
        bytes: Vec::new(),
        page_count: 0,
    };
    assert!(validate_pdf_bytes(&empty).is_err());

    let bad_hdr = PdfDocumentBytes {
        bytes: b"NOTPDF\n%%EOF\n".to_vec(),
        page_count: 1,
    };
    assert!(validate_pdf_bytes(&bad_hdr).is_err());

    let no_eof = PdfDocumentBytes {
        bytes: b"%PDF-1.4\ntruncated".to_vec(),
        page_count: 1,
    };
    assert!(validate_pdf_bytes(&no_eof).is_err());

    assert!(validate_job_spec(&PrintJobSpec::new("ok").with_copies(0)).is_err());
    assert!(validate_job_spec(&PrintJobSpec::new("bad\nname")).is_err());
    assert!(validate_job_spec(&PrintJobSpec::new("ok").with_printer("-o evil")).is_err());
    assert!(validate_job_spec(&PrintJobSpec::new("ok").with_printer("   ")).is_err());
    assert!(validate_job_spec(&PrintJobSpec::new("ok").with_printer("p\0name")).is_err());
}

#[test]
fn system_print_bridge_dry_run_spools_atomically_and_cleans_up_temp_file() {
    let pdf = sample_pdf();
    let dir = std::env::temp_dir().join(format!("ironside-pdf-print-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    let written_path = {
        let spool = SpoolPdfFile::write_atomic(&dir, &pdf.bytes).expect("atomic spool");
        assert!(spool.path().exists());
        assert_eq!(fs::read(spool.path()).unwrap(), pdf.bytes);
        spool.path().to_path_buf()
    };
    assert!(
        !written_path.exists(),
        "temporary print PDF must be removed on Drop"
    );

    let bridge = SystemPrintBridge::new()
        .with_dry_run(true)
        .with_spool_dir(&dir);
    let spec = PrintJobSpec::new("Invoice #1024; $(rm -rf /)")
        .with_copies(2)
        .with_duplex(false)
        .with_media_size(PrintMediaSize::Letter);
    let outcome = bridge.submit_pdf(&spec, &pdf).expect("dry-run submit");
    match outcome {
        PrintOutcome::Submitted {
            job_id,
            pages,
            bytes,
        } => {
            assert!(job_id.starts_with("dry-run-"));
            assert_eq!(pages, 1);
            assert_eq!(bytes, pdf.bytes.len());
        }
        other => panic!("expected Submitted, got {other:?}"),
    }
    let remaining: Vec<_> = fs::read_dir(&dir).unwrap().collect();
    assert!(
        remaining.is_empty(),
        "dry_run must clean up spooled PDF file cleanly"
    );
    let _ = fs::remove_dir_all(&dir);
}
