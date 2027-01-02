//! Declarative Rust single source of truth for the Ironside tiered cross-language ABI (ADR-0030).
//!
//! - **Layer A** (`LAYER_A_HOT_PATH_SYMBOLS`): frozen ~15 high-frequency 120Hz zero-allocation
//!   scalar / raw-surface-pointer C-ABI primitives plus platform callback & string-free hooks.
//! - **Layer B** (`LAYER_B_ENUMS`, `LAYER_B_STRUCTS`, `LAYER_B_METHODS`): declarative control-plane
//!   contract consumed by `cargo run -p ironside-xtask -- bindgen [--check]` to deterministically
//!   generate strongly typed Swift, Kotlin + JNI, and ArkTS + N-API bindings.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiTier {
    LayerAHotPath,
    LayerBControlPlane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlDomain {
    Factory,
    Ime,
    Accessibility,
    Approval,
    Debug,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiType {
    Bool,
    I32,
    I64,
    U32,
    U64,
    F32,
    String,
    Bytes,
    Handle,
    OptBool,
    OptU8,
    OptU32,
    OptU64,
    OptString,
    OptRect,
    OptActionPayload,
    VecU64,
    VecString,
    Struct(&'static str),
    VecStruct(&'static str),
    OptJsonStruct(&'static str),
    JsonVecStruct(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiEnumRepr {
    I32,
    String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbiEnumDef {
    pub name: &'static str,
    pub repr: AbiEnumRepr,
    pub variants: &'static [(&'static str, &'static str)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbiStructDef {
    pub name: &'static str,
    pub fields: &'static [(&'static str, AbiType)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbiMethodDef {
    pub name: &'static str,
    pub c_symbol: &'static str,
    pub domain: ControlDomain,
    pub takes_handle: bool,
    pub params: &'static [(&'static str, AbiType)],
    pub returns: AbiType,
}

use AbiEnumRepr as R;
use AbiType as T;
use ControlDomain as D;

type S = &'static str;
type P = &'static [(S, AbiType)];

const fn en(name: S, repr: AbiEnumRepr, variants: &'static [(S, S)]) -> AbiEnumDef {
    AbiEnumDef {
        name,
        repr,
        variants,
    }
}

const fn dto(name: S, fields: P) -> AbiStructDef {
    AbiStructDef { name, fields }
}

const fn def_fn(
    name: S,
    c_symbol: S,
    domain: ControlDomain,
    takes_handle: bool,
    params: P,
    returns: AbiType,
) -> AbiMethodDef {
    AbiMethodDef {
        name,
        c_symbol,
        domain,
        takes_handle,
        params,
        returns,
    }
}

const fn factory_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::Factory, false, p, r)
}
const fn ime_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::Ime, true, p, r)
}
const fn a11y_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::Accessibility, true, p, r)
}
const fn approval_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::Approval, true, p, r)
}
const fn debug_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::Debug, true, p, r)
}
const fn system_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::System, true, p, r)
}
const fn static_sys_fn(n: S, c: S, p: P, r: T) -> AbiMethodDef {
    def_fn(n, c, D::System, false, p, r)
}

/// Frozen Layer A 120Hz zero-allocation hot-path C-ABI symbols (plus callback & string-free hooks).
pub const LAYER_A_HOT_PATH_SYMBOLS: &[&str] = &[
    "ironside_app_state",
    "ironside_app_attach_headless",
    "ironside_app_attach_native_surface",
    "ironside_app_resize",
    "ironside_app_sync_if_dirty",
    "ironside_app_sync_kernel",
    "ironside_app_render_frame",
    "ironside_app_detach_surface",
    "ironside_app_on_background",
    "ironside_app_resume_headless",
    "ironside_app_resume_native_surface",
    "ironside_app_destroy",
    "ironside_app_on_touch",
    "ironside_app_on_touch_at",
    "ironside_app_on_multi_touch",
    "ironside_app_advance_time",
    "ironside_app_next_deadline_ms",
    "ironside_app_set_safe_area_insets",
    "ironside_app_set_soft_keyboard_height",
    "ironside_app_soft_keyboard_visible",
    "ironside_app_orientation",
    "ironside_app_overscroll_y",
    "ironside_app_set_redraw_callback",
    "ironside_app_set_haptic_callback",
    "ironside_app_set_os_capability_handler",
    "ironside_string_free",
];

