//! Automated workspace source-structure redline guard.
//!
//! Enforces structural invariants previously maintained only in prose:
//! 1. Every handwritten Rust file under `crates/**/src/**/*.rs` is `<= 500` lines.
//! 2. Zero physical `A/A.rs` module inception and zero `module_inception` / `#[path` attributes.
//! 3. Zero repeated parent-directory prefixes or suffixes (e.g. `pickers/color_picker.rs`).
//! 4. Subdirectory unit tests live inside `<dir>/tests.rs`, never sibling `<dir>_tests.rs`.
//! 5. Every handwritten TypeScript/TSX file under `apps/web/src/**/*.{ts,tsx}` is `<= 500` lines.

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const MAX_SOURCE_LINES: usize = 500;

/// Checks a single Rust source path + content against structural rules.
pub(crate) fn check_rust_file(
    rel_path: &Path,
    content: &str,
    sibling_dirs: &[String],
) -> Vec<String> {
    let mut violations = Vec::new();
    let display = rel_path.to_string_lossy().replace('\\', "/");

    let line_count = content.as_bytes().iter().filter(|&&b| b == b'\n').count()
        + usize::from(!content.is_empty() && !content.ends_with('\n'));
    if line_count > MAX_SOURCE_LINES {
        violations.push(format!(
            "`{display}` exceeds {MAX_SOURCE_LINES} lines ({line_count} lines)"
        ));
    }

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("#[") && trimmed.contains("clippy::module_inception") {
            violations.push(format!(
                "`{display}` contains forbidden module-inception allow"
            ));
            break;
        }
    }
    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("#[path") {
            violations.push(format!("`{display}` contains forbidden path attribute"));
            break;
        }
    }

    let stem = rel_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let parent = rel_path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");

    if !stem.is_empty() && parent != "src" && stem == parent {
        violations.push(format!(
            "`{display}` violates zero `A/A.rs` module-inception rule"
        ));
    }

    if let Some(base) = stem.strip_suffix("_tests")
        && sibling_dirs.iter().any(|dir| dir == base)
    {
        violations.push(format!(
            "`{display}` must move into `{base}/tests.rs` because directory `{base}/` exists"
        ));
    }

    if parent != "src" && parent.len() >= 4 {
        let singular = parent.strip_suffix('s').unwrap_or(parent);
        let has_dup_prefix = stem.starts_with(&format!("{parent}_"));
        let has_dup_suffix =
            stem.ends_with(&format!("_{parent}")) || stem.ends_with(&format!("_{singular}"));
        if has_dup_prefix || has_dup_suffix {
            violations.push(format!(
                "`{display}` repeats parent directory name `{parent}` in filename"
            ));
        }
    }

    violations
}

/// Checks a single TypeScript/TSX source file line limit.
pub(crate) fn check_web_file(rel_path: &Path, content: &str) -> Vec<String> {
    let line_count = content.as_bytes().iter().filter(|&&b| b == b'\n').count()
        + usize::from(!content.is_empty() && !content.ends_with('\n'));
    if line_count > MAX_SOURCE_LINES {
        let display = rel_path.to_string_lossy().replace('\\', "/");
        return vec![format!(
            "`{display}` exceeds {MAX_SOURCE_LINES} lines ({line_count} lines)"
        )];
    }
    Vec::new()
}

fn collect_files(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("读取目录 `{}` 失败: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("遍历 `{}` 失败: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, exts, out)?;
        } else if let Some(ext) = path.extension().and_then(|s| s.to_str())
            && exts.contains(&ext)
        {
            out.push(path);
        }
    }
    Ok(())
}

