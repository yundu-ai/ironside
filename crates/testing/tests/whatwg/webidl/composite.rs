//! WHATWG Web IDL §3.2.17–§3.2.25 composite types and §3.7.3 overload resolution WPT vectors.

#[derive(Debug)]
struct CompositeCase {
    subject: &'static str,
    input: &'static str,
    expected_ok: bool,
    outcome: &'static str,
}

impl CompositeCase {
    const fn ok(subject: &'static str, input: &'static str, outcome: &'static str) -> Self {
        Self {
            subject,
            input,
            expected_ok: true,
            outcome,
        }
    }

    const fn err(subject: &'static str, input: &'static str, outcome: &'static str) -> Self {
        Self {
            subject,
            input,
            expected_ok: false,
            outcome,
        }
    }
}

#[derive(Debug)]
struct OverloadCase {
    overload_set: &'static str,
    call_args: &'static str,
    expected_target: Option<&'static str>,
}

impl OverloadCase {
    const fn ok(
        overload_set: &'static str,
        call_args: &'static str,
        expected_target: &'static str,
    ) -> Self {
        Self {
            overload_set,
            call_args,
            expected_target: Some(expected_target),
        }
    }

    const fn err(overload_set: &'static str, call_args: &'static str) -> Self {
        Self {
            overload_set,
            call_args,
            expected_target: None,
        }
    }
}

