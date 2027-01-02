//! Windowless pure-function converters between Ironside accessibility structures and AccessKit.

use ironside_core::a11y::{
    A11yActionKind, A11yActionPayload, A11yActionRequestDto, A11yNodeId, AccessibilityTree,
    AccessibilityTreeUpdate, AccessibleNode, Role,
};
use ironside_core::semantic::LiveRegionPoliteness;

pub fn to_accesskit_node_id(id: A11yNodeId) -> accesskit::NodeId {
    accesskit::NodeId(id.value())
}

pub fn from_accesskit_node_id(id: accesskit::NodeId) -> A11yNodeId {
    A11yNodeId(id.0)
}

/// Maps every Ironside [`Role`] across all 8 semantic families to its native [`accesskit::Role`].
pub const fn map_role(role: Role) -> accesskit::Role {
    match role {
        Role::Button => accesskit::Role::Button,
        Role::CheckBox => accesskit::Role::CheckBox,
        Role::TextField => accesskit::Role::MultilineTextInput,
        Role::Label | Role::Text => accesskit::Role::Label,
        Role::TextInput => accesskit::Role::TextInput,
        Role::Heading => accesskit::Role::Heading,
        Role::Paragraph => accesskit::Role::Paragraph,
        Role::Code => accesskit::Role::Code,
        Role::Blockquote => accesskit::Role::Blockquote,
        Role::Image => accesskit::Role::Image,
        Role::Video => accesskit::Role::Video,
        Role::Audio => accesskit::Role::Audio,
        Role::GraphicsObject => accesskit::Role::GraphicsObject,
        Role::Canvas => accesskit::Role::Canvas,
        Role::Link => accesskit::Role::Link,
        Role::List => accesskit::Role::List,
        Role::ListItem => accesskit::Role::ListItem,
        Role::Menu => accesskit::Role::Menu,
        Role::MenuItem => accesskit::Role::MenuItem,
        Role::Tab => accesskit::Role::Tab,
        Role::TabList => accesskit::Role::TabList,
        Role::TabPanel => accesskit::Role::TabPanel,
        Role::Disclosure => accesskit::Role::DisclosureTriangle,
        Role::Status => accesskit::Role::Status,
        Role::Alert => accesskit::Role::Alert,
        Role::Tree => accesskit::Role::Tree,
        Role::TreeItem => accesskit::Role::TreeItem,
        Role::Table => accesskit::Role::Table,
        Role::Grid => accesskit::Role::Grid,
        Role::Row => accesskit::Role::Row,
        Role::Cell => accesskit::Role::Cell,
        Role::Separator => accesskit::Role::Splitter,
        Role::Slider => accesskit::Role::Slider,
        Role::SpinButton => accesskit::Role::SpinButton,
        Role::ProgressBar => accesskit::Role::ProgressIndicator,
        Role::Meter => accesskit::Role::Meter,
        Role::Spinner => accesskit::Role::ProgressIndicator,
        Role::Switch => accesskit::Role::Switch,
        Role::Radio => accesskit::Role::RadioButton,
        Role::RadioGroup => accesskit::Role::RadioGroup,
        Role::Combobox => accesskit::Role::ComboBox,
        Role::TreeGrid | Role::TreeTable => accesskit::Role::TreeGrid,
        Role::GridCell => accesskit::Role::GridCell,
        Role::ColumnHeader => accesskit::Role::ColumnHeader,
        Role::RowHeader => accesskit::Role::RowHeader,
        Role::Window => accesskit::Role::Window,
        Role::Region => accesskit::Role::Region,
        Role::Banner => accesskit::Role::Banner,
        Role::ContentInfo => accesskit::Role::ContentInfo,
        Role::Navigation => accesskit::Role::Navigation,
        Role::Main => accesskit::Role::Main,
        Role::Complementary => accesskit::Role::Complementary,
        Role::Article => accesskit::Role::Article,
        Role::Figure => accesskit::Role::Figure,
        Role::Form => accesskit::Role::Form,
        Role::Dialog => accesskit::Role::Dialog,
        Role::AlertDialog => accesskit::Role::AlertDialog,
        Role::Tooltip => accesskit::Role::Tooltip,
        Role::Group => accesskit::Role::Group,
        Role::None => accesskit::Role::GenericContainer,
        Role::Unknown => accesskit::Role::Unknown,
    }
}

/// Converts a single [`AccessibleNode`] into an [`accesskit::Node`], scaling logical coordinates
/// into window physical pixels using `scale_factor`.
pub fn to_accesskit_node(node: &AccessibleNode, scale_factor: f32) -> accesskit::Node {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        f64::from(scale_factor)
    } else {
        1.0
    };

    let ak_role = map_role(node.role);
    let mut ak = accesskit::Node::new(ak_role);

    if ak_role == accesskit::Role::Label {
        match (&node.label, &node.value) {
            (Some(label), Some(value)) => {
                ak.set_label(label.clone());
                ak.set_value(value.clone());
            }
            (Some(label), None) => ak.set_value(label.clone()),
            (None, Some(value)) => ak.set_value(value.clone()),
            (None, None) => {}
        }
    } else {
        if let Some(label) = &node.label {
            ak.set_label(label.clone());
        }
        if let Some(value) = &node.value {
            ak.set_value(value.clone());
        }
    }

    if let Some(desc) = &node.description {
        ak.set_description(desc.clone());
    }

    if let Some(key) = &node.semantic_key {
        ak.set_author_id(key.as_str().to_string());
    }

    if !node.child_ids.is_empty() {
        let children: Vec<accesskit::NodeId> = node
            .child_ids
            .iter()
            .copied()
            .map(to_accesskit_node_id)
            .collect();
        ak.set_children(children);
    }

    let b = node.bounds;
    ak.set_bounds(accesskit::Rect {
        x0: f64::from(b.x) * scale,
        y0: f64::from(b.y) * scale,
        x1: f64::from(b.x + b.width) * scale,
        y1: f64::from(b.y + b.height) * scale,
    });

    apply_state(&mut ak, node);
    apply_supported_actions(&mut ak, node);
    ak
}

