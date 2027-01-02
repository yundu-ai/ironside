//! Zero-dependency workspace orchestrator CLI (`release`, `package`, `bindgen`, `update-manifest`).
//!
//! - `cargo release <version> [--dry-run] [--push]`
//! - `cargo xtask package <target> --name <AppName> --bin <bin_name> --version <semver> ...`
//! - `cargo xtask bindgen [--check]`
//! - `cargo xtask update-manifest --version <semver> --target <triple> --url <https://...> ...`

mod bindgen;
mod budget;
mod gate;
mod package;
mod release;

use std::env;
use std::process::ExitCode;

use bindgen::{BindgenCommand, parse_bindgen_args, print_bindgen_help, run_bindgen};
use gate::{GateCommand, parse_gate_args, print_gate_help, run_gate};
use package::update_manifest::{
    UpdateManifestCommand, parse_update_manifest_args, print_update_manifest_help,
    run_update_manifest,
};
use package::{PackageCommand, parse_package_args, print_package_help, run_package};
use release::gates::{print_verify_release_help, run_verify_release_cli};
use release::version::{CliCommand, parse_args};
use release::{print_audit_help, print_help, run_audit, run_release};

fn print_root_help() {
    print_help();
    println!("\n---\n");
    print_gate_help();
    println!("\n---\n");
    print_verify_release_help();
    println!("\n---\n");
    print_audit_help();
    println!("\n---\n");
    print_package_help();
    println!("\n---\n");
    print_bindgen_help();
    println!("\n---\n");
    print_update_manifest_help();
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.is_empty() || matches!(raw_args[0].as_str(), "-h" | "--help") {
        print_root_help();
        return ExitCode::SUCCESS;
    }

    if raw_args[0] == "gate" || raw_args[0].starts_with("gate:") {
        return match parse_gate_args(&raw_args[0], &raw_args[1..]) {
            Ok(GateCommand::Help) => {
                print_gate_help();
                ExitCode::SUCCESS
            }
            Ok(GateCommand::Run(opts)) => match run_gate(&opts) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("\n[gate 中止] {err}");
                    ExitCode::FAILURE
                }
            },
            Err(msg) => {
                eprintln!("参数错误: {msg}\n");
                print_gate_help();
                ExitCode::from(2)
            }
        };
    }

    if raw_args[0] == "verify-release" {
        return match run_verify_release_cli(&raw_args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("\n[verify-release 中止] {err}");
                ExitCode::FAILURE
            }
        };
    }

    if raw_args[0] == "audit" {
        if raw_args.iter().skip(1).any(|a| a == "-h" || a == "--help") {
            print_audit_help();
            return ExitCode::SUCCESS;
        }
        return match run_audit() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("\n[audit 中止] {err}");
                ExitCode::FAILURE
            }
        };
    }

    if raw_args[0] == "budget" {
        return match budget::run_budget(&raw_args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("\n[budget 中止] {err}");
                ExitCode::FAILURE
            }
        };
    }

    if raw_args[0] == "bindgen" {
        return match parse_bindgen_args(&raw_args[1..]) {
            Ok(BindgenCommand::Help) => {
                print_bindgen_help();
                ExitCode::SUCCESS
            }
            Ok(BindgenCommand::Run(args)) => match run_bindgen(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("\n[bindgen 中止] {err}");
                    ExitCode::FAILURE
                }
            },
            Err(msg) => {
                eprintln!("参数错误: {msg}\n");
                print_bindgen_help();
                ExitCode::from(2)
            }
        };
    }

    if raw_args[0] == "update-manifest" {
        return match parse_update_manifest_args(&raw_args[1..]) {
            Ok(UpdateManifestCommand::Help) => {
                print_update_manifest_help();
                ExitCode::SUCCESS
            }
            Ok(UpdateManifestCommand::Run(args)) => match run_update_manifest(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("\n[update-manifest 中止] {err}");
                    ExitCode::FAILURE
                }
            },
            Err(msg) => {
                eprintln!("参数错误: {msg}\n");
                print_update_manifest_help();
                ExitCode::from(2)
            }
        };
    }

    if raw_args[0] == "package" {
        return match parse_package_args(&raw_args[1..]) {
            Ok(PackageCommand::Help) => {
                print_package_help();
                ExitCode::SUCCESS
            }
            Ok(PackageCommand::Run(args)) => match run_package(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("\n[打包中止] {err}");
                    ExitCode::FAILURE
                }
            },
            Err(msg) => {
                eprintln!("参数错误: {msg}\n");
                print_package_help();
                ExitCode::from(2)
            }
        };
    }

    let cmd = match parse_args(&raw_args) {
        Ok(cmd) => cmd,
        Err(msg) => {
            eprintln!("参数错误: {msg}\n");
            print_root_help();
            return ExitCode::from(2);
        }
    };

    match cmd {
        CliCommand::Help => {
            print_root_help();
            ExitCode::SUCCESS
        }
        CliCommand::Release(args) => match run_release(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("\n[发布中止] {err}");
                ExitCode::FAILURE
            }
        },
    }
}
