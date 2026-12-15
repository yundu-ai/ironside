use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest};
use ironside_core::semantic::{SemanticKey, SemanticTree, SemanticTreeError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `KernelApp` 应用标识元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelAppMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
}

impl KernelAppMetadata {
    pub fn new(id: impl Into<String>, name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
        }
    }
}

/// 零界面依赖的语义优先应用抽象。
pub trait KernelApp {
    /// 返回应用标识与版本元数据。
    fn metadata(&self) -> KernelAppMetadata;

    /// 声明应用暴露的全部类型化 `Action` 目录。
    fn actions(&self) -> Vec<ActionDescriptor>;

    /// 在进入并发与权限校验前的轻量参数校验钩子（默认放行，交由 `execute` 或协议层 Schema 校验）。
    fn validate_params(&self, _request: &ActionRequest) -> Result<(), ActionError> {
        Ok(())
    }

    /// 推导单条 `ActionRequest` 实际将影响的语义节点集合，用于防止省略 `target` 字段绕过 `EditLease`。
    fn affected_targets(&self, request: &ActionRequest) -> Vec<SemanticKey> {
        request.target.iter().cloned().collect()
    }

    /// 在单写者确定性上下文中执行单条 `ActionRequest`。
    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError>;

    /// 将当前应用状态确定性投影为统一 `SemanticTree`。
    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError>;
}
