//! `latest.json` update manifest schema, SemVer comparison, HTTPS URL enforcement,
//! and canonical Ed25519 signing payload generation.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::crypto::{constant_time_eq, hex_decode_array, hex_encode, sha256};
use super::ed25519::{ed25519_sign, ed25519_verify};
use super::json::{escape_json_str, optional_str, parse_json, push_escaped, require_str};
use super::state::UpdaterError;

/// Validates that `url` strictly uses `https://` with a non-empty host and no control chars.
pub fn validate_https_url(url: &str) -> Result<(), UpdaterError> {
    let trimmed = url.trim();
    if trimmed != url || trimmed.is_empty() {
        return Err(UpdaterError::InsecureUrl {
            url: url.to_string(),
        });
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err(UpdaterError::InsecureUrl {
            url: url.to_string(),
        });
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port.split(':').next().unwrap_or("");
    if host.is_empty()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(UpdaterError::InsecureUrl {
            url: url.to_string(),
        });
    }
    Ok(())
}

/// Parsed Semantic Version (`major.minor.patch[-prerelease][+build]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre_release: Option<String>,
}

impl SemVer {
    pub fn parse(input: &str) -> Result<Self, UpdaterError> {
        let trimmed = input.trim();
        let core_and_pre = trimmed.strip_prefix('v').unwrap_or(trimmed);
        let core_and_pre = core_and_pre.split('+').next().unwrap_or("");
        let (core, pre_release) = match core_and_pre.split_once('-') {
            Some((c, pre)) if !pre.is_empty() => (c, Some(pre.to_string())),
            Some(_) => {
                return Err(UpdaterError::InvalidManifest {
                    reason: format!("invalid semver `{input}`: empty pre-release"),
                });
            }
            None => (core_and_pre, None),
        };
        let mut parts = core.split('.');
        let major = parse_u64_part(parts.next(), input)?;
        let minor = parse_u64_part(parts.next(), input)?;
        let patch = parse_u64_part(parts.next(), input)?;
        if parts.next().is_some() {
            return Err(UpdaterError::InvalidManifest {
                reason: format!("invalid semver `{input}`: too many numeric components"),
            });
        }
        Ok(Self {
            major,
            minor,
            patch,
            pre_release,
        })
    }
}

fn parse_u64_part(part: Option<&str>, full: &str) -> Result<u64, UpdaterError> {
    let raw = part.ok_or_else(|| UpdaterError::InvalidManifest {
        reason: format!("invalid semver `{full}`"),
    })?;
    if raw.is_empty() || (raw.len() > 1 && raw.starts_with('0')) {
        return Err(UpdaterError::InvalidManifest {
            reason: format!("invalid semver component `{raw}` in `{full}`"),
        });
    }
    raw.parse::<u64>()
        .map_err(|_| UpdaterError::InvalidManifest {
            reason: format!("invalid semver numeric component `{raw}` in `{full}`"),
        })
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre_release, &other.pre_release) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prerelease(a: &str, b: &str) -> Ordering {
    for (pa, pb) in a.split('.').zip(b.split('.')) {
        let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => pa.cmp(pb),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    a.split('.').count().cmp(&b.split('.').count())
}

/// Platform-specific downloadable update artifact entry in `latest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateTargetArtifact {
    pub url: String,
    pub delta_url: Option<String>,
    pub sha256: String,
    pub signature_ed25519: String,
    pub format: String,
}

impl UpdateTargetArtifact {
    pub fn validate(&self, target_key: &str) -> Result<(), UpdaterError> {
        validate_https_url(&self.url)?;
        if let Some(delta) = &self.delta_url {
            validate_https_url(delta)?;
        }
        let _ = hex_decode_array::<32>(&self.sha256, &format!("target `{target_key}` sha256"))?;
        let _ = hex_decode_array::<64>(
            &self.signature_ed25519,
            &format!("target `{target_key}` signature_ed25519"),
        )?;
        if self.format.trim().is_empty() {
            return Err(UpdaterError::InvalidManifest {
                reason: format!("target `{target_key}` format must not be empty"),
            });
        }
        Ok(())
    }
}

