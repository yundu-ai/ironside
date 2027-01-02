//! Standard `ActionDescriptor` definitions and governance policy builders for `os.*` capabilities.

use ironside_core::agent::{
    ActionDescriptor, ActionRisk, ActorKind, ActorSelector, CapabilityPolicy, CapabilityRule,
};
use ironside_core::os_capabilities::{
    CAP_BIOMETRICS_AUTHENTICATE, CAP_CLIPBOARD_READ, CAP_CLIPBOARD_WRITE, CAP_DEEPLINK_OPEN,
    CAP_DEVICE_OBSERVE, CAP_NOTIFICATION_SEND, CAP_PERMISSION_QUERY, CAP_PERMISSION_REQUEST,
    CAP_PICKER_OPEN, CAP_SECURE_STORAGE_READ, CAP_SECURE_STORAGE_WRITE, CAP_SHARE,
    default_capability_risk,
};
use serde_json::json;

/// Builds the twelve standard audited [`ActionDescriptor`]s covering all eight OS capability
/// domains. Every descriptor enforces `audit = true` so `AgentKernel` always records capability
/// decisions in `ActionLog`.
pub fn default_os_capability_descriptors() -> Vec<ActionDescriptor> {
    vec![
        ActionDescriptor::new(
            CAP_SECURE_STORAGE_READ,
            "Read Secure Storage",
            "Read or check existence of a credential stored in OS secure storage",
            default_capability_risk(CAP_SECURE_STORAGE_READ).unwrap_or(ActionRisk::External),
            json!({
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["get", "has"] },
                    "service": { "type": "string", "minLength": 1 },
                    "account": { "type": "string", "minLength": 1 }
                },
                "required": ["service", "account"],
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_SECURE_STORAGE_WRITE,
            "Write Secure Storage",
            "Store or delete a credential in OS secure storage",
            default_capability_risk(CAP_SECURE_STORAGE_WRITE).unwrap_or(ActionRisk::Destructive),
            json!({
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["set", "delete"] },
                    "service": { "type": "string", "minLength": 1 },
                    "account": { "type": "string", "minLength": 1 },
                    "secret": { "type": "array", "items": { "type": "integer", "minimum": 0, "maximum": 255 } },
                    "secret_utf8": { "type": "string" }
                },
                "required": ["service", "account"],
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_PERMISSION_QUERY,
            "Query OS Permission",
            "Query current authorization state of an OS permission without prompting the user",
            default_capability_risk(CAP_PERMISSION_QUERY).unwrap_or(ActionRisk::Read),
            json!({
                "type": "object",
                "properties": {
                    "permission": { "type": "string" }
                },
                "required": ["permission"],
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_PERMISSION_REQUEST,
            "Request OS Permission",
            "Prompt the user to grant a sensitive OS permission",
            default_capability_risk(CAP_PERMISSION_REQUEST).unwrap_or(ActionRisk::External),
            json!({
                "type": "object",
                "properties": {
                    "permission": { "type": "string" },
                    "rationale": { "type": "string" }
                },
                "required": ["permission"],
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_BIOMETRICS_AUTHENTICATE,
            "Authenticate Biometrics",
            "Probe biometric availability or request OS biometric user verification",
            default_capability_risk(CAP_BIOMETRICS_AUTHENTICATE).unwrap_or(ActionRisk::External),
            json!({
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["authenticate", "availability"] },
                    "reason": { "type": "string" },
                    "allow_device_credential_fallback": { "type": "boolean" },
                    "cancel_label": { "type": "string" }
                },
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_NOTIFICATION_SEND,
            "Send OS Notification",
            "Deliver or cancel a local OS notification or request a push registration token",
            default_capability_risk(CAP_NOTIFICATION_SEND).unwrap_or(ActionRisk::Write),
            json!({
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["send", "cancel", "request_push_token"] },
                    "id": { "type": "string" },
                    "request": { "type": "object" }
                },
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_SHARE,
            "Share via OS Sheet",
            "Share text, URLs, or files outside the application via host OS share sheet",
            default_capability_risk(CAP_SHARE).unwrap_or(ActionRisk::External),
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "text": { "type": "string" },
                    "url": { "type": "string" },
                    "file_paths": { "type": "array", "items": { "type": "string" } }
                },
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_PICKER_OPEN,
            "Open OS Picker",
            "Open an OS file picker, media picker, or save-file dialog",
            default_capability_risk(CAP_PICKER_OPEN).unwrap_or(ActionRisk::Write),
            json!({
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["pick_files", "pick_media", "save_file"] },
                    "request": { "type": "object" }
                },
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_DEEPLINK_OPEN,
            "Open Deep Link",
            "Read initial deep links, open an external URL, or register a custom URL scheme",
            default_capability_risk(CAP_DEEPLINK_OPEN).unwrap_or(ActionRisk::External),
            json!({
                "type": "object",
                "properties": {
                    "op": { "type": "string", "enum": ["open_url", "initial_links", "register_scheme"] },
                    "url": { "type": "string" },
                    "request": { "type": "object" }
                },
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_CLIPBOARD_READ,
            "Read OS Clipboard",
            "Read text, HTML, RGBA8 image, or file references from OS clipboard",
            default_capability_risk(CAP_CLIPBOARD_READ).unwrap_or(ActionRisk::External),
            json!({
                "type": "object",
                "properties": {
                    "format": { "type": "string", "enum": ["text", "html", "image_rgba", "files"] }
                },
                "required": ["format"],
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_CLIPBOARD_WRITE,
            "Write OS Clipboard",
            "Write text, HTML, RGBA8 image, or file references to OS clipboard",
            default_capability_risk(CAP_CLIPBOARD_WRITE).unwrap_or(ActionRisk::Write),
            json!({
                "type": "object",
                "properties": {
                    "payload": { "type": "object" }
                },
                "required": ["payload"],
                "additionalProperties": false
            }),
        ),
        ActionDescriptor::new(
            CAP_DEVICE_OBSERVE,
            "Observe Device State",
            "Read current network connectivity, battery/power, low-power mode, and thermal throttling",
            default_capability_risk(CAP_DEVICE_OBSERVE).unwrap_or(ActionRisk::Read),
            json!({
                "type": "object",
                "additionalProperties": false
            }),
        ),
    ]
}

/// Pure Default-Deny policy that blocks every actor until explicit rules are added.
pub fn os_capability_default_deny_policy() -> CapabilityPolicy {
    CapabilityPolicy::default_deny()
}

/// Governance rule requiring explicit human/system approval for high-sensitivity OS capabilities
/// (`Destructive` and `External` tiers: credential read/write, permission request, biometrics,
/// share, deep link open, and clipboard read).
pub fn require_approval_for_high_sensitivity_os(actor: ActorSelector) -> CapabilityRule {
    CapabilityRule::require_approval(actor)
        .with_action_pattern("os.*")
        .with_min_risk(ActionRisk::Destructive)
}

/// Recommended production baseline policy for OS capabilities:
/// - `Human` and `System` may invoke all `os.*` actions directly;
/// - `Agent` may directly invoke read-only observation (`os.permission.query`, `os.device.observe`),
///   and must obtain explicit approval for all `Write`/`Destructive`/`External` OS capabilities;
/// - `Plugin` remains denied by default (Default-Deny).
pub fn os_capability_agent_governed_policy() -> CapabilityPolicy {
    CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("os.*")
            .with_max_risk(ActionRisk::Read),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("os.*")
            .with_min_risk(ActionRisk::Write),
        )
}
