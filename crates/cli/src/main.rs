//! Unified CLI (`is`) and MCP `2026-07-28` server for Ironside (ADR-0020).
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

mod cli;
mod commands;
mod mcp;

use std::io;
use std::process::ExitCode;

use clap::Parser;
use ironside_protocol::cli::{EXIT_OK, EXIT_USAGE_OR_CONTRACT};

use cli::args::{CliArgs, CliCommand};
use cli::output::{IoContext, emit_json_error};

fn main() -> ExitCode {
    let raw_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let wants_json = raw_args.iter().any(|arg| arg == "--json");

    let parsed = match CliArgs::try_parse_from(&raw_args) {
        Ok(args) => args,
        Err(err) => {
            if matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                print!("{err}");
                return ExitCode::from(EXIT_OK);
            }
            eprint!("{err}");
            if wants_json {
                let mut stdout = io::stdout();
                emit_json_error(
                    &mut stdout,
                    "parse",
                    EXIT_USAGE_OR_CONTRACT,
                    "usage_error",
                    err.to_string(),
                    None,
                );
            }
            return ExitCode::from(EXIT_USAGE_OR_CONTRACT);
        }
    };

    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let mut ctx = IoContext::new(parsed.json, &mut stdout, &mut stderr);

    let discovery_dir = parsed
        .discovery_dir
        .or_else(|| std::env::var_os("IRONSIDE_DISCOVERY_DIR").map(std::path::PathBuf::from));

    let code = match parsed.command {
        CliCommand::New {
            name,
            template,
            dir,
        } => commands::scaffold::run_new(&mut ctx, &name, template, dir),
        CliCommand::Doctor { target } => match target {
            Some(t) => commands::dev::run_target_doctor(&mut ctx, t),
            None => commands::doctor::run(&mut ctx, discovery_dir),
        },
        CliCommand::Run {
            target,
            device,
            release,
            dry_run,
        } => commands::dev::run_app(&mut ctx, target, device, release, dry_run),
        CliCommand::Dev {
            target,
            device,
            state_file,
            once,
            qr,
            host,
            port,
            usb,
            hotpatch,
            package,
            bin,
            example,
            allow_wildcard_bind,
            transport,
            baud,
            display,
            watch,
            devtools,
            devtools_port,
        } => commands::dev::dev_app(
            &mut ctx,
            commands::dev::DevCommandOptions {
                target,
                device,
                state_file,
                once,
                qr,
                host,
                port,
                usb,
                hotpatch,
                package,
                bin,
                example,
                allow_wildcard_bind,
                transport,
                baud,
                display,
                watch,
                devtools,
                devtools_port,
            },
        ),
        CliCommand::Hardware { action } => commands::hardware::run(&mut ctx, action),
        CliCommand::Package { target, dry_run } => {
            commands::dev::package_app(&mut ctx, target, dry_run)
        }
        CliCommand::Apps { action } => commands::apps::run(&mut ctx, action, discovery_dir),
        CliCommand::Observe {
            pid,
            endpoint,
            key,
            offset,
            limit,
            full,
        } => commands::kernel::run_observe(
            &mut ctx,
            commands::kernel::ObserveArgs {
                pid,
                endpoint,
                key,
                offset,
                limit,
                full,
            },
            discovery_dir,
        ),
        CliCommand::Actions { pid, endpoint } => {
            commands::kernel::run_actions(&mut ctx, pid, endpoint, discovery_dir)
        }
        CliCommand::Invoke {
            action,
            params,
            target,
            expected_revision,
            dry_run,
            pid,
            endpoint,
        } => commands::kernel::run_invoke(
            &mut ctx,
            commands::kernel::InvokeArgs {
                action,
                params,
                target,
                expected_revision,
                dry_run,
                pid,
                endpoint,
            },
            discovery_dir,
        ),
        CliCommand::Rpc {
            method,
            params,
            pid,
            endpoint,
        } => commands::rpc::run(&mut ctx, method, params, pid, endpoint, discovery_dir),
        CliCommand::Mcp {
            transport,
            bind,
            pid,
            endpoint,
        } => mcp::run(transport, bind, pid, endpoint, discovery_dir),
        CliCommand::Schema { action } => commands::schema::run(&mut ctx, action),
        CliCommand::Trace { action } => commands::trace::run(&mut ctx, action),
        CliCommand::Completions { shell } => commands::completions::run(&mut ctx, shell),
    };

    ExitCode::from(code)
}
