//! Zero-dependency parser reading the Rust single source of truth
//! `crates/ui/src/mobile_bridge/abi_schema.rs` into [`AbiSchemaDoc`].

use std::collections::BTreeSet;

use super::schema::{
    AbiEnumDef, AbiEnumRepr, AbiMethodDef, AbiSchemaDoc, AbiStructDef, AbiType, ControlDomain,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Str(String),
    Punct(char),
}

fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b == b'"' {
            i += 1;
            let mut s = String::new();
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    match bytes[i] {
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        other => s.push(other as char),
                    }
                    i += 1;
                } else {
                    let ch = src[i..]
                        .chars()
                        .next()
                        .ok_or_else(|| "非法 UTF-8 字符".to_string())?;
                    s.push(ch);
                    i += ch.len_utf8();
                }
            }
            if i >= bytes.len() || bytes[i] != b'"' {
                return Err("未闭合的字符串字面量".to_string());
            }
            i += 1;
            tokens.push(Token::Str(s));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(Token::Ident(src[start..i].to_string()));
            continue;
        }
        tokens.push(Token::Punct(b as char));
        i += 1;
    }
    Ok(tokens)
}

struct Cursor<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'a Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn expect_punct(&mut self, ch: char) -> Result<(), String> {
        match self.next() {
            Some(Token::Punct(c)) if *c == ch => Ok(()),
            other => Err(format!("期望符号 `{ch}`，实际为 `{other:?}`")),
        }
    }

    fn expect_str(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Str(s)) => Ok(s.clone()),
            other => Err(format!("期望字符串字面量，实际为 `{other:?}`")),
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.next() {
            Some(Token::Ident(id)) => Ok(id.clone()),
            other => Err(format!("期望标识符，实际为 `{other:?}`")),
        }
    }

    fn eat_punct(&mut self, ch: char) -> bool {
        if matches!(self.peek(), Some(Token::Punct(c)) if *c == ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn seek_const_slice(&mut self, const_name: &str) -> Result<(), String> {
        self.pos = 0;
        while self.pos < self.tokens.len() {
            if matches!(self.tokens.get(self.pos), Some(Token::Ident(id)) if id == const_name) {
                self.pos += 1;
                while let Some(tok) = self.next() {
                    if *tok == Token::Punct('=') {
                        self.expect_punct('&')?;
                        self.expect_punct('[')?;
                        return Ok(());
                    }
                }
            }
            self.pos += 1;
        }
        Err(format!("在 abi_schema.rs 中未找到常量 `{const_name}`"))
    }

    fn parse_enum_repr(&mut self) -> Result<AbiEnumRepr, String> {
        let prefix = self.expect_ident()?;
        if prefix != "R" && prefix != "AbiEnumRepr" {
            return Err(format!("非法枚举 repr 前缀 `{prefix}`"));
        }
        self.expect_punct(':')?;
        self.expect_punct(':')?;
        match self.expect_ident()?.as_str() {
            "I32" => Ok(AbiEnumRepr::I32),
            "String" => Ok(AbiEnumRepr::String),
            other => Err(format!("未知 AbiEnumRepr 变体 `{other}`")),
        }
    }

    fn parse_abi_type(&mut self) -> Result<AbiType, String> {
        let prefix = self.expect_ident()?;
        if prefix != "T" && prefix != "AbiType" {
            return Err(format!("非法 AbiType 前缀 `{prefix}`"));
        }
        self.expect_punct(':')?;
        self.expect_punct(':')?;
        let variant = self.expect_ident()?;
        match variant.as_str() {
            "Bool" => Ok(AbiType::Bool),
            "I32" => Ok(AbiType::I32),
            "I64" => Ok(AbiType::I64),
            "U32" => Ok(AbiType::U32),
            "U64" => Ok(AbiType::U64),
            "F32" => Ok(AbiType::F32),
            "String" => Ok(AbiType::String),
            "Bytes" => Ok(AbiType::Bytes),
            "Handle" => Ok(AbiType::Handle),
            "OptBool" => Ok(AbiType::OptBool),
            "OptU8" => Ok(AbiType::OptU8),
            "OptU32" => Ok(AbiType::OptU32),
            "OptU64" => Ok(AbiType::OptU64),
            "OptString" => Ok(AbiType::OptString),
            "OptRect" => Ok(AbiType::OptRect),
            "OptActionPayload" => Ok(AbiType::OptActionPayload),
            "VecU64" => Ok(AbiType::VecU64),
            "VecString" => Ok(AbiType::VecString),
            "Struct" => Ok(AbiType::Struct(self.parse_paren_str()?)),
            "VecStruct" => Ok(AbiType::VecStruct(self.parse_paren_str()?)),
            "OptJsonStruct" => Ok(AbiType::OptJsonStruct(self.parse_paren_str()?)),
            "JsonVecStruct" => Ok(AbiType::JsonVecStruct(self.parse_paren_str()?)),
            other => Err(format!("未知 AbiType 变体 `{other}`")),
        }
    }

    fn parse_paren_str(&mut self) -> Result<String, String> {
        self.expect_punct('(')?;
        let s = self.expect_str()?;
        self.expect_punct(')')?;
        Ok(s)
    }

    fn parse_str_pairs(&mut self) -> Result<Vec<(String, String)>, String> {
        self.expect_punct('&')?;
        self.expect_punct('[')?;
        let mut out = Vec::new();
        while !self.eat_punct(']') {
            self.expect_punct('(')?;
            let k = self.expect_str()?;
            self.expect_punct(',')?;
            let v = self.expect_str()?;
            self.eat_punct(',');
            self.expect_punct(')')?;
            out.push((k, v));
            self.eat_punct(',');
        }
        Ok(out)
    }

    fn parse_typed_pairs(&mut self) -> Result<Vec<(String, AbiType)>, String> {
        self.expect_punct('&')?;
        self.expect_punct('[')?;
        let mut out = Vec::new();
        while !self.eat_punct(']') {
            self.expect_punct('(')?;
            let name = self.expect_str()?;
            self.expect_punct(',')?;
            let ty = self.parse_abi_type()?;
            self.eat_punct(',');
            self.expect_punct(')')?;
            out.push((name, ty));
            self.eat_punct(',');
        }
        Ok(out)
    }
}

/// Parses `crates/ui/src/mobile_bridge/abi_schema.rs` and validates cross-references.
pub(crate) fn parse_abi_schema(src: &str) -> Result<AbiSchemaDoc, String> {
    let tokens = tokenize(src)?;
    let mut cur = Cursor::new(&tokens);

    cur.seek_const_slice("LAYER_A_HOT_PATH_SYMBOLS")?;
    let mut layer_a_symbols = Vec::new();
    while !cur.eat_punct(']') {
        layer_a_symbols.push(cur.expect_str()?);
        cur.eat_punct(',');
    }

    cur.seek_const_slice("LAYER_B_ENUMS")?;
    let mut enums = Vec::new();
    while !cur.eat_punct(']') {
        let helper = cur.expect_ident()?;
        if helper != "en" {
            return Err(format!("LAYER_B_ENUMS 期望 `en(...)`，实际为 `{helper}`"));
        }
        cur.expect_punct('(')?;
        let name = cur.expect_str()?;
        cur.expect_punct(',')?;
        let repr = cur.parse_enum_repr()?;
        cur.expect_punct(',')?;
        let variants = cur.parse_str_pairs()?;
        cur.eat_punct(',');
        cur.expect_punct(')')?;
        cur.eat_punct(',');
        enums.push(AbiEnumDef {
            name,
            repr,
            variants,
        });
    }

    cur.seek_const_slice("LAYER_B_STRUCTS")?;
    let mut structs = Vec::new();
    while !cur.eat_punct(']') {
        let helper = cur.expect_ident()?;
        if helper != "dto" {
            return Err(format!(
                "LAYER_B_STRUCTS 期望 `dto(...)`，实际为 `{helper}`"
            ));
        }
        cur.expect_punct('(')?;
        let name = cur.expect_str()?;
        cur.expect_punct(',')?;
        let fields = cur.parse_typed_pairs()?;
        cur.eat_punct(',');
        cur.expect_punct(')')?;
        cur.eat_punct(',');
        structs.push(AbiStructDef { name, fields });
    }

    cur.seek_const_slice("LAYER_B_METHODS")?;
    let mut methods = Vec::new();
    while !cur.eat_punct(']') {
        let helper = cur.expect_ident()?;
        let (domain, takes_handle) = match helper.as_str() {
            "factory_fn" => (ControlDomain::Factory, false),
            "ime_fn" => (ControlDomain::Ime, true),
            "a11y_fn" => (ControlDomain::Accessibility, true),
            "approval_fn" => (ControlDomain::Approval, true),
            "debug_fn" => (ControlDomain::Debug, true),
            "system_fn" => (ControlDomain::System, true),
            "static_sys_fn" => (ControlDomain::System, false),
            other => return Err(format!("LAYER_B_METHODS 未知函数声明宏/辅助器 `{other}`")),
        };
        cur.expect_punct('(')?;
        let name = cur.expect_str()?;
        cur.expect_punct(',')?;
        let c_symbol = cur.expect_str()?;
        cur.expect_punct(',')?;
        let params = cur.parse_typed_pairs()?;
        cur.expect_punct(',')?;
        let returns = cur.parse_abi_type()?;
        cur.eat_punct(',');
        cur.expect_punct(')')?;
        cur.eat_punct(',');
        methods.push(AbiMethodDef {
            name,
            c_symbol,
            domain,
            takes_handle,
            params,
            returns,
        });
    }

    let doc = AbiSchemaDoc {
        layer_a_symbols,
        enums,
        structs,
        methods,
    };
    validate_schema(&doc)?;
    Ok(doc)
}

fn validate_schema(doc: &AbiSchemaDoc) -> Result<(), String> {
    let mut seen_symbols = BTreeSet::new();
    for sym in &doc.layer_a_symbols {
        if !seen_symbols.insert(sym.as_str()) {
            return Err(format!("Layer A 重复符号 `{sym}`"));
        }
    }
    for m in &doc.methods {
        if !seen_symbols.insert(m.c_symbol.as_str()) {
            return Err(format!("Layer A / Layer B 存在重复符号 `{}`", m.c_symbol));
        }
    }
    let struct_names: BTreeSet<&str> = doc.structs.iter().map(|s| s.name.as_str()).collect();
    for st in &doc.structs {
        for (_, ty) in &st.fields {
            check_struct_ref(ty, &struct_names)?;
        }
    }
    for m in &doc.methods {
        for (_, ty) in &m.params {
            check_struct_ref(ty, &struct_names)?;
        }
        check_struct_ref(&m.returns, &struct_names)?;
    }
    Ok(())
}

fn check_struct_ref(ty: &AbiType, known: &BTreeSet<&str>) -> Result<(), String> {
    match ty {
        AbiType::Struct(name)
        | AbiType::VecStruct(name)
        | AbiType::OptJsonStruct(name)
        | AbiType::JsonVecStruct(name) => {
            if !known.contains(name.as_str()) {
                return Err(format!("引用了未声明的 DTO 结构体 `{name}`"));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
