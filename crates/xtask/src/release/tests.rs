use super::version::{
    CliCommand, ReleaseArgs, bump_workspace_cargo_toml, parse_args, validate_semver,
};

#[test]
fn validate_semver_accepts_valid_and_rejects_invalid() {
    assert!(validate_semver("0.3.0").is_ok());
    assert!(validate_semver("1.2.3-alpha.1").is_ok());
    assert!(validate_semver("0.10.0-rc.2").is_ok());

    let err = validate_semver("v0.3.0").unwrap_err();
    assert!(err.contains("0.3.0"));
    for bad in ["0.3", "0.3.x", "0.3.0-", ""] {
        assert!(validate_semver(bad).is_err(), "expected error for `{bad}`");
    }
}

#[test]
fn parse_args_handles_help_flags_and_conflicts() {
    assert_eq!(parse_args(&[]), Ok(CliCommand::Help));
    assert_eq!(
        parse_args(&["release".into(), "0.3.0".into(), "--dry-run".into()]),
        Ok(CliCommand::Release(ReleaseArgs {
            version: "0.3.0".into(),
            dry_run: true,
            push: false,
        }))
    );
    assert_eq!(
        parse_args(&["release".into(), "0.3.0-alpha.1".into(), "--push".into()]),
        Ok(CliCommand::Release(ReleaseArgs {
            version: "0.3.0-alpha.1".into(),
            dry_run: false,
            push: true,
        }))
    );
    assert!(
        parse_args(&[
            "release".into(),
            "0.3.0".into(),
            "--dry-run".into(),
            "--push".into()
        ])
        .is_err()
    );
    assert!(parse_args(&["unknown".into()]).is_err());
}

#[test]
fn bump_workspace_cargo_toml_updates_only_workspace_and_ironside_deps() {
    let sample = "\
[workspace]
resolver = \"3\"

[workspace.package]
version = \"0.2.0\"
edition = \"2024\"
rust-version = \"1.85\"

[workspace.dependencies]
# Internal
ironside-types = { path = \"crates/foundation/ironside-types\", version = \"0.2.0\" }
ironside-runtime = { path = \"crates/runtime/ironside-runtime\", version = \"0.2.0\" }

# External (must stay untouched)
winit = \"0.30\"
some-dep = { version = \"1.2.3\" }
";

    let (updated, count) = bump_workspace_cargo_toml(sample, "0.3.0").unwrap();
    assert_eq!(count, 2);
    assert!(updated.contains("version = \"0.3.0\"\nedition = \"2024\""));
    assert!(updated.contains(
        "ironside-types = { path = \"crates/foundation/ironside-types\", version = \"0.3.0\" }"
    ));
    assert!(updated.contains(
        "ironside-runtime = { path = \"crates/runtime/ironside-runtime\", version = \"0.3.0\" }"
    ));
    assert!(updated.contains("winit = \"0.30\""));
    assert!(updated.contains("some-dep = { version = \"1.2.3\" }"));
    assert!(updated.contains("# External (must stay untouched)"));
}
