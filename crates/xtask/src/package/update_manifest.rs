//! Ed25519-signed `latest.json` update manifest generator for desktop releases (ADR-0031 §2).
//!
//! Produces `latest.json` and detached `latest.json.sig` whose canonical signing payload matches
//! `ironside_platform::updater::UpdateManifest::canonical_signing_payload` byte-for-byte, while
//! enforcing HTTPS URLs, zero Web DOM artifacts, and zero `ironside-debug` residue.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use super::crypto::hash::{hex_decode_array, hex_encode, sha256_hex};
use super::crypto::{ed25519_public_key_from_seed, ed25519_sign, ed25519_verify};
use crate::release::residue::verify_binary_no_debug_residue;
use crate::release::version::validate_semver;
use crate::release::web_guard::scan_package_dir_for_web_artifacts;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UpdateManifestArgs {
    pub(crate) version: String,
    pub(crate) target: String,
    pub(crate) url: String,
    pub(crate) delta_url: Option<String>,
    pub(crate) format: String,
    pub(crate) artifact: PathBuf,
    pub(crate) signing_key_hex: String,
    pub(crate) release_notes: String,
    pub(crate) published_at: String,
    pub(crate) out_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UpdateManifestCommand {
    Help,
    Run(Box<UpdateManifestArgs>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SignedManifestReport {
    pub(crate) manifest_path: PathBuf,
    pub(crate) signature_path: PathBuf,
    pub(crate) public_key_hex: String,
    pub(crate) artifact_sha256: String,
    pub(crate) manifest_signature_hex: String,
}

pub(crate) fn print_update_manifest_help() {
    println!(
        "Ironside 桌面自动更新清单签名生成工具 (ADR-0031)\n\n\
         用法:\n\
         \x20 cargo run -p ironside-xtask -- update-manifest \\\n\
         \x20   --version <semver> --target <target-triple> --url <https://...> \\\n\
         \x20   --format <dmg|msi|appimage|deb> --artifact <file> \\\n\
         \x20   --signing-key <64-hex-ed25519-seed> --out <dir> \\\n\
         \x20   [--delta-url <https://...>] [--notes <text>] [--published-at <iso8601>]"
    );
}

pub(crate) fn parse_update_manifest_args(args: &[String]) -> Result<UpdateManifestCommand, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        return Ok(UpdateManifestCommand::Help);
    }

    let mut version = None;
    let mut target = None;
    let mut url = None;
    let mut delta_url = None;
    let mut format = None;
    let mut artifact = None;
    let mut signing_key_hex = None;
    let mut release_notes = String::from("Native six-platform release");
    let mut published_at = String::from("2026-12-25T00:00:00Z");
    let mut out_dir = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => return Ok(UpdateManifestCommand::Help),
            "--version" => {
                i += 1;
                version = Some(take_val(args, i, "--version")?);
            }
            "--target" => {
                i += 1;
                target = Some(take_val(args, i, "--target")?);
            }
            "--url" => {
                i += 1;
                url = Some(take_val(args, i, "--url")?);
            }
            "--delta-url" => {
                i += 1;
                delta_url = Some(take_val(args, i, "--delta-url")?);
            }
            "--format" => {
                i += 1;
                format = Some(take_val(args, i, "--format")?);
            }
            "--artifact" => {
                i += 1;
                artifact = Some(PathBuf::from(take_val(args, i, "--artifact")?));
            }
            "--signing-key" => {
                i += 1;
                signing_key_hex = Some(take_val(args, i, "--signing-key")?);
            }
            "--notes" => {
                i += 1;
                release_notes = take_val(args, i, "--notes")?;
            }
            "--published-at" => {
                i += 1;
                published_at = take_val(args, i, "--published-at")?;
            }
            "--out" => {
                i += 1;
                out_dir = Some(PathBuf::from(take_val(args, i, "--out")?));
            }
            other => return Err(format!("未知 update-manifest 参数 `{other}`")),
        }
        i += 1;
    }

    let version = version.ok_or("缺少必需参数 `--version`")?;
    validate_semver(&version)?;
    let target = target.ok_or("缺少必需参数 `--target`")?;
    let url = url.ok_or("缺少必需参数 `--url`")?;
    validate_https_url(&url)?;
    if let Some(delta) = &delta_url {
        validate_https_url(delta)?;
    }
    let format = format.ok_or("缺少必需参数 `--format`")?;
    let artifact = artifact.ok_or("缺少必需参数 `--artifact`")?;
    let signing_key_hex = signing_key_hex.ok_or("缺少必需参数 `--signing-key`")?;
    let out_dir = out_dir.ok_or("缺少必需参数 `--out`")?;

    Ok(UpdateManifestCommand::Run(Box::new(UpdateManifestArgs {
        version,
        target,
        url,
        delta_url,
        format,
        artifact,
        signing_key_hex,
        release_notes,
        published_at,
        out_dir,
    })))
}

