//! Project scaffolding command (`is new <name> --template <minimal|desktop-agent|six-platform>`,
//! ADR-0038 §3).

mod six_platform;
mod templates;
#[cfg(test)]
mod tests;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::cli::args::ProjectTemplate;
use crate::cli::output::IoContext;

const EXIT_SCAFFOLD_ERROR: u8 = 1;

/// Validates a project crate name (lowercase ASCII alphanumerics, `-`, `_`, starting with a letter).
pub fn validate_project_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("project name must be 1..=64 characters".to_string());
    }
    let bytes = trimmed.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return Err("project name must start with an ASCII letter".to_string());
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(
            "project name may only contain ASCII letters, digits, `-`, and `_`".to_string(),
        );
    }
    Ok(trimmed.to_ascii_lowercase())
}

/// Runs `is new <name> --template <template> [--dir <parent>]`.
pub fn run_new<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    name: &str,
    template: ProjectTemplate,
    parent_dir: Option<PathBuf>,
) -> u8 {
    let base = parent_dir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    run_new_in(ctx, name, template, &base)
}

pub fn run_new_in<O: Write, E: Write>(
    ctx: &mut IoContext<'_, O, E>,
    name: &str,
    template: ProjectTemplate,
    parent_dir: &Path,
) -> u8 {
    let crate_name = match validate_project_name(name) {
        Ok(valid) => valid,
        Err(msg) => {
            return ctx.fail(
                "new",
                EXIT_SCAFFOLD_ERROR,
                "invalid_project_name",
                msg,
                Some("Use lowercase kebab-case or snake_case, e.g. `my-ironside-app`."),
                None,
            );
        }
    };

    let target_dir = parent_dir.join(&crate_name);
    if target_dir.exists() {
        return ctx.fail(
            "new",
            EXIT_SCAFFOLD_ERROR,
            "target_exists",
            format!("target directory `{}` already exists", target_dir.display()),
            Some("Choose a different project name or pass `--dir <empty-dir>`."),
            None,
        );
    }

    let files = templates::render_template_files(&crate_name, template);
    let mut created = Vec::with_capacity(files.len());
    for (rel_path, content) in &files {
        let abs = target_dir.join(rel_path);
        if let Some(parent) = abs.parent()
            && let Err(err) = fs::create_dir_all(parent)
        {
            return ctx.fail(
                "new",
                EXIT_SCAFFOLD_ERROR,
                "io_error",
                format!("failed to create `{}`: {err}", parent.display()),
                None,
                None,
            );
        }
        if let Err(err) = fs::write(&abs, content) {
            return ctx.fail(
                "new",
                EXIT_SCAFFOLD_ERROR,
                "io_error",
                format!("failed to write `{}`: {err}", abs.display()),
                None,
                None,
            );
        }
        created.push(rel_path.clone());
    }

    let template_str = match template {
        ProjectTemplate::Minimal => "minimal",
        ProjectTemplate::DesktopAgent => "desktop-agent",
        ProjectTemplate::SixPlatform => "six-platform",
    };

    let human = format!(
        "Created Ironside project `{crate_name}` (template: {template_str}) at {}\n  Files ({}):\n{}\nNext steps:\n  cd {}\n  is doctor\n  cargo run\n",
        target_dir.display(),
        created.len(),
        created
            .iter()
            .map(|f| format!("    - {f}"))
            .collect::<Vec<_>>()
            .join("\n"),
        target_dir.display(),
    );

    ctx.succeed(
        "new",
        json!({
            "project_name": crate_name,
            "template": template_str,
            "path": target_dir.display().to_string(),
            "files": created,
        }),
        &human,
    )
}
