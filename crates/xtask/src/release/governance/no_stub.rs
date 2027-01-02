//! No-stub policy and Tier 1/2/3 matrix guards (ADR-0052, ADR-0053).

use std::fs;
use std::path::{Path, PathBuf};

use super::split_markdown_row;

/// Strips `/* ... */` block comments and `// ...` line comments from Rust source code.
pub(crate) fn strip_rust_comments(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut block_depth = 0usize;
    let mut in_string = false;

    while i < bytes.len() {
        if block_depth > 0 {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                block_depth += 1;
                i += 2;
            } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                block_depth -= 1;
                i += 2;
            } else {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            continue;
        }
        if in_string {
            let Some(ch) = src[i..].chars().next() else {
                break;
            };
            out.push(ch);
            if ch == '\\' && i + 1 < bytes.len() {
                i += ch.len_utf8();
                let Some(esc) = src[i..].chars().next() else {
                    break;
                };
                out.push(esc);
                i += esc.len_utf8();
            } else {
                if ch == '"' {
                    in_string = false;
                }
                i += ch.len_utf8();
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            block_depth = 1;
            i += 2;
            continue;
        }
        let Some(ch) = src[i..].chars().next() else {
            break;
        };
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Recursively scans `platform-shells/embedded/esp32/**/src/**/*.rs` for active `compile_error!`.
pub(crate) fn find_esp32_compile_error_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let esp32_dir = root.join("platform-shells/embedded/esp32");
    if !esp32_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    collect_esp32_compile_errors(root, &esp32_dir, &mut hits)?;
    hits.sort();
    Ok(hits)
}

fn collect_esp32_compile_errors(
    root: &Path,
    dir: &Path,
    hits: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("扫描 `{}` 失败: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录项失败: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_esp32_compile_errors(root, &path, hits)?;
            continue;
        }
        let is_rs = path.extension().and_then(|e| e.to_str()) == Some("rs");
        let in_src = path.components().any(|c| c.as_os_str() == "src");
        if is_rs && in_src {
            let raw = fs::read_to_string(&path)
                .map_err(|e| format!("读取 `{}` 失败: {e}", path.display()))?;
            if strip_rust_comments(&raw).contains("compile_error!") {
                let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
                hits.push(rel);
            }
        }
    }
    Ok(())
}

/// Verifies `FEATURE_MATRIX.md` declares Tier 1/2/3 commitments, never marks ESP32 as `Verified`
/// while `compile_error!` firmware templates exist, and explicitly marks non-Apple GPU hardware
/// media as `Explicit Upload Fallback`.
pub(crate) fn verify_matrix_no_stub_and_tiers(
    matrix_text: &str,
    esp32_compile_error_files: &[PathBuf],
) -> Result<(), String> {
    let preamble = matrix_text
        .split("| Platform / Target |")
        .next()
        .unwrap_or(matrix_text);
    for tier in ["Tier 1", "Tier 2", "Tier 3"] {
        if !preamble.contains(tier) {
            return Err(format!(
                "`FEATURE_MATRIX.md` 顶部分级说明缺少 `{tier}` 维护分级承诺声明（ADR-0052）"
            ));
        }
    }
    if !matrix_text.contains("Maintenance Tier") {
        return Err(
            "`FEATURE_MATRIX.md` 的 Platform Matrix 缺少 `Maintenance Tier` 列".to_string(),
        );
    }

    let esp32_row = matrix_text.lines().find(|line| {
        let trimmed = line.trim();
        trimmed.starts_with('|') && trimmed.to_ascii_lowercase().contains("embedded mcu")
    });
    let esp32_row =
        esp32_row.ok_or_else(|| "`FEATURE_MATRIX.md` 缺少 Embedded MCU 平台行".to_string())?;
    let cells = split_markdown_row(esp32_row);
    if cells.len() < 3 {
        return Err(format!(
            "`FEATURE_MATRIX.md` 的 Embedded MCU 行列数不足: {esp32_row}"
        ));
    }
    if !esp32_compile_error_files.is_empty() && extract_primary_status(cells[1]) == Some("Verified")
    {
        let files: Vec<String> = esp32_compile_error_files
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        return Err(format!(
            "空壳零容忍拦截: `platform-shells/embedded/esp32` 仍存在 `compile_error!` 固件入口 ({})，但 `FEATURE_MATRIX.md` 将 Embedded MCU 标为 `Verified`",
            files.join(", ")
        ));
    }
    if !cells[2].contains("Tier 3") {
        return Err(format!(
            "`FEATURE_MATRIX.md` 中 Embedded MCU 行维护分级应为 `Tier 3`，实际为: `{}`",
            cells[2]
        ));
    }

    let gpu_row = matrix_text.lines().find(|line| {
        let trimmed = line.trim();
        trimmed.starts_with('|') && trimmed.contains("GPU Renderer (`ironside-render-gpu`)")
    });
    let gpu_row = gpu_row.ok_or_else(|| {
        "`FEATURE_MATRIX.md` 缺少 GPU Renderer (`ironside-render-gpu`) 行".to_string()
    })?;
    if !gpu_row.contains("Explicit Upload Fallback") && !gpu_row.contains("ExplicitUploadFallback")
    {
        return Err(
            "空壳零容忍拦截: `FEATURE_MATRIX.md` 的 GPU Renderer 行必须明确标注非 Apple 硬件媒体为 `Explicit Upload Fallback`（ADR-0053）"
                .to_string(),
        );
    }
    if !gpu_row.contains("Verified Zero-Copy") || !gpu_row.contains("IOSurface") {
        return Err(
            "`FEATURE_MATRIX.md` 的 GPU Renderer 行必须明确界定 `Verified Zero-Copy` 仅限 Apple Metal `IOSurface`"
                .to_string(),
        );
    }

    Ok(())
}