fn take_val(args: &[String], idx: usize, flag: &str) -> Result<String, String> {
    args.get(idx)
        .cloned()
        .ok_or_else(|| format!("参数 `{flag}` 缺少取值"))
}

fn validate_https_url(url: &str) -> Result<(), String> {
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(format!("更新 URL 必须使用 https:// 协议: `{url}`"));
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    if host.is_empty()
        || url
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(format!("无效 HTTPS 更新 URL: `{url}`"));
    }
    Ok(())
}

/// Generates Ed25519-signed `latest.json` and `latest.json.sig` after auditing the artifact for
/// zero Web DOM files and zero `ironside-debug` residue.
pub(crate) fn execute_update_manifest(
    args: &UpdateManifestArgs,
) -> Result<SignedManifestReport, String> {
    validate_semver(&args.version)?;
    validate_https_url(&args.url)?;
    if let Some(delta) = &args.delta_url {
        validate_https_url(delta)?;
    }

    // 1. Audit artifact against ADR-0026 zero Web DOM & ADR-0019 zero Debug residue rules.
    let web_offenders = scan_package_dir_for_web_artifacts(&args.artifact)?;
    if !web_offenders.is_empty() {
        return Err(format!(
            "更新产物 `{}` 检测到禁止的 Web DOM/浏览器运行时文件: {:?}",
            args.artifact.display(),
            web_offenders
        ));
    }
    verify_binary_no_debug_residue(&args.artifact)?;

    // 2. Hash & sign artifact bytes.
    let artifact_bytes = fs::read(&args.artifact)
        .map_err(|e| format!("读取更新产物 `{}` 失败: {e}", args.artifact.display()))?;
    let seed: [u8; 32] = hex_decode_array(&args.signing_key_hex, "--signing-key")?;
    let public_key = ed25519_public_key_from_seed(&seed);
    let artifact_sha256 = sha256_hex(&artifact_bytes);
    let artifact_sig = ed25519_sign(&seed, &artifact_bytes);
    let artifact_sig_hex = hex_encode(&artifact_sig);

    // 3. Build deterministic canonical payload matching `ironside_platform::updater::UpdateManifest`.
    let mut targets = BTreeMap::new();
    targets.insert(
        args.target.clone(),
        (
            args.url.clone(),
            args.delta_url.clone(),
            artifact_sha256.clone(),
            artifact_sig_hex.clone(),
            args.format.clone(),
        ),
    );
    let canonical = build_canonical_signing_payload(
        &args.version,
        &args.release_notes,
        &args.published_at,
        &targets,
    );
    let manifest_sig = ed25519_sign(&seed, &canonical);
    if !ed25519_verify(&public_key, &canonical, &manifest_sig) {
        return Err("Ed25519 自检验签失败".to_string());
    }
    let manifest_signature_hex = hex_encode(&manifest_sig);

    let manifest_json = render_manifest_json(
        &args.version,
        &args.release_notes,
        &args.published_at,
        &targets,
    );

    fs::create_dir_all(&args.out_dir)
        .map_err(|e| format!("创建输出目录 `{}` 失败: {e}", args.out_dir.display()))?;
    let manifest_path = args.out_dir.join("latest.json");
    let signature_path = args.out_dir.join("latest.json.sig");
    fs::write(&manifest_path, &manifest_json)
        .map_err(|e| format!("写入 `{}` 失败: {e}", manifest_path.display()))?;
    fs::write(&signature_path, format!("{manifest_signature_hex}\n"))
        .map_err(|e| format!("写入 `{}` 失败: {e}", signature_path.display()))?;

    let out_offenders = scan_package_dir_for_web_artifacts(&args.out_dir)?;
    if !out_offenders.is_empty() {
        return Err(format!(
            "输出目录 `{}` 存在禁止的 Web DOM 文件: {:?}",
            args.out_dir.display(),
            out_offenders
        ));
    }

    Ok(SignedManifestReport {
        manifest_path,
        signature_path,
        public_key_hex: hex_encode(&public_key),
        artifact_sha256,
        manifest_signature_hex,
    })
}

pub(crate) fn run_update_manifest(args: &UpdateManifestArgs) -> Result<(), String> {
    let report = execute_update_manifest(args)?;
    println!(
        "[OK] 已生成签名桌面更新清单:\n  manifest: {}\n  signature: {}\n  public_key_ed25519: {}\n  artifact_sha256: {}",
        report.manifest_path.display(),
        report.signature_path.display(),
        report.public_key_hex,
        report.artifact_sha256
    );
    Ok(())
}

type TargetTuple = (String, Option<String>, String, String, String);

