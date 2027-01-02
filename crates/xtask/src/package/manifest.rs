//! Zero-dependency JSON structured artifact manifest renderer for mobile & HarmonyOS targets.

use std::fmt::Write as _;

use super::PackageArgs;

pub(crate) struct ArtifactManifestSpec<'a> {
    pub(crate) target: &'a str,
    pub(crate) args: &'a PackageArgs,
    pub(crate) build_script: &'a str,
    pub(crate) script_present: bool,
    pub(crate) env_check_script: &'a str,
    pub(crate) cargo_targets: &'a [&'a str],
    pub(crate) expected_artifacts: &'a [String],
    pub(crate) contract_files: &'a [&'a str],
    pub(crate) sdk_checks: &'a [(String, bool, String)],
    pub(crate) staged_files: &'a [String],
    pub(crate) debug_residue_status: &'a str,
}

pub(crate) fn render_artifact_manifest_json(spec: &ArtifactManifestSpec<'_>) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str("{\n");
    push_kv_str(&mut out, 2, "schema_version", "1.0", true);
    push_kv_str(&mut out, 2, "target", spec.target, true);
    push_kv_str(&mut out, 2, "app_name", &spec.args.name, true);
    push_kv_str(&mut out, 2, "bin", &spec.args.bin, true);
    push_kv_str(&mut out, 2, "bundle_id", &spec.args.bundle_id, true);
    push_kv_str(&mut out, 2, "version", &spec.args.version, true);
    match &spec.args.scheme {
        Some(scheme) => push_kv_str(&mut out, 2, "scheme", scheme, true),
        None => out.push_str("  \"scheme\": null,\n"),
    }

    out.push_str("  \"workflow\": {\n");
    push_kv_str(&mut out, 4, "build_script", spec.build_script, true);
    let _ = writeln!(out, "    \"script_present\": {},", spec.script_present);
    push_kv_str(&mut out, 4, "env_check_script", spec.env_check_script, true);
    push_str_array(
        &mut out,
        4,
        "cargo_features",
        &["--no-default-features", "--features", "bitmap"],
        true,
    );
    push_str_array(&mut out, 4, "cargo_targets", spec.cargo_targets, false);
    out.push_str("  },\n");

    out.push_str("  \"audits\": {\n");
    push_kv_str(&mut out, 4, "zero_web_dom_artifacts", "enforced", true);
    push_kv_str(&mut out, 4, "zero_preview_residue", "enforced", true);
    push_kv_str(
        &mut out,
        4,
        "zero_debug_residue",
        spec.debug_residue_status,
        true,
    );
    push_str_array(
        &mut out,
        4,
        "forbidden_deps",
        &[
            "winit",
            "ironside-debug",
            "ironside-devtools",
            "web-sys",
            "wasm-bindgen",
            "wasm-bindgen-futures",
            "js-sys",
            "wry",
            "webkit2gtk",
            "webview2-com",
            "tauri-runtime-wry",
        ],
        false,
    );
    out.push_str("  },\n");

    let expected_refs: Vec<&str> = spec.expected_artifacts.iter().map(String::as_str).collect();
    push_str_array(&mut out, 2, "expected_artifacts", &expected_refs, true);
    push_str_array(&mut out, 2, "contract_files", spec.contract_files, true);

    out.push_str("  \"sdk_checks\": [\n");
    for (idx, (tool, available, detail)) in spec.sdk_checks.iter().enumerate() {
        let comma = if idx + 1 < spec.sdk_checks.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "    {{ \"tool\": \"{}\", \"available\": {}, \"detail\": \"{}\" }}{comma}",
            json_escape(tool),
            available,
            json_escape(detail),
        );
    }
    out.push_str("  ],\n");

    let staged_refs: Vec<&str> = spec.staged_files.iter().map(String::as_str).collect();
    push_str_array(&mut out, 2, "staged_files", &staged_refs, false);
    out.push_str("}\n");
    out
}

fn push_kv_str(out: &mut String, indent: usize, key: &str, value: &str, trailing_comma: bool) {
    let pad = " ".repeat(indent);
    let comma = if trailing_comma { "," } else { "" };
    let _ = writeln!(
        out,
        "{pad}\"{}\": \"{}\"{comma}",
        json_escape(key),
        json_escape(value)
    );
}

fn push_str_array(
    out: &mut String,
    indent: usize,
    key: &str,
    items: &[&str],
    trailing_comma: bool,
) {
    let pad = " ".repeat(indent);
    let inner_pad = " ".repeat(indent + 2);
    let comma = if trailing_comma { "," } else { "" };
    if items.is_empty() {
        let _ = writeln!(out, "{pad}\"{}\": []{comma}", json_escape(key));
        return;
    }
    let _ = writeln!(out, "{pad}\"{}\": [", json_escape(key));
    for (idx, item) in items.iter().enumerate() {
        let item_comma = if idx + 1 < items.len() { "," } else { "" };
        let _ = writeln!(out, "{inner_pad}\"{}\"{item_comma}", json_escape(item));
    }
    let _ = writeln!(out, "{pad}]{comma}");
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            other => out.push(other),
        }
    }
    out
}