/// WHATWG Web IDL §3.2.17 dictionary conversion: inheritance order, defaults, and `required`.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.17 dictionary conversion (base-first lexicographical order, defaults, required members)"]
fn webidl_gap_3_2_17_dictionary_inheritance_order_and_required() {
    const CASES: &[CompositeCase] = &[
        CompositeCase::ok("omitted", "undefined", "empty dict; defaults applied"),
        CompositeCase::ok("null-dict", "null", "empty dict; defaults applied"),
        CompositeCase::err("primitive-num", "42", "TypeError"),
        CompositeCase::err("primitive-str", "\"{}\"", "TypeError"),
        CompositeCase::err("primitive-bool", "true", "TypeError"),
        CompositeCase::ok("undef-member", "{ method: undefined }", "default GET"),
        CompositeCase::err("missing-req", "{}", "missing required -> TypeError"),
        CompositeCase::err("undef-req", "{ id: undefined }", "required -> TypeError"),
        CompositeCase::ok("unknown-key", "{ id: 1, extra: 99 }", "ignored"),
        CompositeCase::ok("lex-order", "dict { z, a, m }", "UTF-16 order: a->m->z"),
        CompositeCase::ok(
            "inheritance-order",
            "GrandBase{z,b} -> Base{y,a} -> Derived{x,c}",
            "base-first lexicographical: b,z -> a,y -> c,x",
        ),
        CompositeCase::err(
            "getter-throws",
            "{ get a() { throw RangeError(); }, get b() {} }",
            "aborts before member b",
        ),
    ];

    if let Some(case) = CASES.first() {
        let CompositeCase {
            subject,
            input,
            expected_ok,
            outcome,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.17 dictionary conversion ({subject}, {input}, ok={expected_ok}, {outcome}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.20 nullable `T?`, §3.2.21 `sequence<T>`, and §3.2.22 `FrozenArray<T>`.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.20–§3.2.22 nullable T?, sequence<T>, and FrozenArray<T> conversions"]
fn webidl_gap_3_2_20_nullable_sequence_and_frozen_array_matrix() {
    const CASES: &[CompositeCase] = &[
        // Nullable T? (§3.2.20)
        CompositeCase::ok("DOMString?", "null", "None"),
        CompositeCase::ok("DOMString?", "undefined", "None"),
        CompositeCase::ok("DOMString?", "\"\"", "Some(\"\")"),
        CompositeCase::ok("boolean?", "false", "Some(false)"),
        CompositeCase::ok("long?", "0", "Some(0)"),
        // sequence<T> (§3.2.21)
        CompositeCase::ok("sequence<long>", "[1, 2.9, \"3\"]", "[1, 2, 3]"),
        CompositeCase::ok("sequence<long>", "new Set([10, 20])", "[10, 20]"),
        CompositeCase::ok("sequence<DOMString>", "gen('a','b')", "[\"a\", \"b\"]"),
        CompositeCase::err("sequence<long>", "\"123\"", "TypeError: non-Object"),
        CompositeCase::err("sequence<long>", "null", "TypeError: not iterable"),
        CompositeCase::err("sequence<long>", "{ length: 2, 0: 1 }", "no @@iterator"),
        CompositeCase::err("sequence<octet>", "[1, Symbol()]", "element TypeError"),
        // FrozenArray<T> (§3.2.22)
        CompositeCase::ok("FrozenArray<DOMString>", "[\"x\",\"y\"]", "Object.isFrozen"),
        CompositeCase::ok("FrozenArray<long>", "getter x2", "[SameObject] identity"),
        CompositeCase::err("FrozenArray<long>", "42", "TypeError: non-Object"),
    ];

    if let Some(case) = CASES.first() {
        unimplemented!(
            "WHATWG Web IDL §3.2.20–§3.2.22 nullable/sequence/FrozenArray: {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.23 `record<K, V>` key ordering, enumerable filtering, and duplicate overwrite.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.23 record<K, V> OwnPropertyKeys order, enumerable filter, and duplicate key overwrite"]
fn webidl_gap_3_2_23_record_conversion_key_order_and_dedup() {
    const CASES: &[CompositeCase] = &[
        CompositeCase::ok("record<DOMString, long>", "{ b: 1, a: 2 }", "[(b,1),(a,2)]"),
        CompositeCase::ok(
            "record<DOMString, long>",
            "{ b: 1, \"2\": 20, \"0\": 10, a: 2 }",
            "[(0,10),(2,20),(b,1),(a,2)] OwnPropertyKeys",
        ),
        CompositeCase::ok(
            "record<DOMString, long>",
            "{ [Symbol()]: 1, a: 2 }",
            "Symbol skipped",
        ),
        CompositeCase::ok("record<DOMString, long>", "non-enumerable prop", "skipped"),
        CompositeCase::ok("record<DOMString, long>", "prototype prop", "skipped"),
        CompositeCase::ok(
            "record<USVString, DOMString>",
            "{ \"\\uD800\": \"first\", \"a\": \"mid\", \"\\uFFFD\": \"second\" }",
            "[(\"\\u{FFFD}\",\"second\"),(\"a\",\"mid\")] overwrite in-place",
        ),
        CompositeCase::ok(
            "record<USVString, long>",
            "{ \"\\uD800\": 1, \"\\uDC00\": 2 }",
            "[(\"\\u{FFFD}\",2)] surrogate collision; later wins",
        ),
        CompositeCase::ok(
            "record<ByteString, DOMString>",
            "{ \"X\": \"ok\", \"\\u00FF\": \"b\" }",
            "1:1",
        ),
        CompositeCase::err(
            "record<ByteString, DOMString>",
            "{ \"\\u0100\": \"bad\" }",
            "TypeError > 0xFF",
        ),
        CompositeCase::err("record<DOMString, long>", "null", "TypeError: non-Object"),
        CompositeCase::err(
            "record<DOMString, long>",
            "undefined",
            "TypeError: non-Object",
        ),
    ];

    if let Some(case) = CASES.first() {
        unimplemented!(
            "WHATWG Web IDL §3.2.23 record<K, V> conversion: {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.24–§3.2.25 union flattening and distinguishable types matrix.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.24–§3.2.25 union flattening, nullable union rules, and distinguishable types table"]
fn webidl_gap_3_2_24_union_flattening_and_distinguishable_types() {
    const CASES: &[CompositeCase] = &[
        // Union member flattening & conversion priority
        CompositeCase::ok("((long or DOMString) or boolean)", "true", "boolean(true)"),
        CompositeCase::ok("(DOMString? or long)", "null", "nullable -> None"),
        CompositeCase::ok("(MyDict or DOMString)", "undefined", "dict with defaults"),
        CompositeCase::ok("(sequence<long> or DOMString)", "[1, 2]", "sequence<long>"),
        CompositeCase::ok("(MyInterface or MyDict)", "MyInterface", "platform object"),
        CompositeCase::ok("(long or DOMString)", "42", "Number -> long(42)"),
        CompositeCase::ok("(long or DOMString)", "\"42\"", "String -> DOMString"),
        // Distinguishable types table (§2.10.22)
        CompositeCase::ok("distinguishable", "boolean vs long", "distinguishable"),
        CompositeCase::err("distinguishable", "long vs double", "both numeric"),
        CompositeCase::err("distinguishable", "DOMString vs USVString", "both string"),
        CompositeCase::err(
            "distinguishable",
            "sequence<long> vs sequence<DOMString>",
            "both seq",
        ),
        CompositeCase::err(
            "distinguishable",
            "record<DOMString, long> vs MyDict",
            "both dict-like",
        ),
        CompositeCase::ok(
            "distinguishable",
            "MyInterface vs MyDict",
            "distinguishable",
        ),
        CompositeCase::ok(
            "distinguishable",
            "ArrayBuffer vs Uint8Array",
            "distinguishable",
        ),
    ];

    if let Some(case) = CASES.first() {
        unimplemented!(
            "WHATWG Web IDL §3.2.24–§3.2.25 union flattening/distinguishability: {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.7.3 function overload resolution algorithm matrix.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.7.3 overload resolution algorithm (effective overload set, argcount, distinguishing index)"]
fn webidl_gap_3_7_3_overload_resolution_algorithm_matrix() {
    const CASES: &[OverloadCase] = &[
        OverloadCase::err("f(long); f(DOMString, long)", "()"),
        OverloadCase::ok("f(long); f(DOMString, long)", "(10)", "f(long) argcount=1"),
        OverloadCase::ok(
            "f(long); f(DOMString, long)",
            "(\"hi\", 20)",
            "f(DOMString, long)",
        ),
        OverloadCase::ok(
            "f(long); f(DOMString, long)",
            "(\"hi\", 20, \"x\")",
            "extra truncated",
        ),
        OverloadCase::ok(
            "f(long, optional DOMString); f(DOMString)",
            "(1, undefined)",
            "omitted",
        ),
        OverloadCase::ok("f(boolean); f(long); f(DOMString)", "(true)", "d=0 Boolean"),
        OverloadCase::ok("f(boolean); f(long); f(DOMString)", "(42)", "d=0 Number"),
        OverloadCase::ok(
            "f(boolean); f(long); f(DOMString)",
            "(\"42\")",
            "d=0 String",
        ),
        OverloadCase::ok(
            "f(MyIface); f(sequence<long>); f(MyDict)",
            "(iface)",
            "platform first",
        ),
        OverloadCase::ok(
            "f(MyIface); f(sequence<long>); f(MyDict)",
            "([1,2])",
            "@@iterator -> seq",
        ),
        OverloadCase::ok(
            "f(MyIface); f(sequence<long>); f(MyDict)",
            "({k:1})",
            "non-iter -> dict",
        ),
        OverloadCase::ok("f(MyIface); f(MyDict)", "(null)", "null -> dict"),
        OverloadCase::ok(
            "f(CallbackFn); f(DOMString)",
            "(() => {})",
            "callable -> CallbackFn",
        ),
        OverloadCase::ok(
            "f(long... items); f(DOMString)",
            "(1, 2, 3)",
            "variadic argcount=3",
        ),
        OverloadCase::err("f(MyIface); f(ArrayBuffer)", "({})"),
    ];

    if let Some(case) = CASES.first() {
        let OverloadCase {
            overload_set,
            call_args,
            expected_target,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.7.3 overload resolution ({overload_set} with {call_args} -> {expected_target:?}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}