fn apply_state(ak: &mut accesskit::Node, node: &AccessibleNode) {
    let s = &node.state;
    if s.disabled {
        ak.set_disabled();
    }
    if s.readonly {
        ak.set_read_only();
    }
    if s.modal {
        ak.set_modal();
    }
    if s.busy {
        ak.set_busy();
    }
    if let Some(checked) = s.checked {
        ak.set_toggled(accesskit::Toggled::from(checked));
    } else if s.pressed {
        ak.set_toggled(accesskit::Toggled::True);
    }
    if let Some(expanded) = s.expanded {
        ak.set_expanded(expanded);
    }
    if s.selected {
        ak.set_selected(true);
    }
    if let Some(level) = s.heading_level {
        // AccessKit `Node::level` is 0-based whereas ARIA `aria-level` / `heading_level` is 1-based.
        ak.set_level(usize::from(level.saturating_sub(1)));
    }
    match s.live_region {
        LiveRegionPoliteness::Off => {}
        LiveRegionPoliteness::Polite => ak.set_live(accesskit::Live::Polite),
        LiveRegionPoliteness::Assertive => {
            ak.set_live(accesskit::Live::Assertive);
            ak.set_live_atomic();
        }
    }
}

fn apply_supported_actions(ak: &mut accesskit::Node, node: &AccessibleNode) {
    for &action in &node.supported_actions {
        let mapped = match action {
            A11yActionKind::Focus => accesskit::Action::Focus,
            A11yActionKind::Blur => accesskit::Action::Blur,
            A11yActionKind::Click => accesskit::Action::Click,
            A11yActionKind::SetValue => accesskit::Action::SetValue,
            A11yActionKind::Increment => accesskit::Action::Increment,
            A11yActionKind::Decrement => accesskit::Action::Decrement,
            A11yActionKind::Expand => accesskit::Action::Expand,
            A11yActionKind::Collapse => accesskit::Action::Collapse,
        };
        ak.add_action(mapped);
    }
}

/// Converts a full or incremental [`AccessibilityTreeUpdate`] into a real [`accesskit::TreeUpdate`]
/// using [`accesskit::TreeInfo`] and [`accesskit::TreeId::ROOT`].
pub fn to_accesskit_update(
    update: &AccessibilityTreeUpdate,
    scale_factor: f32,
) -> accesskit::TreeUpdate {
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        update.scale_factor
    };
    let root_id = update.root_id.unwrap_or(A11yNodeId(1));
    let focus_id = update.focus_id.unwrap_or(root_id);

    let nodes: Vec<(accesskit::NodeId, accesskit::Node)> = update
        .updated_nodes
        .iter()
        .map(|node| {
            (
                to_accesskit_node_id(node.id),
                to_accesskit_node(node, scale),
            )
        })
        .collect();

    let tree = update.is_full_tree.then(|| {
        let mut info = accesskit::TreeInfo::new(to_accesskit_node_id(root_id));
        info.toolkit_name = Some("Ironside".to_string());
        info.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_string());
        info
    });

    accesskit::TreeUpdate {
        nodes,
        tree,
        tree_id: accesskit::TreeId::ROOT,
        focus: to_accesskit_node_id(focus_id),
    }
}

/// Decodes an inbound [`accesskit::ActionRequest`] against the current [`AccessibilityTree`] into
/// a platform-agnostic [`A11yActionRequestDto`], safely ignoring unknown node IDs or unsupported
/// actions.
pub fn from_accesskit_action(
    request: &accesskit::ActionRequest,
    tree: &AccessibilityTree,
) -> Option<A11yActionRequestDto> {
    if request.target_tree != accesskit::TreeId::ROOT {
        return None;
    }
    let target_id = from_accesskit_node_id(request.target_node);
    let target_key = tree.semantic_key_of_id(target_id)?.clone();

    let action = match request.action {
        accesskit::Action::Focus => A11yActionKind::Focus,
        accesskit::Action::Blur => A11yActionKind::Blur,
        accesskit::Action::Click => A11yActionKind::Click,
        accesskit::Action::SetValue => A11yActionKind::SetValue,
        accesskit::Action::Increment => A11yActionKind::Increment,
        accesskit::Action::Decrement => A11yActionKind::Decrement,
        accesskit::Action::Expand => A11yActionKind::Expand,
        accesskit::Action::Collapse => A11yActionKind::Collapse,
        _ => return None,
    };

    let payload = match request.data.as_ref() {
        Some(accesskit::ActionData::Value(text)) => Some(A11yActionPayload::Text {
            value: text.to_string(),
        }),
        Some(accesskit::ActionData::NumericValue(num)) => {
            Some(A11yActionPayload::Numeric { value: *num })
        }
        _ => None,
    };

    Some(A11yActionRequestDto {
        target_id: Some(target_id),
        target_key: Some(target_key),
        action,
        payload,
    })
}
