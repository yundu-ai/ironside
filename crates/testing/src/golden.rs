//! Cross-backend visual pixel golden comparator (`Exact` for deterministic Software/Terminal
//! backends and perceptual `CIE76 ΔE + diff-ratio + SSIM` for cross-driver GPU backends) with
//! failure triad + diff-heatmap artifact generation and embedded test-only font (ADR-0037 §2).

use std::fs;
use std::path::{Path, PathBuf};

/// Public-domain test-only open-source TrueType font embedded solely inside unpublished
/// `ironside-testing` to eliminate host OS font drift across visual golden runs.
pub const EMBEDDED_TEST_FONT_TTF: &[u8] = include_bytes!("../assets/Tuffy.ttf");

/// Comparison tolerance policy for cross-backend visual regression.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GoldenPolicy {
    /// Strict byte-for-byte identity (required for deterministic CPU Software & Terminal frames).
    Exact,
    /// Perceptual tolerance for cross-driver GPU rasterization (Metal vs DX12 vs Vulkan/lavapipe).
    Perceptual {
        max_delta_e: f32,
        max_diff_pixel_ratio: f32,
        min_ssim: f32,
    },
}

impl GoldenPolicy {
    /// Default perceptual tolerance across GPU drivers while still catching missing glyphs,
    /// broken radii/shadows, and color regressions.
    pub const fn gpu_cross_driver() -> Self {
        Self::Perceptual {
            max_delta_e: 6.0,
            max_diff_pixel_ratio: 0.015,
            min_ssim: 0.985,
        }
    }
}

/// Quantitative outcome of comparing two RGBA8 frames.
#[derive(Debug, Clone, PartialEq)]
pub struct GoldenDiffReport {
    pub passed: bool,
    pub width: u32,
    pub height: u32,
    pub differing_pixels: usize,
    pub diff_pixel_ratio: f32,
    pub max_delta_e: f32,
    pub ssim: f32,
}

/// Paths of triad visual diagnostic artifacts emitted on golden mismatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffTriadArtifacts {
    pub expected: PathBuf,
    pub actual: PathBuf,
    pub diff_heatmap: PathBuf,
}

/// Computes CIE76 perceptual color distance `ΔE*ab` between two sRGB pixels.
pub fn rgb_delta_e_cie76(a: [u8; 4], b: [u8; 4]) -> f32 {
    if a == b {
        return 0.0;
    }
    let (la, aa, ba) = srgb_to_lab(a[0], a[1], a[2]);
    let (lb, ab, bb) = srgb_to_lab(b[0], b[1], b[2]);
    let da = (f32::from(a[3]) - f32::from(b[3])).abs() / 255.0 * 100.0;
    ((la - lb).powi(2) + (aa - ab).powi(2) + (ba - bb).powi(2) + da * da).sqrt()
}

fn srgb_to_lab(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let lin = |u: u8| -> f32 {
        let s = f32::from(u) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let (rl, gl, bl) = (lin(r), lin(g), lin(b));
    let x = (rl * 0.4124564 + gl * 0.3575761 + bl * 0.1804375) / 0.95047;
    let y = rl * 0.2126729 + gl * 0.7151522 + bl * 0.0721750;
    let z = (rl * 0.0193339 + gl * 0.119_192 + bl * 0.9503041) / 1.08883;
    let f = |t: f32| -> f32 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

/// Computes global luminance Structural Similarity Index (`SSIM ∈ [-1.0, 1.0]`) over RGBA8 frames.
pub fn compute_ssim(expected: &[u8], actual: &[u8]) -> f32 {
    let count = expected.len().min(actual.len()) / 4;
    if count == 0 {
        return 1.0;
    }
    let lum = |px: &[u8]| -> f64 {
        0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])
    };
    let n = count as f64;
    let mut sum_x = 0.0;
    let mut sum_y = 0.0;
    for i in 0..count {
        sum_x += lum(&expected[i * 4..i * 4 + 4]);
        sum_y += lum(&actual[i * 4..i * 4 + 4]);
    }
    let mu_x = sum_x / n;
    let mu_y = sum_y / n;
    let mut var_x = 0.0;
    let mut var_y = 0.0;
    let mut cov_xy = 0.0;
    for i in 0..count {
        let dx = lum(&expected[i * 4..i * 4 + 4]) - mu_x;
        let dy = lum(&actual[i * 4..i * 4 + 4]) - mu_y;
        var_x += dx * dx;
        var_y += dy * dy;
        cov_xy += dx * dy;
    }
    var_x /= n;
    var_y /= n;
    cov_xy /= n;
    let c1 = (0.01_f64 * 255.0).powi(2);
    let c2 = (0.03_f64 * 255.0).powi(2);
    let num = (2.0 * mu_x * mu_y + c1) * (2.0 * cov_xy + c2);
    let den = (mu_x * mu_x + mu_y * mu_y + c1) * (var_x + var_y + c2);
    if den == 0.0 {
        1.0
    } else {
        (num / den).clamp(-1.0, 1.0) as f32
    }
}