fn build_canonical_signing_payload(
    version: &str,
    release_notes: &str,
    published_at: &str,
    targets: &BTreeMap<String, TargetTuple>,
) -> Vec<u8> {
    let mut out = String::with_capacity(512);
    out.push_str("{\"published_at\":\"");
    push_escaped(&mut out, published_at);
    out.push_str("\",\"release_notes\":\"");
    push_escaped(&mut out, release_notes);
    out.push_str("\",\"targets\":{");
    for (idx, (key, (url, delta_url, sha256, sig, format))) in targets.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('"');
        push_escaped(&mut out, key);
        out.push_str("\":{\"delta_url\":");
        match delta_url {
            Some(delta) => {
                out.push('"');
                push_escaped(&mut out, delta);
                out.push('"');
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"format\":\"");
        push_escaped(&mut out, format);
        out.push_str("\",\"sha256\":\"");
        push_escaped(&mut out, &sha256.to_ascii_lowercase());
        out.push_str("\",\"signature_ed25519\":\"");
        push_escaped(&mut out, &sig.to_ascii_lowercase());
        out.push_str("\",\"url\":\"");
        push_escaped(&mut out, url);
        out.push_str("\"}");
    }
    out.push_str("},\"version\":\"");
    push_escaped(&mut out, version);
    out.push_str("\"}");
    out.into_bytes()
}

fn render_manifest_json(
    version: &str,
    release_notes: &str,
    published_at: &str,
    targets: &BTreeMap<String, TargetTuple>,
) -> String {
    let mut out = String::with_capacity(512);
    out.push_str("{\n");
    let _ = writeln!(out, "  \"version\": \"{}\",", escape_json(version));
    let _ = writeln!(
        out,
        "  \"release_notes\": \"{}\",",
        escape_json(release_notes)
    );
    let _ = writeln!(
        out,
        "  \"published_at\": \"{}\",",
        escape_json(published_at)
    );
    out.push_str("  \"targets\": {\n");
    for (idx, (key, (url, delta_url, sha256, sig, format))) in targets.iter().enumerate() {
        let _ = writeln!(out, "    \"{}\": {{", escape_json(key));
        let _ = writeln!(out, "      \"url\": \"{}\",", escape_json(url));
        if let Some(delta) = delta_url {
            let _ = writeln!(out, "      \"delta_url\": \"{}\",", escape_json(delta));
        } else {
            out.push_str("      \"delta_url\": null,\n");
        }
        let _ = writeln!(out, "      \"sha256\": \"{}\",", escape_json(sha256));
        let _ = writeln!(
            out,
            "      \"signature_ed25519\": \"{}\",",
            escape_json(sig)
        );
        let _ = writeln!(out, "      \"format\": \"{}\"", escape_json(format));
        let comma = if idx + 1 < targets.len() { "," } else { "" };
        let _ = writeln!(out, "    }}{comma}");
    }
    out.push_str("  }\n}\n");
    out
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    push_escaped(&mut out, s);
    out
}

fn push_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_manifest_signs_verifies_and_rejects_debug_or_http() {
        let tmp = std::env::temp_dir().join(format!(
            "ironside-xtask-update-manifest-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let artifact = tmp.join("ironside-demo.dmg");
        fs::write(&artifact, b"clean native release dmg payload v0.7.0").unwrap();
        let out_dir = tmp.join("out");
        let seed_hex = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";

        let args = UpdateManifestArgs {
            version: "0.7.0".into(),
            target: "macos-aarch64".into(),
            url: "https://releases.ironside.rs/v0.7.0/ironside-demo.dmg".into(),
            delta_url: None,
            format: "dmg".into(),
            artifact: artifact.clone(),
            signing_key_hex: seed_hex.into(),
            release_notes: "Signed release".into(),
            published_at: "2026-12-25T00:00:00Z".into(),
            out_dir: out_dir.clone(),
        };
        let report = execute_update_manifest(&args).expect("generate signed manifest");
        assert!(report.manifest_path.exists());
        assert!(report.signature_path.exists());
        assert_eq!(report.public_key_hex.len(), 64);
        assert_eq!(report.manifest_signature_hex.len(), 128);
        let json = fs::read_to_string(&report.manifest_path).unwrap();
        assert!(json.contains("\"version\": \"0.7.0\""));
        assert!(json.contains(&report.artifact_sha256));

        // Plain HTTP must be rejected.
        let mut bad_http = args.clone();
        bad_http.url = "http://releases.ironside.rs/v0.7.0/ironside-demo.dmg".into();
        assert!(execute_update_manifest(&bad_http).is_err());

        // Artifact containing debug residue must be rejected.
        let dirty = tmp.join("dirty.dmg");
        fs::write(&dirty, b"binary with ironside_debug::DebugRingBuffer leak").unwrap();
        let mut bad_dirty = args;
        bad_dirty.artifact = dirty;
        assert!(execute_update_manifest(&bad_dirty).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }
}
