//! 标准 JSON Schema Draft 2020-12 导出与验证模块。
//!
//! 使用标准 `schemars` 1.x 与 `jsonschema` Draft 2020-12 引擎执行 meta-schema 与实例校验，
//! 不允许远程网络拉取 `$ref`，确保离线确定性回归。

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::sync::Arc;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionOutcome, ActionRequest, ApprovalRecord,
    CapabilityPolicy, CatchUpResponse, DispatchOutcome, PluginManifest, RevisionPatch,
    SemanticSubtree, SemanticSummary,
};
use ironside_core::semantic::{CustomNodeData, SemanticNode, SemanticTree};
use schemars::schema_for;
use serde_json::Value;

const SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";
const MAX_CACHED_VALIDATORS: usize = 256;

/// 核心外部契约 Schema 名称枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CoreSchemaName {
    SemanticTree,
    SemanticNode,
    SemanticSummary,
    SemanticSubtree,
    RevisionPatch,
    CatchUpResponse,
    ActionLogEntry,
    ActionDescriptor,
    ActionRequest,
    ActionOutcome,
    DispatchOutcome,
    ApprovalRecord,
    CapabilityPolicy,
    ActionError,
    PluginManifest,
}

impl CoreSchemaName {
    const ALL: [Self; 15] = [
        Self::SemanticTree,
        Self::SemanticNode,
        Self::SemanticSummary,
        Self::SemanticSubtree,
        Self::RevisionPatch,
        Self::CatchUpResponse,
        Self::ActionLogEntry,
        Self::ActionDescriptor,
        Self::ActionRequest,
        Self::ActionOutcome,
        Self::DispatchOutcome,
        Self::ApprovalRecord,
        Self::CapabilityPolicy,
        Self::ActionError,
        Self::PluginManifest,
    ];
}

/// JSON Schema 校验错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaValidationError {
    InvalidSchema(String),
    ValidationFailed(Vec<String>),
}

impl fmt::Display for SchemaValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSchema(msg) => write!(f, "invalid JSON Schema Draft 2020-12: {msg}"),
            Self::ValidationFailed(errors) => {
                write!(f, "JSON Schema validation failed: {}", errors.join("; "))
            }
        }
    }
}

impl std::error::Error for SchemaValidationError {}

/// 导出指定核心契约类型的 JSON Schema Draft 2020-12 文档。
pub fn export_core_schema(name: CoreSchemaName) -> Value {
    let schema = match name {
        CoreSchemaName::SemanticTree => schema_for!(SemanticTree),
        CoreSchemaName::SemanticNode => schema_for!(SemanticNode),
        CoreSchemaName::SemanticSummary => schema_for!(SemanticSummary),
        CoreSchemaName::SemanticSubtree => schema_for!(SemanticSubtree),
        CoreSchemaName::RevisionPatch => schema_for!(RevisionPatch),
        CoreSchemaName::CatchUpResponse => schema_for!(CatchUpResponse),
        CoreSchemaName::ActionLogEntry => schema_for!(ActionLogEntry),
        CoreSchemaName::ActionDescriptor => schema_for!(ActionDescriptor),
        CoreSchemaName::ActionRequest => schema_for!(ActionRequest),
        CoreSchemaName::ActionOutcome => schema_for!(ActionOutcome),
        CoreSchemaName::DispatchOutcome => schema_for!(DispatchOutcome),
        CoreSchemaName::ApprovalRecord => schema_for!(ApprovalRecord),
        CoreSchemaName::CapabilityPolicy => schema_for!(CapabilityPolicy),
        CoreSchemaName::ActionError => schema_for!(ActionError),
        CoreSchemaName::PluginManifest => schema_for!(PluginManifest),
    };
    serde_json::to_value(schema).expect("schemars Schema serializes to JSON Value")
}

/// 导出全部核心外部契约的 JSON Schema Draft 2020-12 映射表。
pub fn export_core_schemas() -> BTreeMap<CoreSchemaName, Value> {
    CoreSchemaName::ALL
        .into_iter()
        .map(|name| (name, export_core_schema(name)))
        .collect()
}

#[derive(Default)]
struct FnvHasher(u64);

impl FnvHasher {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    #[inline]
    fn new() -> Self {
        Self(Self::OFFSET_BASIS)
    }
}

impl Hasher for FnvHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(Self::PRIME);
        }
        self.0 = h;
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

type CachedEntry = (Value, Arc<jsonschema::Validator>);

struct ValidatorCache {
    buckets: HashMap<u64, Vec<CachedEntry>, BuildHasherDefault<FnvHasher>>,
    count: usize,
}

impl ValidatorCache {
    fn new() -> Self {
        Self {
            buckets: HashMap::default(),
            count: 0,
        }
    }

    fn get_or_compile(
        &mut self,
        key_schema: &Value,
        compile: impl FnOnce() -> Result<jsonschema::Validator, SchemaValidationError>,
    ) -> Result<Arc<jsonschema::Validator>, SchemaValidationError> {
        let hash = schema_hash(key_schema);
        if let Some(hit) = self
            .buckets
            .get(&hash)
            .and_then(|b| b.iter().find(|(s, _)| s == key_schema))
            .map(|(_, v)| Arc::clone(v))
        {
            return Ok(hit);
        }
        let built = Arc::new(compile()?);
        if self.count >= MAX_CACHED_VALIDATORS {
            self.buckets.clear();
            self.count = 0;
        }
        self.buckets
            .entry(hash)
            .or_default()
            .push((key_schema.clone(), Arc::clone(&built)));
        self.count += 1;
        Ok(built)
    }
}

