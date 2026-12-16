use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::key::{NodeId, SemanticKey};
use super::media::SemanticPayload;
use super::roles::{LiveRegionPoliteness, SemanticRole};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SemanticState {
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub selected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(default)]
    pub readonly: bool,
    #[serde(default)]
    pub busy: bool,
    #[serde(default)]
    pub modal: bool,
    #[serde(default)]
    pub live_region: LiveRegionPoliteness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading_level: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ActionBinding {
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_params: Option<Value>,
}

impl ActionBinding {
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            trigger: None,
            default_params: None,
        }
    }

    pub fn with_trigger(mut self, trigger: impl Into<String>) -> Self {
        self.trigger = Some(trigger.into());
        self
    }

    pub fn with_default_params(mut self, params: Value) -> Self {
        self.default_params = Some(params);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SemanticNode {
    pub id: NodeId,
    pub key: SemanticKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeId>,
    pub role: SemanticRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub state: SemanticState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload: Option<SemanticPayload>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<NodeId>,
}

impl SemanticNode {
    /// Returns a deterministic text summary of `self.payload` for headless or terminal surfaces,
    /// or `None` when no payload is attached.
    pub fn fallback_summary(&self) -> Option<String> {
        match &self.payload {
            Some(SemanticPayload::Media(meta)) => {
                let kind = match self.role {
                    SemanticRole::Video => "video",
                    SemanticRole::Audio => "audio",
                    _ => "media",
                };
                Some(meta.fallback_summary(kind))
            }
            Some(SemanticPayload::MediaTrack(track)) => {
                let status = if track.active { "active" } else { "inactive" };
                Some(format!(
                    "[track:{} {} ({status}, {} cues)]",
                    track.label,
                    track.lang,
                    track.cues.len()
                ))
            }
            Some(SemanticPayload::VectorGraphic(vg)) => {
                let desc = vg
                    .description
                    .as_deref()
                    .map(|d| format!(" - {d}"))
                    .unwrap_or_default();
                Some(format!(
                    "[vector:{} ({} primitives){desc}]",
                    vg.title,
                    vg.primitives.len()
                ))
            }
            Some(SemanticPayload::Canvas(canvas)) => Some(format!(
                "[canvas:{}x{} - {}]",
                canvas.width, canvas.height, canvas.fallback_description
            )),
            Some(SemanticPayload::NativeIsland(island)) => {
                let title = island
                    .title
                    .as_deref()
                    .or(self.label.as_deref())
                    .unwrap_or("unnamed");
                Some(format!("[island:{} ({title})]", island.host_kind))
            }
            Some(SemanticPayload::Custom(custom)) => Some(format!("[custom:{}]", custom.kind)),
            None => None,
        }
    }
}

/// Unassigned node draft whose `NodeId` is allocated by [`super::SemanticTreeBuilder`].
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticNodeDraft {
    pub key: SemanticKey,
    pub role: SemanticRole,
    pub label: Option<String>,
    pub value: Option<String>,
    pub description: Option<String>,
    pub state: SemanticState,
    pub payload: Option<SemanticPayload>,
    pub actions: Vec<ActionBinding>,
}

impl SemanticNodeDraft {
    pub fn new(key: SemanticKey, role: SemanticRole) -> Self {
        Self {
            key,
            role,
            label: None,
            value: None,
            description: None,
            state: SemanticState::default(),
            payload: None,
            actions: Vec::new(),
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn with_state(mut self, state: SemanticState) -> Self {
        self.state = state;
        self
    }

    pub fn with_payload(mut self, payload: SemanticPayload) -> Self {
        self.payload = Some(payload);
        self
    }

    pub fn with_action(mut self, binding: ActionBinding) -> Self {
        self.actions.push(binding);
        self
    }
}
