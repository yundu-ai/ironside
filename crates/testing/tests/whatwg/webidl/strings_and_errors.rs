//! WHATWG Web IDL §3.2.10–§3.2.12 string types and §2.8.1 & §4.4 `DOMException` WPT vectors.

#[derive(Debug)]
struct DomStringCase {
    js_input: &'static str,
    legacy_null_to_empty: bool,
    expected: Option<&'static str>,
}

impl DomStringCase {
    const fn new(
        js_input: &'static str,
        legacy_null_to_empty: bool,
        expected: Option<&'static str>,
    ) -> Self {
        Self {
            js_input,
            legacy_null_to_empty,
            expected,
        }
    }
}

#[derive(Debug)]
struct ByteStringCase {
    utf16_units: &'static [u16],
    expected_bytes: Option<&'static [u8]>,
}

impl ByteStringCase {
    const fn ok(utf16_units: &'static [u16], expected_bytes: &'static [u8]) -> Self {
        Self {
            utf16_units,
            expected_bytes: Some(expected_bytes),
        }
    }

    const fn err(utf16_units: &'static [u16]) -> Self {
        Self {
            utf16_units,
            expected_bytes: None,
        }
    }
}

#[derive(Debug)]
struct UsvStringCase {
    utf16_units: &'static [u16],
    expected: &'static str,
    note: &'static str,
}

impl UsvStringCase {
    const fn new(utf16_units: &'static [u16], expected: &'static str, note: &'static str) -> Self {
        Self {
            utf16_units,
            expected,
            note,
        }
    }
}

#[derive(Debug)]
struct DomExceptionCodeCase {
    name: &'static str,
    legacy_code: u16,
    constant_name: Option<&'static str>,
}

impl DomExceptionCodeCase {
    const fn legacy(name: &'static str, legacy_code: u16, constant_name: &'static str) -> Self {
        Self {
            name,
            legacy_code,
            constant_name: Some(constant_name),
        }
    }

    const fn modern(name: &'static str) -> Self {
        Self {
            name,
            legacy_code: 0,
            constant_name: None,
        }
    }
}

#[derive(Debug)]
struct DomExceptionCtorCase {
    message_arg: Option<&'static str>,
    name_arg: Option<&'static str>,
    expected_message: &'static str,
    expected_name: &'static str,
    expected_code: u16,
}

impl DomExceptionCtorCase {
    const fn new(
        message_arg: Option<&'static str>,
        name_arg: Option<&'static str>,
        expected_message: &'static str,
        expected_name: &'static str,
        expected_code: u16,
    ) -> Self {
        Self {
            message_arg,
            name_arg,
            expected_message,
            expected_name,
            expected_code,
        }
    }
}