/// Compares `expected` and `actual` RGBA8 buffers under `policy`.
pub fn compare_rgba(
    width: u32,
    height: u32,
    expected: &[u8],
    actual: &[u8],
    policy: GoldenPolicy,
) -> GoldenDiffReport {
    let pixel_count = (width as usize) * (height as usize);
    if expected.len() != pixel_count * 4 || actual.len() != pixel_count * 4 {
        return GoldenDiffReport {
            passed: false,
            width,
            height,
            differing_pixels: pixel_count,
            diff_pixel_ratio: 1.0,
            max_delta_e: 100.0,
            ssim: 0.0,
        };
    }

    let mut differing = 0usize;
    let mut max_de = 0.0_f32;
    let de_threshold = match policy {
        GoldenPolicy::Exact => 0.0,
        GoldenPolicy::Perceptual { max_delta_e, .. } => max_delta_e,
    };

    for (e, a) in expected.chunks_exact(4).zip(actual.chunks_exact(4)) {
        let ep = [e[0], e[1], e[2], e[3]];
        let ap = [a[0], a[1], a[2], a[3]];
        if ep == ap {
            continue;
        }
        let de = rgb_delta_e_cie76(ep, ap);
        if de > max_de {
            max_de = de;
        }
        match policy {
            GoldenPolicy::Exact => differing += 1,
            GoldenPolicy::Perceptual { .. } => {
                if de > de_threshold {
                    differing += 1;
                }
            }
        }
    }

    let ratio = if pixel_count == 0 {
        0.0
    } else {
        differing as f32 / pixel_count as f32
    };
    let ssim = compute_ssim(expected, actual);
    let passed = match policy {
        GoldenPolicy::Exact => differing == 0,
        GoldenPolicy::Perceptual {
            max_diff_pixel_ratio,
            min_ssim,
            ..
        } => ratio <= max_diff_pixel_ratio && ssim >= min_ssim,
    };

    GoldenDiffReport {
        passed,
        width,
        height,
        differing_pixels: differing,
        diff_pixel_ratio: ratio,
        max_delta_e: max_de,
        ssim,
    }
}

/// Builds a high-contrast RGB diff heatmap highlighting differing pixels in vivid magenta/red.
pub fn build_diff_heatmap(expected: &[u8], actual: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected.len());
    for (e, a) in expected.chunks_exact(4).zip(actual.chunks_exact(4)) {
        let de = rgb_delta_e_cie76([e[0], e[1], e[2], e[3]], [a[0], a[1], a[2], a[3]]);
        if de <= 0.01 {
            // Dimmed grayscale context for identical pixels.
            let g = ((u16::from(e[0]) + u16::from(e[1]) + u16::from(e[2])) / 12) as u8;
            out.extend_from_slice(&[g, g, g, 255]);
        } else {
            let intensity = ((de / 25.0).clamp(0.35, 1.0) * 255.0) as u8;
            out.extend_from_slice(&[255, 255 - intensity, intensity, 255]);
        }
    }
    out
}

/// Encodes an RGBA8 image into uncompressed binary PPM (`P6`) for zero-dependency visual inspection.
fn write_ppm(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    let mut buf = format!("P6\n{width} {height}\n255\n").into_bytes();
    buf.reserve((width as usize) * (height as usize) * 3);
    for px in rgba.chunks_exact(4) {
        buf.extend_from_slice(&[px[0], px[1], px[2]]);
    }
    fs::write(path, buf)
}

/// Writes `expected`, `actual`, and `diff_heatmap` triad artifacts into `out_dir` on mismatch.
pub fn write_diff_triad(
    out_dir: &Path,
    case_name: &str,
    width: u32,
    height: u32,
    expected: &[u8],
    actual: &[u8],
) -> std::io::Result<DiffTriadArtifacts> {
    fs::create_dir_all(out_dir)?;
    let expected_path = out_dir.join(format!("{case_name}_expected.ppm"));
    let actual_path = out_dir.join(format!("{case_name}_actual.ppm"));
    let diff_path = out_dir.join(format!("{case_name}_diff_heatmap.ppm"));
    let heatmap = build_diff_heatmap(expected, actual);
    write_ppm(&expected_path, width, height, expected)?;
    write_ppm(&actual_path, width, height, actual)?;
    write_ppm(&diff_path, width, height, &heatmap)?;
    Ok(DiffTriadArtifacts {
        expected: expected_path,
        actual: actual_path,
        diff_heatmap: diff_path,
    })
}

