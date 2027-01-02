//! Real filesystem scanner, language breakdown, and directory tree builder for `workspace-pilot`.

mod search;

pub use search::{SearchMatch, build_markdown_report, read_file_preview, search_workspace};

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use ironside_core::style::Color;
use ironside_widget::{TableRowData, TreeNode};
use serde::{Deserialize, Serialize};

const MAX_SCAN_FILES: usize = 8_000;
pub(super) const MAX_LINE_SCAN_BYTES: u64 = 1_500_000;

/// Metadata for a single real file discovered under the workspace root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub id: u32,
    pub rel_path: String,
    pub name: String,
    pub dir_rel: String,
    pub language: String,
    pub size_bytes: u64,
    pub line_count: usize,
    pub is_binary: bool,
    pub modified_unix: u64,
}

impl FileEntry {
    pub fn is_oversized(&self, max_lines: usize) -> bool {
        !self.is_binary && self.line_count > max_lines
    }

    pub fn to_table_row(&self, max_lines: usize, queued: bool) -> TableRowData {
        let health = if self.is_binary {
            "二进制".to_string()
        } else if self.line_count > max_lines {
            format!("超限 (+{})", self.line_count - max_lines)
        } else if queued {
            "待清理".to_string()
        } else {
            "正常".to_string()
        };
        let lines_col = if self.is_binary {
            "-".to_string()
        } else {
            format!("{:>6}", self.line_count)
        };
        TableRowData::new(
            self.rel_path.clone(),
            vec![
                self.rel_path.clone(),
                self.language.clone(),
                lines_col,
                format_bytes(self.size_bytes),
                health,
            ],
        )
    }
}

/// Aggregated statistics for a single programming/document language.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanguageStat {
    pub language: String,
    pub files: usize,
    pub bytes: u64,
    pub lines: usize,
    pub share: f32,
}

/// Discovered build artifact or temporary cache directory candidate for safe cleanup review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanupCandidate {
    pub rel_path: String,
    pub kind: String,
    pub size_bytes: u64,
    pub file_count: usize,
}

/// Complete snapshot produced by scanning a directory on disk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScanSnapshot {
    pub root: String,
    pub files: Vec<FileEntry>,
    pub total_bytes: u64,
    pub total_lines: usize,
    pub languages: Vec<LanguageStat>,
    pub cleanup_candidates: Vec<CleanupCandidate>,
    pub truncated: bool,
    pub skipped_dirs: usize,
}

impl ScanSnapshot {
    pub fn oversized_count(&self, max_lines: usize) -> usize {
        self.files
            .iter()
            .filter(|f| f.is_oversized(max_lines))
            .count()
    }

    pub fn build_tree_nodes(&self) -> Vec<TreeNode> {
        let mut root_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for f in &self.files {
            let top = f
                .rel_path
                .split('/')
                .next()
                .unwrap_or(&f.rel_path)
                .to_string();
            root_map.entry(top).or_default().push(f.rel_path.clone());
        }

        root_map
            .into_iter()
            .map(|(top, paths)| {
                if paths.len() == 1 && paths[0] == top {
                    TreeNode::leaf(top.clone(), top)
                } else {
                    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
                    for p in &paths {
                        let rest = p.strip_prefix(&format!("{top}/")).unwrap_or(p);
                        let sub = rest.split('/').next().unwrap_or(rest).to_string();
                        grouped.entry(sub).or_default().push(p.clone());
                    }
                    let children = grouped
                        .into_iter()
                        .map(|(sub, sub_paths)| {
                            let branch_id = format!("{top}/{sub}");
                            if sub_paths.len() == 1 && sub_paths[0] == branch_id {
                                TreeNode::leaf(branch_id, sub)
                            } else {
                                let label = format!("{sub} ({})", sub_paths.len());
                                let leaves = sub_paths
                                    .into_iter()
                                    .take(80)
                                    .map(|leaf_path| {
                                        let leaf_name = leaf_path
                                            .strip_prefix(&format!("{branch_id}/"))
                                            .unwrap_or(&leaf_path)
                                            .to_string();
                                        TreeNode::leaf(leaf_path, leaf_name)
                                    })
                                    .collect();
                                TreeNode::branch(branch_id, label, leaves)
                            }
                        })
                        .collect();
                    TreeNode::branch(top.clone(), format!("{top} ({})", paths.len()), children)
                }
            })
            .collect()
    }
}