/// WHATWG Web IDL §3.2.10 `DOMString` and §3.3.9 `[LegacyNullToEmptyString]`.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.10 DOMString and §3.3.9 [LegacyNullToEmptyString] conversion"]
fn webidl_gap_3_2_10_domstring_and_legacy_null_to_empty_string() {
    const CASES: &[DomStringCase] = &[
        DomStringCase::new("\"hello\"", false, Some("hello")),
        DomStringCase::new("\"\"", false, Some("")),
        DomStringCase::new("null", false, Some("null")),
        DomStringCase::new("undefined", false, Some("undefined")),
        DomStringCase::new("0", false, Some("0")),
        DomStringCase::new("-0.0", false, Some("0")),
        DomStringCase::new("true", false, Some("true")),
        DomStringCase::new("\"A\\uD800B\"", false, Some("retains lone high 0xD800")),
        DomStringCase::new("\"\\uDC00\\uD800\"", false, Some("retains reversed")),
        DomStringCase::new("\"\\uD83D\\uDE80\"", false, Some("retains valid 🚀")),
        DomStringCase::new("Symbol(\"x\")", false, None),
        // [LegacyNullToEmptyString]: null -> "", undefined still -> "undefined"
        DomStringCase::new("null", true, Some("")),
        DomStringCase::new("undefined", true, Some("undefined")),
        DomStringCase::new("\"null\"", true, Some("null")),
        DomStringCase::new("false", true, Some("false")),
        DomStringCase::new("Symbol()", true, None),
    ];

    if let Some(case) = CASES.first() {
        let DomStringCase {
            js_input,
            legacy_null_to_empty,
            expected,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.10 DOMString / [LegacyNullToEmptyString] ({js_input}, legacy={legacy_null_to_empty} -> {expected:?}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.11 `ByteString` (code unit > 0x00FF MUST throw `TypeError`).
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.11 ByteString conversion (> 0xFF throws TypeError)"]
fn webidl_gap_3_2_11_bytestring_conversion_matrix() {
    const CASES: &[ByteStringCase] = &[
        ByteStringCase::ok(&[], b""),
        ByteStringCase::ok(&[0x0048, 0x0069], b"Hi"),
        ByteStringCase::ok(&[0x0000, 0x007F, 0x0080, 0x00FF], &[0x00, 0x7F, 0x80, 0xFF]),
        ByteStringCase::ok(&[0x00FF], &[0xFF]),
        // Any code unit > 0x00FF MUST throw TypeError
        ByteStringCase::err(&[0x0100]),
        ByteStringCase::err(&[0x0041, 0x0100]),
        ByteStringCase::err(&[0x4E2D]),
        ByteStringCase::err(&[0xD800]),
        ByteStringCase::err(&[0xDC00]),
        ByteStringCase::err(&[0xD83D, 0xDE80]),
        ByteStringCase::err(&[0xFFFF]),
    ];

    if let Some(case) = CASES.first() {
        let ByteStringCase {
            utf16_units,
            expected_bytes,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.11 ByteString conversion ({utf16_units:?} -> {expected_bytes:?}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.12 `USVString` scalar value conversion and surrogate handling.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.12 USVString scalar value conversion (lone/reversed/valid surrogates)"]
fn webidl_gap_3_2_12_usvstring_surrogate_replacement_matrix() {
    const CASES: &[UsvStringCase] = &[
        UsvStringCase::new(&[], "", "empty string"),
        UsvStringCase::new(&[0x0041, 0x0042], "AB", "ASCII passthrough"),
        // Valid surrogate pairs MUST be preserved unchanged
        UsvStringCase::new(&[0xD83D, 0xDE80], "🚀", "valid astral pair U+1F680"),
        UsvStringCase::new(&[0xD800, 0xDC00], "\u{10000}", "min valid pair U+10000"),
        UsvStringCase::new(&[0xDBFF, 0xDFFF], "\u{10FFFF}", "max valid pair U+10FFFF"),
        // Lone high surrogates (0xD800..=0xDBFF) -> U+FFFD
        UsvStringCase::new(&[0xD800], "\u{FFFD}", "single lone high surrogate"),
        UsvStringCase::new(&[0xD800, 0x0041], "\u{FFFD}A", "leading lone high"),
        UsvStringCase::new(
            &[0x0041, 0xD800, 0x0042],
            "A\u{FFFD}B",
            "interior lone high",
        ),
        UsvStringCase::new(&[0x0041, 0xDBFF], "A\u{FFFD}", "trailing lone high"),
        // Lone low surrogates (0xDC00..=0xDFFF) -> U+FFFD
        UsvStringCase::new(&[0xDC00], "\u{FFFD}", "single lone low surrogate"),
        UsvStringCase::new(&[0xDC00, 0x0041], "\u{FFFD}A", "leading lone low"),
        UsvStringCase::new(&[0x0041, 0xDFFF, 0x0042], "A\u{FFFD}B", "interior lone low"),
        UsvStringCase::new(&[0x0041, 0xDC00], "A\u{FFFD}", "trailing lone low"),
        // Reversed & mixed surrogate sequences
        UsvStringCase::new(&[0xDC00, 0xD800], "\u{FFFD}\u{FFFD}", "reversed pair"),
        UsvStringCase::new(&[0xD800, 0xD801], "\u{FFFD}\u{FFFD}", "two high surrogates"),
        UsvStringCase::new(&[0xDC00, 0xDC01], "\u{FFFD}\u{FFFD}", "two low surrogates"),
        UsvStringCase::new(&[0xD800, 0xD83D, 0xDE80], "\u{FFFD}🚀", "lone high + valid"),
        UsvStringCase::new(&[0xD83D, 0xDE80, 0xDC00], "🚀\u{FFFD}", "valid + lone low"),
        UsvStringCase::new(
            &[0xDC00, 0xD83D, 0xDE80, 0xD800],
            "\u{FFFD}🚀\u{FFFD}",
            "valid flanked by lone surrogates",
        ),
    ];

    if let Some(case) = CASES.first() {
        let UsvStringCase {
            utf16_units,
            expected,
            note,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.12 USVString conversion ({utf16_units:?} -> {expected:?}, {note}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §2.8.1 & §4.4 `DOMException` standard error names and legacy numeric codes.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §2.8.1 & §4.4 DOMException standard error names and legacy numeric codes (1..=25 and 0)"]
fn webidl_gap_4_4_domexception_standard_names_and_legacy_codes() {
    const CASES: &[DomExceptionCodeCase] = &[
        // Complete legacy numeric codes 1..=25 (including historical constants 2, 6, 16)
        DomExceptionCodeCase::legacy("IndexSizeError", 1, "INDEX_SIZE_ERR"),
        DomExceptionCodeCase::legacy("DOMStringSizeError", 2, "DOMSTRING_SIZE_ERR"),
        DomExceptionCodeCase::legacy("HierarchyRequestError", 3, "HIERARCHY_REQUEST_ERR"),
        DomExceptionCodeCase::legacy("WrongDocumentError", 4, "WRONG_DOCUMENT_ERR"),
        DomExceptionCodeCase::legacy("InvalidCharacterError", 5, "INVALID_CHARACTER_ERR"),
        DomExceptionCodeCase::legacy("NoDataAllowedError", 6, "NO_DATA_ALLOWED_ERR"),
        DomExceptionCodeCase::legacy(
            "NoModificationAllowedError",
            7,
            "NO_MODIFICATION_ALLOWED_ERR",
        ),
        DomExceptionCodeCase::legacy("NotFoundError", 8, "NOT_FOUND_ERR"),
        DomExceptionCodeCase::legacy("NotSupportedError", 9, "NOT_SUPPORTED_ERR"),
        DomExceptionCodeCase::legacy("InUseAttributeError", 10, "INUSE_ATTRIBUTE_ERR"),
        DomExceptionCodeCase::legacy("InvalidStateError", 11, "INVALID_STATE_ERR"),
        DomExceptionCodeCase::legacy("SyntaxError", 12, "SYNTAX_ERR"),
        DomExceptionCodeCase::legacy("InvalidModificationError", 13, "INVALID_MODIFICATION_ERR"),
        DomExceptionCodeCase::legacy("NamespaceError", 14, "NAMESPACE_ERR"),
        DomExceptionCodeCase::legacy("InvalidAccessError", 15, "INVALID_ACCESS_ERR"),
        DomExceptionCodeCase::legacy("ValidationError", 16, "VALIDATION_ERR"),
        DomExceptionCodeCase::legacy("TypeMismatchError", 17, "TYPE_MISMATCH_ERR"),
        DomExceptionCodeCase::legacy("SecurityError", 18, "SECURITY_ERR"),
        DomExceptionCodeCase::legacy("NetworkError", 19, "NETWORK_ERR"),
        DomExceptionCodeCase::legacy("AbortError", 20, "ABORT_ERR"),
        DomExceptionCodeCase::legacy("URLMismatchError", 21, "URL_MISMATCH_ERR"),
        DomExceptionCodeCase::legacy("QuotaExceededError", 22, "QUOTA_EXCEEDED_ERR"),
        DomExceptionCodeCase::legacy("TimeoutError", 23, "TIMEOUT_ERR"),
        DomExceptionCodeCase::legacy("InvalidNodeTypeError", 24, "INVALID_NODE_TYPE_ERR"),
        DomExceptionCodeCase::legacy("DataCloneError", 25, "DATA_CLONE_ERR"),
        // Modern standard error names and default "Error" MUST report legacy code == 0
        DomExceptionCodeCase::modern("EncodingError"),
        DomExceptionCodeCase::modern("NotReadableError"),
        DomExceptionCodeCase::modern("UnknownError"),
        DomExceptionCodeCase::modern("ConstraintError"),
        DomExceptionCodeCase::modern("DataError"),
        DomExceptionCodeCase::modern("TransactionInactiveError"),
        DomExceptionCodeCase::modern("ReadOnlyError"),
        DomExceptionCodeCase::modern("VersionError"),
        DomExceptionCodeCase::modern("OperationError"),
        DomExceptionCodeCase::modern("NotAllowedError"),
        DomExceptionCodeCase::modern("OptOutError"),
        DomExceptionCodeCase::modern("Error"),
    ];

    if let Some(case) = CASES.first() {
        let DomExceptionCodeCase {
            name,
            legacy_code,
            constant_name,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §2.8.1 & §4.4 DOMException ({name}, code={legacy_code}, const={constant_name:?}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §4.4 `DOMException(message, name)` constructor custom/default behavior.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §4.4 DOMException constructor custom name/message and default arguments"]
fn webidl_gap_4_4_domexception_constructor_custom_name_and_message() {
    const CASES: &[DomExceptionCtorCase] = &[
        DomExceptionCtorCase::new(None, None, "", "Error", 0),
        DomExceptionCtorCase::new(Some("boom"), None, "boom", "Error", 0),
        DomExceptionCtorCase::new(
            Some("missing"),
            Some("NotFoundError"),
            "missing",
            "NotFoundError",
            8,
        ),
        DomExceptionCtorCase::new(Some(""), Some("SyntaxError"), "", "SyntaxError", 12),
        DomExceptionCtorCase::new(
            Some("custom"),
            Some("MyCustomError"),
            "custom",
            "MyCustomError",
            0,
        ),
        DomExceptionCtorCase::new(Some("empty"), Some(""), "empty", "", 0),
        DomExceptionCtorCase::new(Some("null"), Some("null"), "null", "null", 0),
        DomExceptionCtorCase::new(
            Some("quota"),
            Some("QuotaExceededError"),
            "quota",
            "QuotaExceededError",
            22,
        ),
        DomExceptionCtorCase::new(
            Some("denied"),
            Some("NotAllowedError"),
            "denied",
            "NotAllowedError",
            0,
        ),
    ];

    if let Some(case) = CASES.first() {
        let DomExceptionCtorCase {
            message_arg,
            name_arg,
            expected_message,
            expected_name,
            expected_code,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §4.4 DOMException ctor ({message_arg:?}, {name_arg:?} -> {expected_message:?}, {expected_name:?}, {expected_code}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}