/// Deterministic FNV-1a 64-bit hash over RGBA8 pixels or UTF-8 terminal text snapshots.
pub fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Returns `true` when `IRONSIDE_UPDATE_GOLDENS=1` is set in the environment.
pub fn update_goldens_enabled() -> bool {
    std::env::var("IRONSIDE_UPDATE_GOLDENS")
        .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
}

/// Configuration for persisted visual golden baseline comparison & refresh.
#[derive(Debug, Clone, Copy)]
pub struct GoldenStore<'a> {
    pub baseline_dir: &'a Path,
    pub failure_dir: &'a Path,
    pub policy: GoldenPolicy,
    pub update_baseline: bool,
}

/// Compares `actual` RGBA8 pixels against a persisted baseline file under `store.baseline_dir`,
/// writing or refreshing the baseline when `store.update_baseline` is true and emitting diff triad
/// artifacts into `store.failure_dir` on regression.
pub fn verify_or_update_golden(
    store: GoldenStore<'_>,
    case_name: &str,
    width: u32,
    height: u32,
    actual: &[u8],
) -> Result<GoldenDiffReport, String> {
    let baseline_path = store.baseline_dir.join(format!("{case_name}.rgba"));
    if store.update_baseline {
        fs::create_dir_all(store.baseline_dir)
            .map_err(|e| format!("create baseline dir failed: {e}"))?;
        let mut payload = Vec::with_capacity(8 + actual.len());
        payload.extend_from_slice(&width.to_le_bytes());
        payload.extend_from_slice(&height.to_le_bytes());
        payload.extend_from_slice(actual);
        fs::write(&baseline_path, payload).map_err(|e| format!("write baseline failed: {e}"))?;
        return Ok(compare_rgba(width, height, actual, actual, store.policy));
    }

    let raw = fs::read(&baseline_path)
        .map_err(|e| format!("missing golden baseline `{}`: {e}", baseline_path.display()))?;
    if raw.len() < 8 {
        return Err(format!(
            "corrupt golden baseline `{}`",
            baseline_path.display()
        ));
    }
    let exp_w = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let exp_h = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    let expected = &raw[8..];
    if exp_w != width || exp_h != height {
        return Err(format!(
            "golden `{case_name}` dimension mismatch: expected {exp_w}x{exp_h}, got {width}x{height}"
        ));
    }
    let report = compare_rgba(width, height, expected, actual, store.policy);
    if !report.passed {
        let _ = write_diff_triad(
            store.failure_dir,
            case_name,
            width,
            height,
            expected,
            actual,
        );
    }
    Ok(report)
}

/// Quantitative outcome of comparing two UTF-8 terminal text snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextGoldenReport {
    pub passed: bool,
    pub expected_hash: u64,
    pub actual_hash: u64,
}

/// Compares `actual` terminal text against a persisted `.txt` baseline under `baseline_dir`,
/// refreshing it when `update_baseline` is true and emitting expected/actual `.txt` diagnostics
/// into `failure_dir` on regression.
pub fn verify_or_update_text_golden(
    baseline_dir: &Path,
    failure_dir: &Path,
    case_name: &str,
    actual: &str,
    update_baseline: bool,
) -> Result<TextGoldenReport, String> {
    let baseline_path = baseline_dir.join(format!("{case_name}.txt"));
    let normalized_actual = actual.replace("\r\n", "\n");
    let actual_hash = fnv1a_hash(normalized_actual.as_bytes());
    if update_baseline {
        fs::create_dir_all(baseline_dir)
            .map_err(|e| format!("create text baseline dir failed: {e}"))?;
        fs::write(&baseline_path, &normalized_actual)
            .map_err(|e| format!("write text baseline failed: {e}"))?;
        return Ok(TextGoldenReport {
            passed: true,
            expected_hash: actual_hash,
            actual_hash,
        });
    }

    let raw = fs::read_to_string(&baseline_path).map_err(|e| {
        format!(
            "missing text golden baseline `{}`: {e}",
            baseline_path.display()
        )
    })?;
    let normalized_expected = raw.replace("\r\n", "\n");
    let expected_hash = fnv1a_hash(normalized_expected.as_bytes());
    let passed = normalized_expected == normalized_actual;
    if !passed {
        let _ = fs::create_dir_all(failure_dir);
        let _ = fs::write(
            failure_dir.join(format!("{case_name}_expected.txt")),
            &normalized_expected,
        );
        let _ = fs::write(
            failure_dir.join(format!("{case_name}_actual.txt")),
            &normalized_actual,
        );
    }
    Ok(TextGoldenReport {
        passed,
        expected_hash,
        actual_hash,
    })
}
