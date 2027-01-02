use std::io::Write;

use serde_json::json;

use crate::cli::args::ShellKind;
use crate::cli::output::IoContext;

const BASH_COMPLETION: &str = r#"_is_completions() {
  local cur="${COMP_WORDS[COMP_CWORD]}"
  local cmds="new doctor dev hardware run package apps observe actions invoke schema trace rpc mcp completions"
  if [[ ${COMP_CWORD} -eq 1 ]]; then
    COMPREPLY=( $(compgen -W "${cmds} --json --help --version" -- "${cur}") )
  fi
}
complete -F _is_completions is
"#;

const ZSH_COMPLETION: &str = r#"#compdef is
_is() {
  local -a commands
  commands=(
    'new:Scaffold a new Ironside project from built-in templates'
    'doctor:Check environment, schemas, and local discovery status'
    'dev:Run hot-reload dev loop with QR live preview or Web DevTools'
    'hardware:Discover, inspect, flash, and drive embedded MCU displays'
    'run:Build and launch an Ironside app on desktop, mobile, or embedded targets'
    'package:Build signed release artifacts for target platforms'
    'apps:Discover or resolve live Debug Mode Ironside apps'
    'observe:Observe Semantic Tree from a live app'
    'actions:List authorized Actions from a live app'
    'invoke:Invoke a typed Action on a live app'
    'schema:List, export, or validate core JSON Schemas'
    'trace:Summarize, export, or replay traces and Action Logs'
    'rpc:Raw JSON-RPC 2.0 escape hatch'
    'mcp:Start the unified Ironside MCP 2026-07-28 server'
    'completions:Generate shell completions'
  )
  _describe 'command' commands
}
compdef _is is
"#;

const FISH_COMPLETION: &str = r#"complete -c is -f
complete -c is -n "__fish_use_subcommand" -a "new doctor dev hardware run package apps observe actions invoke schema trace rpc mcp completions"
complete -c is -l json -d "Emit machine-readable JSON envelope on stdout"
"#;

const POWERSHELL_COMPLETION: &str = r#"Register-ArgumentCompleter -Native -CommandName is -ScriptBlock {
  param($wordToComplete, $commandAst, $cursorPosition)
  @('new','doctor','dev','hardware','run','package','apps','observe','actions','invoke','schema','trace','rpc','mcp','completions') |
    Where-Object { $_ -like "$wordToComplete*" } |
    ForEach-Object { [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_) }
}
"#;

pub fn run<O: Write, E: Write>(ctx: &mut IoContext<'_, O, E>, shell: ShellKind) -> u8 {
    let (name, script) = match shell {
        ShellKind::Bash => ("bash", BASH_COMPLETION),
        ShellKind::Zsh => ("zsh", ZSH_COMPLETION),
        ShellKind::Fish => ("fish", FISH_COMPLETION),
        ShellKind::Powershell => ("powershell", POWERSHELL_COMPLETION),
    };
    ctx.succeed(
        "completions",
        json!({ "shell": name, "script": script }),
        script,
    )
}