thread_local! {
    static INSTANCE_VALIDATOR_CACHE: RefCell<ValidatorCache> = RefCell::new(ValidatorCache::new());
    static ACTION_VALIDATOR_CACHE: RefCell<ValidatorCache> = RefCell::new(ValidatorCache::new());
}

fn hash_json_value(value: &Value, state: &mut FnvHasher) {
    match value {
        Value::Null => state.write(&[0]),
        Value::Bool(b) => state.write(&[1, u8::from(*b)]),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                state.write(&[2]);
                u.hash(state);
            } else if let Some(i) = n.as_i64() {
                state.write(&[3]);
                i.hash(state);
            } else if let Some(f) = n.as_f64() {
                state.write(&[4]);
                f.to_bits().hash(state);
            }
        }
        Value::String(s) => {
            state.write(&[5]);
            state.write(s.as_bytes());
        }
        Value::Array(arr) => {
            state.write(&[6]);
            arr.len().hash(state);
            for item in arr {
                hash_json_value(item, state);
            }
        }
        Value::Object(map) => {
            state.write(&[7]);
            map.len().hash(state);
            for (k, v) in map {
                state.write(k.as_bytes());
                hash_json_value(v, state);
            }
        }
    }
}

fn schema_hash(schema: &Value) -> u64 {
    let mut hasher = FnvHasher::new();
    hash_json_value(schema, &mut hasher);
    hasher.finish()
}

pub(crate) fn run_validator(
    validator: &jsonschema::Validator,
    instance: &Value,
) -> Result<(), SchemaValidationError> {
    if validator.is_valid(instance) {
        return Ok(());
    }
    Err(SchemaValidationError::ValidationFailed(
        validator
            .iter_errors(instance)
            .map(|err| err.to_string())
            .collect(),
    ))
}

fn build_draft_2020_12(schema: &Value) -> Result<jsonschema::Validator, SchemaValidationError> {
    jsonschema::draft202012::options()
        .build(schema)
        .map_err(|err| SchemaValidationError::InvalidSchema(err.to_string()))
}

pub(crate) fn get_or_compile_action_validator(
    raw_schema: &Value,
) -> Result<Arc<jsonschema::Validator>, SchemaValidationError> {
    ACTION_VALIDATOR_CACHE.with(|cache| {
        cache.borrow_mut().get_or_compile(raw_schema, || {
            let mut tagged = raw_schema.clone();
            ensure_draft_2020_12_schema_tag(&mut tagged);
            validate_meta_schema(&tagged)?;
            build_draft_2020_12(&tagged)
        })
    })
}

/// 依据 Draft 2020-12 Meta-Schema 校验给定 Schema 文档本身是否规范合法。
pub fn validate_meta_schema(schema: &Value) -> Result<(), SchemaValidationError> {
    jsonschema::draft202012::meta::validate(schema)
        .map_err(|err| SchemaValidationError::InvalidSchema(err.to_string()))
}

/// 使用 Draft 2020-12 校验器验证真实 JSON 实例是否满足指定 Schema（按结构哈希复用已编译校验器）。
pub fn validate_instance(schema: &Value, instance: &Value) -> Result<(), SchemaValidationError> {
    let validator = INSTANCE_VALIDATOR_CACHE.with(|cache| {
        cache
            .borrow_mut()
            .get_or_compile(schema, || build_draft_2020_12(schema))
    })?;
    run_validator(&validator, instance)
}

/// 为未显式声明 `$schema` 的模式对象补充 Draft 2020-12 声明，确保严格按目标方言校验。
pub fn ensure_draft_2020_12_schema_tag(schema: &mut Value) {
    if let Some(obj) = schema.as_object_mut() {
        obj.entry("$schema".to_string())
            .or_insert_with(|| Value::String(SCHEMA_DRAFT_2020_12.to_string()));
    }
}

/// 对 `ActionDescriptor.input_schema` 依次执行 Draft 2020-12 Meta-Schema 与入参实例校验。
pub fn validate_action_input_params(
    descriptor: &ActionDescriptor,
    params: &Value,
) -> Result<(), SchemaValidationError> {
    let validator = get_or_compile_action_validator(&descriptor.input_schema)?;
    run_validator(&validator, params)
}

/// 当 `ActionDescriptor.output_schema` 存在时，对其执行 Draft 2020-12 Meta-Schema 与返回值实例校验。
pub fn validate_action_output(
    descriptor: &ActionDescriptor,
    output: &Value,
) -> Result<(), SchemaValidationError> {
    if let Some(raw_schema) = &descriptor.output_schema {
        let validator = get_or_compile_action_validator(raw_schema)?;
        run_validator(&validator, output)?;
    }
    Ok(())
}

/// 若 `Custom` 节点声明了内嵌 Schema，则依次执行 meta-schema 与载荷实例校验。
pub fn validate_custom_node_payload(data: &CustomNodeData) -> Result<(), SchemaValidationError> {
    if let Some(schema) = &data.schema {
        validate_meta_schema(schema)?;
        validate_instance(schema, &data.payload)?;
    }
    Ok(())
}