/// Verifies a non-Apple GPU hardware media module does not define bare-`Option` zero-copy `None`
/// placeholder functions and explicitly reports `ExternalTextureFallbackReason`.
pub(crate) fn verify_gpu_media_fallback_source(label: &str, src: &str) -> Result<(), String> {
    let cleaned = strip_rust_comments(src);
    if !cleaned.contains("ExternalTextureFallbackReason") {
        return Err(format!(
            "`{label}` 必须使用 `ExternalTextureFallbackReason` 显式报告上传回退原因（ADR-0053）"
        ));
    }

    let mut cursor = 0usize;
    while let Some(rel) = cleaned[cursor..].find("fn ") {
        let fn_start = cursor + rel;
        let prev_ok = fn_start == 0
            || !cleaned.as_bytes()[fn_start - 1].is_ascii_alphanumeric()
                && cleaned.as_bytes()[fn_start - 1] != b'_';
        cursor = fn_start + 3;
        if !prev_ok {
            continue;
        }
        let after_fn = cleaned[cursor..].trim_start();
        let name_end = after_fn
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(after_fn.len());
        let fn_name = &after_fn[..name_end];
        if fn_name.is_empty() {
            continue;
        }
        let sig_rest = &cleaned[cursor..];
        let Some(brace_rel) = sig_rest.find('{') else {
            continue;
        };
        let header = &sig_rest[..brace_rel];
        let body_start = cursor + brace_rel;
        let Some(body_end) = find_matching_brace(&cleaned, body_start) else {
            continue;
        };
        let body = &cleaned[body_start..=body_end];
        cursor = body_end + 1;

        if let Some((_, ret_ty)) = header.split_once("->")
            && ret_ty.contains("Option<")
        {
            let lower_name = fn_name.to_ascii_lowercase();
            let is_import_name = lower_name.contains("import") || lower_name.contains("zero_copy");
            let returns_only_none = body.contains("None") && !body.contains("Some(");
            if is_import_name || returns_only_none {
                return Err(format!(
                    "空壳零容忍拦截: `{label}` 中函数 `{fn_name}` 存在返回裸 `Option<...>` 的 `None` 零拷贝假落地（ADR-0053）"
                ));
            }
        }
    }

    Ok(())
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn extract_primary_status(cell: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for status in ["Verified", "Partial", "Scaffold", "Unsupported"] {
        if let Some(pos) = cell.find(status)
            && best.is_none_or(|(best_pos, _)| pos < best_pos)
        {
            best = Some((pos, status));
        }
    }
    best.map(|(_, status)| status)
}
