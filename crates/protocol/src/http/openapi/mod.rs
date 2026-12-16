//! Single-source-of-truth OpenAPI 3.1.0 document generator backed directly by `schemars` 1.2 (Draft 2020-12).

mod paths;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionOutcome, ActionRequest, Actor,
    ApprovalDecision, ApprovalId, ApprovalRecord, ApprovalStatus, CatchUpResponse, DispatchOutcome,
    EditLease, Revision, RevisionPatch, SemanticSubtree, SemanticSummary, TraceContext,
};
use ironside_core::semantic::{SemanticKey, SemanticNode, SemanticRole, SemanticTree};
use ironside_kernel::KernelAppMetadata;
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde_json::{Map, Value, json};

use super::dto::{
    AcquireLeaseBody, ApprovalResolutionDto, ApproveDecisionBody, HealthResponse, InvokeActionBody,
    ReasonDecisionBody, SseApprovalUpdateEvent, SseConnectedEvent, SseResyncEvent,
};
use super::problem::ProblemDetails;

pub const OPENAPI_VERSION: &str = "3.1.0";
pub const JSON_SCHEMA_DIALECT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";
pub const MEDIA_TYPE_OPENAPI_JSON: &str = "application/openapi+json; charset=utf-8";

/// Builds the complete OpenAPI 3.1.0 document for a mounted `KernelApp`.
///
/// All `components.schemas` entries are derived directly from `schemars` 1.2 Draft 2020-12 schemas
/// with `$defs` unified under `#/components/schemas/<Name>` to eliminate schema drift.
pub fn build_openapi_document(metadata: &KernelAppMetadata) -> Value {
    let schemas = collect_component_schemas();
    let paths_obj = paths::build_paths();

    json!({
        "openapi": OPENAPI_VERSION,
        "jsonSchemaDialect": JSON_SCHEMA_DIALECT_2020_12,
        "info": {
            "title": format!("{} — Ironside Agent Kernel HTTP Gateway", metadata.name),
            "version": metadata.version,
            "description": format!(
                "Contract-First HTTP/REST & WHATWG SSE gateway for Ironside KernelApp `{}` (RFC 9110, RFC 9457, OpenAPI 3.1.0, JSON Schema Draft 2020-12).",
                metadata.id
            ),
            "x-ironside-app-id": metadata.id,
        },
        "security": [{ "bearerAuth": [] }],
        "paths": paths_obj,
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "description": "Static or pluggable Bearer token mapped to a trusted Ironside Actor"
                }
            },
            "schemas": Value::Object(schemas),
        }
    })
}

fn collect_component_schemas() -> Map<String, Value> {
    let mut schemas = Map::new();
    register_schema::<SemanticTree>(&mut schemas);
    register_schema::<SemanticNode>(&mut schemas);
    register_schema::<SemanticSummary>(&mut schemas);
    register_schema::<SemanticSubtree>(&mut schemas);
    register_schema::<SemanticKey>(&mut schemas);
    register_schema::<SemanticRole>(&mut schemas);
    register_schema::<ActionDescriptor>(&mut schemas);
    register_schema::<ActionRequest>(&mut schemas);
    register_schema::<ActionOutcome>(&mut schemas);
    register_schema::<DispatchOutcome>(&mut schemas);
    register_schema::<ActionError>(&mut schemas);
    register_schema::<ActionLogEntry>(&mut schemas);
    register_schema::<ApprovalRecord>(&mut schemas);
    register_schema::<ApprovalId>(&mut schemas);
    register_schema::<ApprovalStatus>(&mut schemas);
    register_schema::<ApprovalDecision>(&mut schemas);
    register_schema::<EditLease>(&mut schemas);
    register_schema::<Revision>(&mut schemas);
    register_schema::<RevisionPatch>(&mut schemas);
    register_schema::<CatchUpResponse>(&mut schemas);
    register_schema::<TraceContext>(&mut schemas);
    register_schema::<Actor>(&mut schemas);

    register_schema::<ProblemDetails>(&mut schemas);
    register_schema::<HealthResponse>(&mut schemas);
    register_schema::<InvokeActionBody>(&mut schemas);
    register_schema::<AcquireLeaseBody>(&mut schemas);
    register_schema::<ApproveDecisionBody>(&mut schemas);
    register_schema::<ReasonDecisionBody>(&mut schemas);
    register_schema::<ApprovalResolutionDto>(&mut schemas);
    register_schema::<SseConnectedEvent>(&mut schemas);
    register_schema::<SseResyncEvent>(&mut schemas);
    register_schema::<SseApprovalUpdateEvent>(&mut schemas);
    schemas
}

fn register_schema<T: JsonSchema>(schemas: &mut Map<String, Value>) {
    let generator = SchemaSettings::draft2020_12().into_generator();
    let mut root = serde_json::to_value(generator.into_root_schema_for::<T>())
        .expect("schemars Schema serializes to JSON Value");

    if let Some(obj) = root.as_object_mut() {
        obj.remove("$schema");
        if let Some(Value::Object(defs)) = obj.remove("$defs") {
            for (name, mut def_schema) in defs {
                rewrite_defs_refs(&mut def_schema);
                schemas.entry(name).or_insert(def_schema);
            }
        }
    }
    rewrite_defs_refs(&mut root);
    let schema_name = T::schema_name().into_owned();
    schemas.insert(schema_name, root);
}

fn rewrite_defs_refs(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(ref_str)) = map.get_mut("$ref")
                && let Some(target) = ref_str.strip_prefix("#/$defs/")
            {
                *ref_str = format!("#/components/schemas/{target}");
            }
            for child in map.values_mut() {
                rewrite_defs_refs(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                rewrite_defs_refs(item);
            }
        }
        _ => {}
    }
}
