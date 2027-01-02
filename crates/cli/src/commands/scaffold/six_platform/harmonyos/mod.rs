//! HarmonyOS ArkUI consumer project generated for the six-platform template.
//!
//! The generated entry module consumes `@ironside/shell` as an ohpm HAR
//! dependency (`file:../vendor/ironside.har`) instead of copying workspace
//! sources (ADR-0048).

mod arkui;
mod scripts;

pub(super) fn render_harmonyos_files(crate_name: &str) -> Vec<(String, String)> {
    let slug: String = crate_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let mut files = arkui::render_arkui_project(crate_name, &slug);
    files.extend(scripts::render_project_scripts(crate_name));
    files
}
