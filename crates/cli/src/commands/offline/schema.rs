use std::fs;
use std::io::{self, Read, Write};

use ironside_protocol::cli::{EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT};
use ironside_protocol::schema::{
    CoreSchemaName, SCHEMA_DRAFT_2020_12, export_core_schema, export_core_schemas,
    validate_instance,
};
use serde_json::{Value, json};

use crate::cli::args::SchemaCommand;
use crate::cli::output::IoContext;

pub fn parse_schema_name(raw: &str) -> Option<CoreSchemaName> {
    let normalized = raw.trim().to_ascii_lowercase().replace(['-', '_'], "");
    match normalized.as_str() {
        "semantictree" => Some(CoreSchemaName::SemanticTree),
        "semanticnode" => Some(CoreSchemaName::SemanticNode),
        "semanticsummary" => Some(CoreSchemaName::SemanticSummary),
        "semanticsubtree" => Some(CoreSchemaName::SemanticSubtree),
        "revisionpatch" => Some(CoreSchemaName::RevisionPatch),
        "catchupresponse" => Some(CoreSchemaName::CatchUpResponse),
        "actionlogentry" => Some(CoreSchemaName::ActionLogEntry),
        "actiondescriptor" => Some(CoreSchemaName::ActionDescriptor),
        "actionrequest" => Some(CoreSchemaName::ActionRequest),
        "actionoutcome" => Some(CoreSchemaName::ActionOutcome),
        "dispatchoutcome" => Some(CoreSchemaName::DispatchOutcome),
        "approvalrecord" => Some(CoreSchemaName::ApprovalRecord),
        "capabilitypolicy" => Some(CoreSchemaName::CapabilityPolicy),
        "actionerror" => Some(CoreSchemaName::ActionError),
        "pluginmanifest" => Some(CoreSchemaName::PluginManifest),
        "a11ysnapshotdto" => Some(CoreSchemaName::A11ySnapshotDto),
        "a11ytreeupdatedto" => Some(CoreSchemaName::A11yTreeUpdateDto),
        "a11yactionrequestdto" => Some(CoreSchemaName::A11yActionRequestDto),
        "displaytarget" => Some(CoreSchemaName::DisplayTarget),
        "hardwareinputevent" => Some(CoreSchemaName::HardwareInputEvent),
        "hardwaredevicedescriptor" => Some(CoreSchemaName::HardwareDeviceDescriptor),
        "hardwarebridgestatus" => Some(CoreSchemaName::HardwareBridgeStatus),
        _ => None,
    }
}

pub fn canonical_schema_name(name: CoreSchemaName) -> &'static str {
    match name {
        CoreSchemaName::SemanticTree => "SemanticTree",
        CoreSchemaName::SemanticNode => "SemanticNode",
        CoreSchemaName::SemanticSummary => "SemanticSummary",
        CoreSchemaName::SemanticSubtree => "SemanticSubtree",
        CoreSchemaName::RevisionPatch => "RevisionPatch",
        CoreSchemaName::CatchUpResponse => "CatchUpResponse",
        CoreSchemaName::ActionLogEntry => "ActionLogEntry",
        CoreSchemaName::ActionDescriptor => "ActionDescriptor",
        CoreSchemaName::ActionRequest => "ActionRequest",
        CoreSchemaName::ActionOutcome => "ActionOutcome",
        CoreSchemaName::DispatchOutcome => "DispatchOutcome",
        CoreSchemaName::ApprovalRecord => "ApprovalRecord",
        CoreSchemaName::CapabilityPolicy => "CapabilityPolicy",
        CoreSchemaName::ActionError => "ActionError",
        CoreSchemaName::PluginManifest => "PluginManifest",
        CoreSchemaName::A11ySnapshotDto => "A11ySnapshotDto",
        CoreSchemaName::A11yTreeUpdateDto => "A11yTreeUpdateDto",
        CoreSchemaName::A11yActionRequestDto => "A11yActionRequestDto",
        CoreSchemaName::DisplayTarget => "DisplayTarget",
        CoreSchemaName::HardwareInputEvent => "HardwareInputEvent",
        CoreSchemaName::HardwareDeviceDescriptor => "HardwareDeviceDescriptor",
        CoreSchemaName::HardwareBridgeStatus => "HardwareBridgeStatus",
    }
}

