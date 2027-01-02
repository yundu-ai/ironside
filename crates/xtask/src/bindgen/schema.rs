//! Zero-dependency intermediate representation for the declarative Layer B ABI schema.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AbiEnumRepr {
    I32,
    String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlDomain {
    Factory,
    Ime,
    Accessibility,
    Approval,
    Debug,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AbiType {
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
    Struct(String),
    VecStruct(String),
    OptJsonStruct(String),
    JsonVecStruct(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbiEnumDef {
    pub(crate) name: String,
    pub(crate) repr: AbiEnumRepr,
    pub(crate) variants: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbiStructDef {
    pub(crate) name: String,
    pub(crate) fields: Vec<(String, AbiType)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbiMethodDef {
    pub(crate) name: String,
    pub(crate) c_symbol: String,
    pub(crate) domain: ControlDomain,
    pub(crate) takes_handle: bool,
    pub(crate) params: Vec<(String, AbiType)>,
    pub(crate) returns: AbiType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AbiSchemaDoc {
    pub(crate) layer_a_symbols: Vec<String>,
    pub(crate) enums: Vec<AbiEnumDef>,
    pub(crate) structs: Vec<AbiStructDef>,
    pub(crate) methods: Vec<AbiMethodDef>,
}

pub(crate) fn snake_to_camel(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper_next = false;
    for ch in snake.chars() {
        if ch == '_' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn snake_to_pascal(snake: &str) -> String {
    let camel = snake_to_camel(snake);
    let mut chars = camel.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(camel.len());
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

pub(crate) fn pascal_to_camel(pascal: &str) -> String {
    let mut chars = pascal.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::with_capacity(pascal.len());
            out.push(first.to_ascii_lowercase());
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}
