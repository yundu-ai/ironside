//! Ironside 工程自动化 CLI（`cargo release <version> [--dry-run] [--push]`）。
//!
//! 零外部依赖纯标准库实现，将版本号同步、锁文件刷新、全量 CI 门禁校验、
//! crates.io 打包干跑、提交、打 Tag 与可选推送收口为一条命令。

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
