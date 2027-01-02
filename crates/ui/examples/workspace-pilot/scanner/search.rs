//! Full-text workspace search, numbered file preview, and Markdown audit report generation.

use std::cmp::Reverse;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{FileEntry, MAX_LINE_SCAN_BYTES, ScanSnapshot, format_bytes};

const MAX_PREVIEW_LINES: usize = 160;
const MAX_SEARCH_MATCHES: usize = 500;

/// Full-text search match inside a real workspace file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub rel_path: String,
    pub line_number: usize,
    pub line_text: String,
}

/// Performs real full-text keyword search across scanned text files.
pub fn search_workspace(
    root: &Path,
    files: &[FileEntry],
    query: &str,
    case_sensitive: bool,
    lang_filter: Option<&str>,
) -> Vec<SearchMatch> {
    let needle = query.trim();
    if needle.is_empty() {
        return Vec::new();
    }
    let needle_cmp = if case_sensitive {
        needle.to_string()
    } else {
        needle.to_lowercase()
    };

    let mut matches = Vec::new();
    for entry in files {
        if entry.is_binary || entry.size_bytes > MAX_LINE_SCAN_BYTES {
            continue;
        }
        if let Some(lang) = lang_filter
            && lang != "all"
            && entry.language != lang
        {
            continue;
        }
        let full = root.join(&entry.rel_path);
        let Ok(content) = fs::read_to_string(&full) else {
            continue;
        };
        for (idx, line) in content.lines().enumerate() {
            let hit = if case_sensitive {
                line.contains(&needle_cmp)
            } else {
                line.to_lowercase().contains(&needle_cmp)
            };
            if hit {
                matches.push(SearchMatch {
                    rel_path: entry.rel_path.clone(),
                    line_number: idx + 1,
                    line_text: truncate_line(line.trim(), 140),
                });
                if matches.len() >= MAX_SEARCH_MATCHES {
                    return matches;
                }
            }
        }
    }
    matches
}

/// Loads up to `MAX_PREVIEW_LINES` numbered lines from a real file for inspector preview.
pub fn read_file_preview(root: &Path, rel_path: &str) -> String {
    let full = root.join(rel_path);
    let Ok(bytes) = fs::read(&full) else {
        return format!("无法读取文件：{rel_path}");
    };
    if bytes.iter().take(1024).any(|&b| b == 0) {
        return format!(
            "二进制文件：{rel_path}\n大小：{}\n（跳过源码文本预览）",
            format_bytes(bytes.len() as u64)
        );
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut out = String::new();
    let mut total = 0usize;
    for (idx, line) in text.lines().enumerate() {
        total += 1;
        if idx < MAX_PREVIEW_LINES {
            out.push_str(&format!("{:>4} | {}\n", idx + 1, line));
        }
    }
    if total > MAX_PREVIEW_LINES {
        out.push_str(&format!(
            "\n... 已截断，共 {total} 行（仅预览前 {MAX_PREVIEW_LINES} 行）\n"
        ));
    }
    if out.is_empty() {
        "（空文件）".to_string()
    } else {
        out
    }
}

/// Generates a Markdown audit report summarizing workspace volume, language distribution,
/// oversized files, and queued cleanup candidates.
pub fn build_markdown_report(
    snapshot: &ScanSnapshot,
    max_lines: usize,
    cleanup_queue: &[String],
) -> String {
    let mut md = String::new();
    md.push_str("# Workspace Pilot 工程巡检与体积分析报告\n\n");
    md.push_str(&format!("- 根目录：`{}`\n", snapshot.root));
    md.push_str(&format!("- 扫描文件数：{}\n", snapshot.files.len()));
    md.push_str(&format!("- 代码总行数：{}\n", snapshot.total_lines));
    md.push_str(&format!(
        "- 扫描总大小：{}\n",
        format_bytes(snapshot.total_bytes)
    ));
    md.push_str(&format!(
        "- 超标文件（> {} 行）：{}\n\n",
        max_lines,
        snapshot.oversized_count(max_lines)
    ));

    md.push_str(
        "## 语言分布\n\n| 语言 | 文件数 | 行数 | 体积 | 占比 |\n|---|---:|---:|---:|---:|\n",
    );
    for stat in snapshot.languages.iter().take(10) {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {:.1}% |\n",
            stat.language,
            stat.files,
            stat.lines,
            format_bytes(stat.bytes),
            stat.share * 100.0
        ));
    }

    md.push_str(&format!("\n## 超标源文件（> {max_lines} 行）\n\n"));
    let mut oversized: Vec<&FileEntry> = snapshot
        .files
        .iter()
        .filter(|f| f.is_oversized(max_lines))
        .collect();
    oversized.sort_by_key(|a| Reverse(a.line_count));
    if oversized.is_empty() {
        md.push_str("无超标文件。\n");
    } else {
        for f in oversized.iter().take(30) {
            md.push_str(&format!(
                "- `{}` — **{} 行**（{}，{}）\n",
                f.rel_path,
                f.line_count,
                f.language,
                format_bytes(f.size_bytes)
            ));
        }
    }

    if !cleanup_queue.is_empty() {
        md.push_str("\n## 待审批清理队列\n\n");
        for path in cleanup_queue {
            md.push_str(&format!("- `{path}`\n"));
        }
    }
    md
}

fn truncate_line(line: &str, max_chars: usize) -> String {
    let mut out: String = line.chars().take(max_chars).collect();
    if line.chars().count() > max_chars {
        out.push('…');
    }
    out
}