pub fn run<O: Write, E: Write>(ctx: &mut IoContext<'_, O, E>, action: SchemaCommand) -> u8 {
    match action {
        SchemaCommand::List => {
            let names: Vec<&'static str> = export_core_schemas()
                .keys()
                .map(|k| canonical_schema_name(*k))
                .collect();
            let human = format!(
                "Core JSON Schemas ({} total, {}):\n{}\n",
                names.len(),
                SCHEMA_DRAFT_2020_12,
                names
                    .iter()
                    .map(|n| format!("  - {n}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            ctx.succeed(
                "schema.list",
                json!({
                    "draft": SCHEMA_DRAFT_2020_12,
                    "count": names.len(),
                    "schemas": names,
                }),
                &human,
            )
        }
        SchemaCommand::Export { name, out } => {
            let Some(schema_id) = parse_schema_name(&name) else {
                return ctx.fail(
                    "schema.export",
                    EXIT_USAGE_OR_CONTRACT,
                    "unknown_schema",
                    format!("unknown core schema `{name}`"),
                    Some("Run `is schema list --json` to view valid core schema names."),
                    None,
                );
            };
            let canonical = canonical_schema_name(schema_id);
            let schema = export_core_schema(schema_id);
            if let Some(out_path) = out {
                let pretty = serde_json::to_string_pretty(&schema).unwrap();
                if let Err(err) = fs::write(&out_path, format!("{pretty}\n")) {
                    return ctx.fail(
                        "schema.export",
                        EXIT_INTERNAL,
                        "write_failed",
                        format!("failed to write `{}`: {err}", out_path.display()),
                        None,
                        None,
                    );
                }
                let data = json!({
                    "name": canonical,
                    "out": out_path.display().to_string(),
                    "bytes": pretty.len() + 1,
                });
                let human = format!(
                    "Exported `{canonical}` to {} ({} bytes)\n",
                    out_path.display(),
                    pretty.len() + 1
                );
                ctx.succeed("schema.export", data, &human)
            } else {
                let pretty = serde_json::to_string_pretty(&schema).unwrap();
                ctx.succeed(
                    "schema.export",
                    json!({ "name": canonical, "schema": schema }),
                    &format!("{pretty}\n"),
                )
            }
        }
        SchemaCommand::Validate { name, file } => {
            let Some(schema_id) = parse_schema_name(&name) else {
                return ctx.fail(
                    "schema.validate",
                    EXIT_USAGE_OR_CONTRACT,
                    "unknown_schema",
                    format!("unknown core schema `{name}`"),
                    Some("Run `is schema list --json` to view valid core schema names."),
                    None,
                );
            };
            let canonical = canonical_schema_name(schema_id);
            let raw = if file == "-" {
                let mut buf = String::new();
                if let Err(err) = io::stdin().read_to_string(&mut buf) {
                    return ctx.fail(
                        "schema.validate",
                        EXIT_USAGE_OR_CONTRACT,
                        "read_failed",
                        format!("failed to read stdin: {err}"),
                        None,
                        None,
                    );
                }
                buf
            } else {
                match fs::read_to_string(&file) {
                    Ok(content) => content,
                    Err(err) => {
                        return ctx.fail(
                            "schema.validate",
                            EXIT_USAGE_OR_CONTRACT,
                            "read_failed",
                            format!("failed to read `{file}`: {err}"),
                            None,
                            None,
                        );
                    }
                }
            };
            let instance: Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(err) => {
                    return ctx.fail(
                        "schema.validate",
                        EXIT_USAGE_OR_CONTRACT,
                        "invalid_json",
                        format!("failed to parse JSON from `{file}`: {err}"),
                        None,
                        None,
                    );
                }
            };
            let schema = export_core_schema(schema_id);
            match validate_instance(&schema, &instance) {
                Ok(()) => ctx.succeed(
                    "schema.validate",
                    json!({ "name": canonical, "source": file, "valid": true }),
                    &format!("Valid `{canonical}` instance ({file})\n"),
                ),
                Err(err) => ctx.fail(
                    "schema.validate",
                    EXIT_USAGE_OR_CONTRACT,
                    "schema_validation_failed",
                    err.to_string(),
                    Some("Run `is schema export <name>` to inspect required fields and types."),
                    Some(json!({ "name": canonical, "source": file })),
                ),
            }
        }
    }
}