/// Declarative Layer B control-plane enums.
#[rustfmt::skip]
pub const LAYER_B_ENUMS: &[AbiEnumDef] = &[
    en("SpecialKey", R::I32, &[("Enter", "1"), ("Backspace", "2"), ("Tab", "3"), ("Escape", "4")]),
    en("HapticFeedbackKind", R::I32, &[("Light", "0"), ("Medium", "1"), ("Heavy", "2"), ("Selection", "3"), ("Success", "4"), ("Warning", "5"), ("Error", "6")]),
    en("SystemColorScheme", R::I32, &[("Light", "0"), ("Dark", "1")]),
    en("ApprovalStatus", R::String, &[("Pending", "pending"), ("Approved", "approved"), ("Rejected", "rejected"), ("Expired", "expired"), ("Cancelled", "cancelled")]),
    en("A11yActionPayloadKind", R::String, &[("Text", "text"), ("Numeric", "numeric")]),
    en("KeyboardKind", R::String, &[("Standard", "default"), ("Email", "email"), ("Url", "url"), ("Number", "number"), ("Decimal", "decimal"), ("Phone", "phone"), ("Password", "password")]),
    en("ReturnKeyKind", R::String, &[("Standard", "default"), ("Done", "done"), ("Go", "go"), ("Next", "next"), ("Search", "search"), ("Send", "send")]),
    en("StatusBarStyle", R::I32, &[("Auto", "0"), ("DarkContent", "1"), ("LightContent", "2")]),
];

/// Declarative Layer B control-plane DTO structs matching Rust serde JSON schemas 1:1.
pub const LAYER_B_STRUCTS: &[AbiStructDef] = &[
    dto(
        "ImeRectDto",
        &[
            ("x", T::F32),
            ("y", T::F32),
            ("width", T::F32),
            ("height", T::F32),
        ],
    ),
    dto(
        "ImeTextContextDto",
        &[
            ("caret_rect", T::Struct("ImeRectDto")),
            ("control_rect", T::Struct("ImeRectDto")),
            ("selection_rects", T::VecStruct("ImeRectDto")),
            ("text_before", T::String),
            ("text_after", T::String),
            ("selected_text", T::OptString),
            ("composing_text", T::OptString),
            ("window_start_utf16", T::U32),
            ("cursor_utf16_offset", T::U32),
            ("selection_utf16_start", T::U32),
            ("selection_utf16_end", T::U32),
            ("composing_utf16_start", T::OptU32),
            ("composing_utf16_end", T::OptU32),
        ],
    ),
    dto(
        "A11yRectDto",
        &[
            ("x", T::F32),
            ("y", T::F32),
            ("width", T::F32),
            ("height", T::F32),
        ],
    ),
    dto(
        "A11yStateDto",
        &[
            ("selected", T::OptBool),
            ("pressed", T::OptBool),
            ("checked", T::OptBool),
            ("disabled", T::OptBool),
            ("expanded", T::OptBool),
            ("focused", T::OptBool),
            ("modal", T::OptBool),
            ("readonly", T::OptBool),
            ("busy", T::OptBool),
            ("live_region", T::OptString),
            ("heading_level", T::OptU8),
        ],
    ),
    dto(
        "A11yNodeDto",
        &[
            ("id", T::U64),
            ("semantic_key", T::OptString),
            ("role", T::String),
            ("label", T::OptString),
            ("value", T::OptString),
            ("description", T::OptString),
            ("state", T::Struct("A11yStateDto")),
            ("children", T::VecU64),
            ("bounds", T::Struct("A11yRectDto")),
            ("supported_actions", T::VecString),
        ],
    ),
    dto(
        "A11ySnapshotDto",
        &[
            ("revision", T::U64),
            ("scale_factor", T::F32),
            ("root_id", T::OptU64),
            ("focus_id", T::OptU64),
            ("nodes", T::VecStruct("A11yNodeDto")),
        ],
    ),
    dto(
        "A11yLiveAnnouncementDto",
        &[
            ("node_id", T::U64),
            ("semantic_key", T::String),
            ("politeness", T::String),
            ("message", T::String),
        ],
    ),
    dto(
        "A11yTreeUpdateDto",
        &[
            ("revision", T::U64),
            ("is_full_tree", T::Bool),
            ("scale_factor", T::F32),
            ("root_id", T::OptU64),
            ("focus_id", T::OptU64),
            ("focus_changed", T::Bool),
            ("updated_nodes", T::VecStruct("A11yNodeDto")),
            ("removed_nodes", T::VecU64),
            (
                "live_announcements",
                T::VecStruct("A11yLiveAnnouncementDto"),
            ),
        ],
    ),
    dto(
        "A11yActionRequestDto",
        &[
            ("target_id", T::OptU64),
            ("target_key", T::OptString),
            ("action", T::String),
            ("payload", T::OptActionPayload),
        ],
    ),
    dto(
        "ApprovalRequestSummaryDto",
        &[("action", T::String), ("target", T::OptString)],
    ),
    dto(
        "ApprovalRecordDto",
        &[
            ("id", T::U64),
            ("request", T::Struct("ApprovalRequestSummaryDto")),
            ("risk", T::String),
            ("impact_summary", T::String),
            ("requested_at_revision", T::U64),
            ("created_at", T::U64),
            ("expires_at", T::OptU64),
            ("status", T::String),
            ("decision_reason", T::OptString),
            ("decided_at", T::OptU64),
            ("execution_revision", T::OptU64),
        ],
    ),
];

