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

/// Ironside 无头 Agent Kernel 标准化 CLI（遵循 POSIX/GNU 与 clig.dev 约定）。
#[derive(Debug, Clone, Parser)]
#[command(
    name = "ironside-headless",
    version,
    about = "Headless CLI adapter for an Ironside Agent Kernel",
    long_about = "Observe Semantic Tree state, invoke schema-validated Actions, manage Approvals, and export/replay NDJSON Action Logs."
)]
pub struct CliArgs {
    /// 以机器可读 JSON 输出到 stdout（符合 JSON Schema Draft 2020-12 契约）；诊断日志始终写往 stderr。
    #[arg(long, global = true)]
    pub json: bool,

    /// 调用主体类型。
    #[arg(long, global = true, value_enum, default_value_t = CliActorKind::Agent)]
    pub actor_kind: CliActorKind,

    /// 调用主体标识。
    #[arg(long, global = true, default_value = "cli-client")]
    pub actor_id: String,

    /// 可选会话标识。
    #[arg(long, global = true)]
    pub session: Option<String>,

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
    /// 观测当前 Semantic Tree（默认摘要；指定 --key 查询局部子树；--full 导出全树）。
    Observe {
        /// 局部子树根节点的稳定 SemanticKey。
        #[arg(long)]
        key: Option<String>,
        /// 分页起始偏移量（配合 --key 使用）。
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// 单页返回节点上限（配合 --key 使用）。
        #[arg(long)]
        limit: Option<usize>,
        /// 输出完整 Semantic Tree 快照。
        #[arg(long)]
        full: bool,
    },
    /// 列举当前 Actor 获授权调用的 Action 目录及其 Draft 2020-12 Schema。
    Actions,
    /// 提交一条带 JSON Schema 2020-12 参数校验的类型化 Action。
    Invoke {
        /// 动作名称（例如 todo.add）。
        action: String,
        /// JSON 对象形式的动作参数。
        #[arg(long, default_value = "{}")]
        params: String,
        /// 可选目标节点 SemanticKey。
        #[arg(long)]
        target: Option<String>,
        /// 可选乐观并发版本号。
        #[arg(long)]
        expected_revision: Option<u64>,
        /// 可选 W3C Trace Context traceparent。
        #[arg(long)]
        traceparent: Option<String>,
    },
    /// 查询或裁决挂起的 Approval 审批单。
    Approvals {
        #[command(subcommand)]
        action: ApprovalSubcommand,
    },
    /// 导出或离线回放 NDJSON Action Log。
    Log {
        #[command(subcommand)]
        action: LogSubcommand,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum ApprovalSubcommand {
    /// 列举所有挂起审批单。
    List,
    /// 批准并执行指定审批单。
    Approve {
        /// 审批单数字编号。
        id: u64,
        /// 可选批准备注。
        #[arg(long)]
        reason: Option<String>,
    },
    /// 拒绝指定审批单。
    Reject {
        /// 审批单数字编号。
        id: u64,
        /// 拒绝理由。
        #[arg(long)]
        reason: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum LogSubcommand {
    /// 导出当前窗口的 Action Log（人类模式为标准 NDJSON 文本；--json 模式包裹在契约信封内）。
    Export,
    /// 在干净内核实例中确定性重放指定 NDJSON 文本或文件路径。
    Replay {
        /// 内联 NDJSON 文本或 `@<path>` 文件路径。
        #[arg(long)]
        ndjson: String,
    },
}