/// Scans a real directory on disk, computing file counts, lines, language breakdown, and build
/// cache cleanup candidates.
pub fn scan_workspace(root: &Path, include_build_dirs: bool) -> ScanSnapshot {
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut files = Vec::new();
    let mut cleanup_candidates = Vec::new();
    let mut skipped_dirs = 0usize;
    let mut truncated = false;
    let mut next_id = 1u32;

    let mut stack = vec![canonical.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort();

        for path in children {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let rel = normalize_rel(&canonical, &path);

            if meta.is_dir() {
                if name == ".git" {
                    skipped_dirs += 1;
                    continue;
                }
                if is_build_cache_dir(name) {
                    let (bytes, count) = measure_dir_budget(&path, 2_000);
                    cleanup_candidates.push(CleanupCandidate {
                        rel_path: rel,
                        kind: format!("构建/缓存目录 ({name})"),
                        size_bytes: bytes,
                        file_count: count,
                    });
                    if !include_build_dirs {
                        skipped_dirs += 1;
                        continue;
                    }
                }
                stack.push(path);
                continue;
            }

            if !meta.is_file() {
                continue;
            }
            if files.len() >= MAX_SCAN_FILES {
                truncated = true;
                break;
            }
            let size_bytes = meta.len();
            let modified_unix = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let language = detect_language(&ext, name).to_string();
            let (line_count, is_binary) = count_lines_safe(&path, size_bytes, &ext);
            let dir_rel = path
                .parent()
                .map(|p| normalize_rel(&canonical, p))
                .unwrap_or_default();

            files.push(FileEntry {
                id: next_id,
                rel_path: rel,
                name: name.to_string(),
                dir_rel,
                language,
                size_bytes,
                line_count,
                is_binary,
                modified_unix,
            });
            next_id += 1;
        }
        if truncated {
            break;
        }
    }

    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    cleanup_candidates.sort_by_key(|a| Reverse(a.size_bytes));

    let total_bytes: u64 = files.iter().map(|f| f.size_bytes).sum();
    let total_lines: usize = files.iter().map(|f| f.line_count).sum();
    let languages = aggregate_languages(&files, total_bytes);

    ScanSnapshot {
        root: canonical.display().to_string(),
        files,
        total_bytes,
        total_lines,
        languages,
        cleanup_candidates,
        truncated,
        skipped_dirs,
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn language_color(language: &str) -> Color {
    match language {
        "Rust" => Color::rgb(234, 88, 12),
        "TypeScript" => Color::rgb(59, 130, 246),
        "JavaScript" => Color::rgb(234, 179, 8),
        "Markdown" => Color::rgb(16, 185, 129),
        "TOML" | "JSON" | "YAML" => Color::rgb(168, 85, 247),
        "CSS" | "HTML" => Color::rgb(236, 72, 153),
        "Shell" | "Python" => Color::rgb(34, 197, 94),
        _ => Color::rgb(100, 116, 139),
    }
}

fn normalize_rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn is_build_cache_dir(name: &str) -> bool {
    matches!(
        name,
        "target"
            | "node_modules"
            | "dist"
            | "build"
            | ".next"
            | ".turbo"
            | ".cache"
            | "__pycache__"
    )
}

fn measure_dir_budget(root: &Path, max_entries: usize) -> (u64, usize) {
    let mut bytes = 0u64;
    let mut count = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                bytes = bytes.saturating_add(meta.len());
                count += 1;
            }
            if count >= max_entries {
                return (bytes, count);
            }
        }
    }
    (bytes, count)
}

fn detect_language(ext: &str, name: &str) -> &'static str {
    match ext {
        "rs" => "Rust",
        "ts" | "tsx" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "md" | "mdx" => "Markdown",
        "toml" => "TOML",
        "json" | "jsonc" => "JSON",
        "yml" | "yaml" => "YAML",
        "css" | "scss" => "CSS",
        "html" | "htm" => "HTML",
        "sh" | "zsh" | "bash" | "ps1" => "Shell",
        "py" => "Python",
        "sql" => "SQL",
        "wgsl" | "glsl" | "vert" | "frag" => "Shader",
        _ if name == "Dockerfile" || name == "Makefile" => "Config",
        _ => "Other",
    }
}

fn count_lines_safe(path: &Path, size_bytes: u64, ext: &str) -> (usize, bool) {
    let known_binary = matches!(
        ext,
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "ico"
            | "icns"
            | "webp"
            | "pdf"
            | "zip"
            | "gz"
            | "tar"
            | "wasm"
            | "exe"
            | "dll"
            | "so"
            | "dylib"
            | "rlib"
            | "o"
            | "bin"
            | "ttf"
            | "otf"
            | "woff"
            | "woff2"
            | "mp4"
            | "mp3"
            | "sqlite"
            | "db"
    );
    if known_binary || size_bytes > MAX_LINE_SCAN_BYTES {
        return (0, true);
    }
    let Ok(bytes) = fs::read(path) else {
        return (0, true);
    };
    if bytes.iter().take(1024).any(|&b| b == 0) {
        return (0, true);
    }
    if bytes.is_empty() {
        return (0, false);
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count();
    let lines = if bytes.last() == Some(&b'\n') {
        newlines
    } else {
        newlines + 1
    };
    (lines, false)
}

fn aggregate_languages(files: &[FileEntry], total_bytes: u64) -> Vec<LanguageStat> {
    let mut map: HashMap<String, (usize, u64, usize)> = HashMap::new();
    for f in files {
        let e = map.entry(f.language.clone()).or_insert((0, 0, 0));
        e.0 += 1;
        e.1 = e.1.saturating_add(f.size_bytes);
        e.2 += f.line_count;
    }
    let denom = total_bytes.max(1) as f32;
    let mut stats: Vec<LanguageStat> = map
        .into_iter()
        .map(|(language, (files, bytes, lines))| LanguageStat {
            language,
            files,
            bytes,
            lines,
            share: (bytes as f32 / denom).clamp(0.0, 1.0),
        })
        .collect();
    stats.sort_by_key(|a| Reverse(a.bytes));
    stats
}
