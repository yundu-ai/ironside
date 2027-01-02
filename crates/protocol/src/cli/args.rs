use clap::{Parser, Subcommand, ValueEnum};
use ironside_core::agent::{Actor, ActorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliActorKind {
    Human,
    Agent,
    System,
    Plugin,
}

impl From<CliActorKind> for ActorKind {
    fn from(value: CliActorKind) -> Self {
        match value {
            CliActorKind::Human => Self::Human,
            CliActorKind::Agent => Self::Agent,
            CliActorKind::System => Self::System,
            CliActorKind::Plugin => Self::Plugin,
        }
    }
}

/// Standardized headless CLI arguments for an Ironside `AgentKernel` (POSIX/GNU and clig.dev conventions).
#[derive(Debug, Clone, Parser)]
#[command(
    name = "ironside-headless",
    version,
    about = "Headless CLI adapter for an Ironside Agent Kernel",
    long_about = "Observe Semantic Tree state, invoke schema-validated Actions, manage Approvals, and export/replay NDJSON Action Logs."
)]
pub struct CliArgs {
    /// Emit machine-readable JSON to stdout (JSON Schema Draft 2020-12 envelope); diagnostics always go to stderr.
    #[arg(long, global = true)]
    pub json: bool,

    /// Calling actor kind.
    #[arg(long, global = true, value_enum, default_value_t = CliActorKind::Agent)]
    pub actor_kind: CliActorKind,

    /// Calling actor identifier.
    #[arg(long, global = true, default_value = "cli-client")]
    pub actor_id: String,

    /// Optional session identifier.
    #[arg(long, global = true)]
    pub session: Option<String>,

    /// Optional W3C Trace Context `traceparent` header.
    #[arg(long, global = true)]
    pub traceparent: Option<String>,

    /// Optional W3C Trace Context `tracestate` header.
    #[arg(long, global = true)]
    pub tracestate: Option<String>,

    #[command(subcommand)]
    pub command: CliCommand,
}

impl CliArgs {
    pub fn build_actor(&self) -> Actor {
        let mut actor = Actor {
            kind: self.actor_kind.into(),
            id: self.actor_id.clone(),
            session_id: None,
        };
        if let Some(session) = &self.session {
            actor = actor.with_session(session.clone());
        }
        actor
    }
}

#[derive(Debug, Clone, Subcommand)]
pub enum CliCommand {
    /// Check kernel readiness, protocol versions, and JSON Schema Draft 2020-12 validator health.
    Doctor,
    /// Observe the current Semantic Tree (summary by default; use --key for a subtree or --full for the full snapshot).
    Observe {
        /// Stable SemanticKey of the subtree root node.
        #[arg(long)]
        key: Option<String>,
        /// Pagination start offset (used with --key).
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Maximum nodes returned per page (used with --key).
        #[arg(long)]
        limit: Option<usize>,
        /// Output the full Semantic Tree snapshot.
        #[arg(long)]
        full: bool,
    },
    /// List Actions authorized for the current Actor along with their Draft 2020-12 schemas.
    Actions,
    /// Invoke a typed Action with JSON Schema Draft 2020-12 parameter validation.
    Invoke {
        /// Action name (for example, todo.add).
        action: String,
        /// Action parameters as a JSON object.
        #[arg(long, default_value = "{}")]
        params: String,
        /// Optional target node SemanticKey.
        #[arg(long)]
        target: Option<String>,
        /// Optional expected revision for optimistic concurrency.
        #[arg(long)]
        expected_revision: Option<u64>,
    },
    /// Inspect or decide pending Approval records.
    Approvals {
        #[command(subcommand)]
        action: ApprovalSubcommand,
    },
    /// Export or offline-replay the NDJSON Action Log.
    Log {
        #[command(subcommand)]
        action: LogSubcommand,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum ApprovalSubcommand {
    /// List all pending approvals.
    List,
    /// Approve and execute the specified pending approval.
    Approve {
        /// Numeric approval ID.
        id: u64,
        /// Optional approval note.
        #[arg(long)]
        reason: Option<String>,
    },
    /// Reject the specified pending approval.
    Reject {
        /// Numeric approval ID.
        id: u64,
        /// Rejection reason.
        #[arg(long)]
        reason: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum LogSubcommand {
    /// Export the current Action Log window (raw NDJSON in human mode; wrapped in the JSON envelope with --json).
    Export,
    /// Deterministically replay an NDJSON string or file into a fresh kernel instance.
    Replay {
        /// Inline NDJSON text or `@<path>` file path.
        #[arg(long)]
        ndjson: String,
    },
}
