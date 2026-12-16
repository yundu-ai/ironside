//! Zero-dependency release CLI (`cargo release <version> [--dry-run] [--push]`).
//!
//! Syncs workspace versions, refreshes `Cargo.lock`, runs all CI quality gates and
//! `cargo publish --dry-run`, and creates the release commit, tag, and optional push.

mod release;

use std::env;
use std::process::ExitCode;

use release::version::{CliCommand, parse_args};
use release::{print_help, run_release};

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let cmd = match parse_args(&raw_args) {
        Ok(cmd) => cmd,
        Err(msg) => {
            eprintln!("参数错误: {msg}\n");
            print_help();
            return ExitCode::from(2);
        }
    };

    match cmd {
        CliCommand::Help => {
            print_help();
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