fn sibling_dir_names(file_path: &Path) -> Vec<String> {
    let Some(parent) = file_path.parent() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

fn find_crate_src_dirs(crates_root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut dirs = Vec::new();
    let entries = fs::read_dir(crates_root)
        .map_err(|e| format!("读取 `{}` 失败: {e}", crates_root.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("遍历 `{}` 失败: {e}", crates_root.display()))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let src = path.join("src");
        if src.is_dir() {
            dirs.push(src);
        } else if path.file_name().and_then(|s| s.to_str()) == Some("render") {
            dirs.extend(find_crate_src_dirs(&path)?);
        }
    }
    dirs.sort();
    Ok(dirs)
}

/// Runs all workspace source-structure redline checks (`crates/` and `apps/web/src/`).
pub(crate) fn verify_workspace_structure(root: &Path) -> Result<(), String> {
    let mut violations = Vec::new();

    let crates_root = root.join("crates");
    if crates_root.is_dir() {
        let mut rs_files = Vec::new();
        for src_dir in find_crate_src_dirs(&crates_root)? {
            collect_files(&src_dir, &["rs"], &mut rs_files)?;
        }
        rs_files.sort();
        for path in rs_files {
            let content = fs::read_to_string(&path)
                .map_err(|e| format!("读取 `{}` 失败: {e}", path.display()))?;
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let siblings = sibling_dir_names(&path);
            violations.extend(check_rust_file(rel, &content, &siblings));
        }
    }

    let web_src = root.join("apps/web/src");
    if web_src.is_dir() {
        let mut web_files = Vec::new();
        collect_files(&web_src, &["ts", "tsx"], &mut web_files)?;
        web_files.sort();
        for path in web_files {
            let content = fs::read_to_string(&path)
                .map_err(|e| format!("读取 `{}` 失败: {e}", path.display()))?;
            let rel = path.strip_prefix(root).unwrap_or(&path);
            violations.extend(check_web_file(rel, &content));
        }
    }

    if !violations.is_empty() {
        return Err(format!(
            "源码结构红线门禁失败 ({} 项):\n  - {}",
            violations.len(),
            violations.join("\n  - ")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_structure_rules_catch_all_violations() {
        let ok = check_rust_file(
            Path::new("crates/widget/src/pickers/color.rs"),
            "fn a() {}\n",
            &[],
        );
        assert!(ok.is_empty(), "unexpected violations: {ok:?}");

        let over = "fn x() {}\n".repeat(MAX_SOURCE_LINES + 1);
        let hits = check_rust_file(Path::new("crates/core/src/big.rs"), &over, &[]);
        assert!(hits.iter().any(|h| h.contains("exceeds 500 lines")));

        let hits = check_rust_file(Path::new("crates/core/src/foo/foo.rs"), "fn a() {}\n", &[]);
        assert!(hits.iter().any(|h| h.contains("A/A.rs")));

        let hits = check_rust_file(
            Path::new("crates/core/src/foo.rs"),
            "#[allow(clippy::module_inception)]\n#[path = \"bar.rs\"]\nmod bar;\n",
            &[],
        );
        assert!(hits.iter().any(|h| h.contains("module-inception")));
        assert!(hits.iter().any(|h| h.contains("path attribute")));

        let hits = check_rust_file(
            Path::new("crates/widget/src/pickers/color_picker.rs"),
            "fn a() {}\n",
            &[],
        );
        assert!(hits.iter().any(|h| h.contains("repeats parent directory")));

        let hits = check_rust_file(
            Path::new("crates/widget/src/controls/table_tests.rs"),
            "#[test] fn t() {}\n",
            &["table".to_string()],
        );
        assert!(hits.iter().any(|h| h.contains("table/tests.rs")));
    }

    #[test]
    fn web_structure_rule_enforces_500_lines() {
        let ok = check_web_file(
            Path::new("apps/web/src/pages/home/page.tsx"),
            "export {};\n",
        );
        assert!(ok.is_empty());

        let over = "const x = 1;\n".repeat(MAX_SOURCE_LINES + 1);
        let hits = check_web_file(Path::new("apps/web/src/pages/home/big.tsx"), &over);
        assert_eq!(hits.len(), 1);
    }
}