/// Declarative Layer B control-plane methods mapped 1:1 to backing C-FFI symbols.
#[rustfmt::skip]
pub const LAYER_B_METHODS: &[AbiMethodDef] = &[
    factory_fn("create_default_registered", "ironside_app_create_default_registered", &[], T::Handle),
    factory_fn("create_registered", "ironside_app_create_registered", &[("name", T::String)], T::Handle),
    factory_fn("create_todo_kernel", "ironside_app_create_todo_kernel", &[], T::Handle),
    factory_fn("create_todo", "ironside_app_create_todo", &[], T::Handle),
    ime_fn("ime_caret_rect", "ironside_app_ime_caret_rect", &[], T::OptRect),
    ime_fn("ime_text_context", "ironside_app_ime_text_context_json", &[("max_before_chars", T::U32), ("max_after_chars", T::U32)], T::OptJsonStruct("ImeTextContextDto")),
    ime_fn("on_ime_preedit", "ironside_app_on_ime_preedit", &[("text", T::String), ("cursor_start", T::I32), ("cursor_end", T::I32)], T::I32),
    ime_fn("text_input", "ironside_app_text_input", &[("text", T::String)], T::I32),
    ime_fn("on_key_utf8", "ironside_app_on_key_utf8", &[("text", T::String)], T::I32),
    ime_fn("on_key_special", "ironside_app_on_key_special", &[("key_code", T::I32)], T::I32),
    ime_fn("backspace", "ironside_app_backspace", &[], T::I32),
    ime_fn("submit", "ironside_app_submit", &[], T::I32),
    a11y_fn("export_a11y_snapshot", "ironside_app_export_a11y_snapshot_json", &[], T::OptJsonStruct("A11ySnapshotDto")),
    a11y_fn("set_screen_reader_active", "ironside_app_set_screen_reader_active", &[("active", T::Bool)], T::I32),
    a11y_fn("export_a11y_update", "ironside_app_export_a11y_update_json", &[], T::OptJsonStruct("A11yTreeUpdateDto")),
    a11y_fn("dispatch_a11y_action_json", "ironside_app_dispatch_a11y_action_json", &[("action_json", T::String)], T::I32),
    approval_fn("revision", "ironside_app_revision", &[], T::I64),
    approval_fn("pending_approval_count", "ironside_app_pending_approval_count", &[], T::I32),
    approval_fn("pending_approvals", "ironside_app_pending_approvals_json", &[], T::JsonVecStruct("ApprovalRecordDto")),
    approval_fn("decide_approval", "ironside_app_decide_approval", &[("approval_id", T::U64), ("approve", T::Bool), ("reason", T::String)], T::I32),
    debug_fn("debug_snapshot_json", "ironside_app_debug_snapshot_json", &[], T::OptString),
    system_fn("set_system_color_scheme", "ironside_app_set_system_color_scheme", &[("is_dark", T::Bool)], T::I32),
    system_fn("trigger_haptic", "ironside_app_trigger_haptic", &[("kind_code", T::I32)], T::I32),
    system_fn("export_native_controls_json", "ironside_app_export_native_controls_json", &[], T::OptString),
    system_fn("dispatch_native_control_event_json", "ironside_app_dispatch_native_control_event_json", &[("event_json", T::String)], T::I32),
    system_fn("set_dynamic_type_scale", "ironside_app_set_dynamic_type_scale", &[("scale", T::F32)], T::I32),
    system_fn("set_reduce_motion", "ironside_app_set_reduce_motion", &[("enabled", T::Bool)], T::I32),
    system_fn("on_memory_warning", "ironside_app_on_memory_warning", &[], T::I32),
    system_fn("preferred_status_bar_style", "ironside_app_preferred_status_bar_style", &[], T::I32),
    system_fn("dispatch_os_capability_json", "ironside_app_dispatch_os_capability_json", &[("request_json", T::String)], T::I32),
    system_fn("take_os_capability_result_json", "ironside_app_take_os_capability_result_json", &[], T::OptString),
    static_sys_fn("register_font_bytes", "ironside_register_font_bytes", &[("bytes", T::Bytes)], T::I32),
];

/// Looks up the ABI tier of a C-FFI symbol name, returning `None` if undeclared.
pub fn symbol_tier(c_symbol: &str) -> Option<AbiTier> {
    if LAYER_A_HOT_PATH_SYMBOLS.contains(&c_symbol) {
        return Some(AbiTier::LayerAHotPath);
    }
    if LAYER_B_METHODS.iter().any(|m| m.c_symbol == c_symbol) {
        return Some(AbiTier::LayerBControlPlane);
    }
    None
}