/// Standard `latest.json` update manifest shared by desktop updater and release signing CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateManifest {
    pub version: String,
    pub release_notes: String,
    pub published_at: String,
    pub targets: BTreeMap<String, UpdateTargetArtifact>,
}

impl UpdateManifest {
    pub fn parse_semver(&self) -> Result<SemVer, UpdaterError> {
        SemVer::parse(&self.version)
    }

    pub fn validate(&self) -> Result<(), UpdaterError> {
        let _ = self.parse_semver()?;
        if self.published_at.trim().is_empty() {
            return Err(UpdaterError::InvalidManifest {
                reason: "published_at must not be empty".to_string(),
            });
        }
        if self.targets.is_empty() {
            return Err(UpdaterError::InvalidManifest {
                reason: "targets must contain at least one platform entry".to_string(),
            });
        }
        for (target_key, artifact) in &self.targets {
            if target_key.trim().is_empty() {
                return Err(UpdaterError::InvalidManifest {
                    reason: "target key must not be empty".to_string(),
                });
            }
            artifact.validate(target_key)?;
        }
        Ok(())
    }

    /// Produces the deterministic canonical JSON byte payload covered by the detached Ed25519
    /// manifest signature. Keys are sorted lexicographically with zero extraneous whitespace.
    pub fn canonical_signing_payload(&self) -> Vec<u8> {
        let mut out = String::with_capacity(512);
        out.push_str("{\"published_at\":\"");
        push_escaped(&mut out, &self.published_at);
        out.push_str("\",\"release_notes\":\"");
        push_escaped(&mut out, &self.release_notes);
        out.push_str("\",\"targets\":{");
        for (idx, (key, art)) in self.targets.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            push_escaped(&mut out, key);
            out.push_str("\":{\"delta_url\":");
            match &art.delta_url {
                Some(delta) => {
                    out.push('"');
                    push_escaped(&mut out, delta);
                    out.push('"');
                }
                None => out.push_str("null"),
            }
            out.push_str(",\"format\":\"");
            push_escaped(&mut out, &art.format);
            out.push_str("\",\"sha256\":\"");
            push_escaped(&mut out, &art.sha256.to_ascii_lowercase());
            out.push_str("\",\"signature_ed25519\":\"");
            push_escaped(&mut out, &art.signature_ed25519.to_ascii_lowercase());
            out.push_str("\",\"url\":\"");
            push_escaped(&mut out, &art.url);
            out.push_str("\"}");
        }
        out.push_str("},\"version\":\"");
        push_escaped(&mut out, &self.version);
        out.push_str("\"}");
        out.into_bytes()
    }

    /// Serializes the manifest into human-readable JSON (`latest.json`).
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(512);
        out.push_str("{\n");
        let _ = writeln!(
            out,
            "  \"version\": \"{}\",",
            escape_json_str(&self.version)
        );
        let _ = writeln!(
            out,
            "  \"release_notes\": \"{}\",",
            escape_json_str(&self.release_notes)
        );
        let _ = writeln!(
            out,
            "  \"published_at\": \"{}\",",
            escape_json_str(&self.published_at)
        );
        out.push_str("  \"targets\": {\n");
        let total = self.targets.len();
        for (idx, (key, art)) in self.targets.iter().enumerate() {
            let comma = if idx + 1 < total { "," } else { "" };
            let _ = writeln!(out, "    \"{}\": {{", escape_json_str(key));
            let _ = writeln!(out, "      \"url\": \"{}\",", escape_json_str(&art.url));
            match &art.delta_url {
                Some(delta) => {
                    let _ = writeln!(out, "      \"delta_url\": \"{}\",", escape_json_str(delta));
                }
                None => out.push_str("      \"delta_url\": null,\n"),
            }
            let _ = writeln!(
                out,
                "      \"sha256\": \"{}\",",
                escape_json_str(&art.sha256)
            );
            let _ = writeln!(
                out,
                "      \"signature_ed25519\": \"{}\",",
                escape_json_str(&art.signature_ed25519)
            );
            let _ = writeln!(
                out,
                "      \"format\": \"{}\"",
                escape_json_str(&art.format)
            );
            let _ = writeln!(out, "    }}{comma}");
        }
        out.push_str("  }\n}\n");
        out
    }

    /// Parses a `latest.json` payload using the zero-dependency strict JSON parser.
    pub fn from_json(input: &str) -> Result<Self, UpdaterError> {
        let root = parse_json(input)?;
        let obj = root.as_object()?;
        let version = require_str(obj, "version")?;
        let release_notes = require_str(obj, "release_notes")?;
        let published_at = require_str(obj, "published_at")?;
        let targets_val = obj
            .get("targets")
            .ok_or_else(|| UpdaterError::InvalidManifest {
                reason: "missing `targets` object".to_string(),
            })?;
        let targets_obj = targets_val.as_object()?;
        let mut targets = BTreeMap::new();
        for (target_key, val) in targets_obj {
            let t = val.as_object()?;
            let url = require_str(t, "url")?;
            let delta_url = optional_str(t, "delta_url")?;
            let sha256_str = require_str(t, "sha256")?;
            let signature_ed25519 = require_str(t, "signature_ed25519")?;
            let format = require_str(t, "format")?;
            targets.insert(
                target_key.clone(),
                UpdateTargetArtifact {
                    url,
                    delta_url,
                    sha256: sha256_str,
                    signature_ed25519,
                    format,
                },
            );
        }
        Ok(Self {
            version,
            release_notes,
            published_at,
            targets,
        })
    }

    /// Signs `canonical_signing_payload()` with `seed` and returns the lowercase hex signature.
    pub fn sign_manifest(&self, seed: &[u8; 32]) -> String {
        let sig = ed25519_sign(seed, &self.canonical_signing_payload());
        hex_encode(&sig)
    }

    /// Verifies the detached Ed25519 signature over `canonical_signing_payload()`.
    pub fn verify_manifest_signature(
        &self,
        public_key: &[u8; 32],
        signature_hex: &str,
    ) -> Result<(), UpdaterError> {
        let sig =
            hex_decode_array::<64>(signature_hex, "manifest signature_ed25519").map_err(|err| {
                UpdaterError::InvalidSignature {
                    context: err.to_string(),
                }
            })?;
        let payload = self.canonical_signing_payload();
        if !ed25519_verify(public_key, &payload, &sig) {
            return Err(UpdaterError::InvalidSignature {
                context: "manifest Ed25519 signature verification failed".to_string(),
            });
        }
        Ok(())
    }

    /// Verifies SHA-256 digest and Ed25519 signature for a downloaded target artifact payload.
    pub fn verify_artifact(
        &self,
        target_key: &str,
        public_key: &[u8; 32],
        payload: &[u8],
    ) -> Result<(), UpdaterError> {
        let artifact =
            self.targets
                .get(target_key)
                .ok_or_else(|| UpdaterError::TargetNotFound {
                    target: target_key.to_string(),
                })?;
        let expected_hash = hex_decode_array::<32>(&artifact.sha256, "artifact sha256")?;
        let actual_hash = sha256(payload);
        if !constant_time_eq(&expected_hash, &actual_hash) {
            return Err(UpdaterError::ChecksumMismatch {
                expected: hex_encode(&expected_hash),
                actual: hex_encode(&actual_hash),
            });
        }
        let sig = hex_decode_array::<64>(&artifact.signature_ed25519, "artifact signature_ed25519")
            .map_err(|err| UpdaterError::InvalidSignature {
                context: err.to_string(),
            })?;
        if !ed25519_verify(public_key, payload, &sig) {
            return Err(UpdaterError::InvalidSignature {
                context: format!("artifact Ed25519 signature failed for target `{target_key}`"),
            });
        }
        Ok(())
    }
}
