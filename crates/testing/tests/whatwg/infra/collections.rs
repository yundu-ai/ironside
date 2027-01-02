//! WHATWG Infra §5 Data structures (lists, stacks, queues, ordered sets, ordered maps)
//! and §6 JSON conversion WPT-grade spec-gap conformance matrices (Option A `#[ignore]`).

/// WHATWG Infra §5.1 Lists, Stacks, and Queues: append, prepend, replace, insert, remove,
/// clone, sort, stack push/pop, and queue enqueue/dequeue semantics.
#[test]
#[ignore = "spec gap: WHATWG Infra §5.1 list/stack/queue primitives not yet implemented in ironside-core"]
fn infra_5_1_lists_stacks_and_queues_matrix() {
    #[derive(Debug)]
    struct ListOpCase {
        initial: &'static [&'static str],
        op: &'static str,
        expected: &'static [&'static str],
        note: &'static str,
    }

    let cases: &[ListOpCase] = &[
        ListOpCase {
            initial: &["a", "b"],
            op: "append('c')",
            expected: &["a", "b", "c"],
            note: "append adds item to end of list",
        },
        ListOpCase {
            initial: &["b", "c"],
            op: "prepend('a')",
            expected: &["a", "b", "c"],
            note: "prepend inserts item at index 0",
        },
        ListOpCase {
            initial: &["a", "x", "b", "x"],
            op: "replace('x' -> 'y')",
            expected: &["a", "y", "b", "y"],
            note: "replace updates EVERY matching item in place",
        },
        ListOpCase {
            initial: &["a", "c"],
            op: "insert(1, 'b')",
            expected: &["a", "b", "c"],
            note: "insert shifts subsequent items right",
        },
        ListOpCase {
            initial: &["a", "b", "a", "c"],
            op: "remove(item == 'a')",
            expected: &["b", "c"],
            note: "remove deletes ALL items matching condition",
        },
        ListOpCase {
            initial: &["a", "b"],
            op: "clone() then mutate original",
            expected: &["a", "b"],
            note: "clone produces independent shallow copy in identical order",
        },
        ListOpCase {
            initial: &["c", "a", "b", "a"],
            op: "sort(ascending)",
            expected: &["a", "a", "b", "c"],
            note: "sort orders items stably according to comparator",
        },
        ListOpCase {
            initial: &["a", "b"],
            op: "stack: push('c'), pop() -> Some('c')",
            expected: &["a", "b"],
            note: "stack is LIFO (push appends, pop removes last)",
        },
        ListOpCase {
            initial: &[],
            op: "stack: pop() -> None",
            expected: &[],
            note: "popping an empty stack returns nothing",
        },
        ListOpCase {
            initial: &["a", "b"],
            op: "queue: enqueue('c'), dequeue() -> Some('a')",
            expected: &["b", "c"],
            note: "queue is FIFO (enqueue appends, dequeue removes first)",
        },
        ListOpCase {
            initial: &[],
            op: "queue: dequeue() -> None",
            expected: &[],
            note: "dequeuing an empty queue returns nothing",
        },
    ];

    if let Some(c) = cases.first() {
        unimplemented!(
            "validate WHATWG Infra §5.1 list/stack/queue {:?} via {} -> {:?} ({}) [{} vectors]",
            c.initial,
            c.op,
            c.expected,
            c.note,
            cases.len()
        );
    }
}

/// WHATWG Infra §5.1.1 Ordered sets: insertion-order preservation, append/prepend no-op on
/// existing members, replace merging duplicates at first occurrence, subset/superset,
/// intersection, union, and integer range (`n..m`).
#[test]
#[ignore = "spec gap: WHATWG Infra §5.1.1 ordered set operations not yet implemented in ironside-core"]
fn infra_5_1_1_ordered_sets_matrix() {
    #[derive(Debug)]
    struct SetMutationCase {
        initial: &'static [&'static str],
        op: &'static str,
        expected: &'static [&'static str],
        note: &'static str,
    }

    let mutation_cases: &[SetMutationCase] = &[
        SetMutationCase {
            initial: &["a", "b"],
            op: "append('c')",
            expected: &["a", "b", "c"],
            note: "append new member preserves insertion order",
        },
        SetMutationCase {
            initial: &["a", "b"],
            op: "append('a')",
            expected: &["a", "b"],
            note: "append existing member is a no-op (MUST NOT move to end)",
        },
        SetMutationCase {
            initial: &["a", "b"],
            op: "prepend('z')",
            expected: &["z", "a", "b"],
            note: "prepend new member inserts at start",
        },
        SetMutationCase {
            initial: &["a", "b"],
            op: "prepend('b')",
            expected: &["a", "b"],
            note: "prepend existing member is a no-op (MUST NOT move to start)",
        },
        SetMutationCase {
            initial: &["a", "b", "c"],
            op: "replace('b', 'x')",
            expected: &["a", "x", "c"],
            note: "replace updates existing item in place",
        },
        SetMutationCase {
            initial: &["a", "b", "c"],
            op: "replace('a', 'c')",
            expected: &["c", "b"],
            note: "first of {a, c} is 'a' at index 0 -> replaced with 'c', second 'c' removed",
        },
        SetMutationCase {
            initial: &["a", "b", "c"],
            op: "replace('c', 'a')",
            expected: &["a", "b"],
            note: "first of {c, a} is 'a' at index 0 -> kept at index 0, 'c' removed",
        },
        SetMutationCase {
            initial: &["a", "b"],
            op: "replace('missing', 'x')",
            expected: &["a", "b"],
            note: "neither item nor replacement present -> no-op",
        },
    ];

    #[derive(Debug)]
    struct SetAlgebraCase {
        lhs: &'static [&'static str],
        rhs: &'static [&'static str],
        is_subset: bool,
        is_superset: bool,
        intersection: &'static [&'static str],
        union: &'static [&'static str],
    }

    let algebra_cases: &[SetAlgebraCase] = &[
        SetAlgebraCase {
            lhs: &[],
            rhs: &["a"],
            is_subset: true,
            is_superset: false,
            intersection: &[],
            union: &["a"],
        },
        SetAlgebraCase {
            lhs: &["a", "b"],
            rhs: &["b", "a"],
            is_subset: true,
            is_superset: true,
            intersection: &["a", "b"],
            union: &["a", "b"],
        },
        SetAlgebraCase {
            lhs: &["a", "b", "c"],
            rhs: &["c", "d", "a"],
            is_subset: false,
            is_superset: false,
            intersection: &["a", "c"],
            union: &["a", "b", "c", "d"],
        },
        SetAlgebraCase {
            lhs: &["a", "b"],
            rhs: &["c", "d"],
            is_subset: false,
            is_superset: false,
            intersection: &[],
            union: &["a", "b", "c", "d"],
        },
    ];

    let range_cases: &[(i32, i32, &[i32])] =
        &[(0, 0, &[]), (0, 4, &[0, 1, 2, 3]), (3, 6, &[3, 4, 5])];

    if let (Some(m), Some(a)) = (mutation_cases.first(), algebra_cases.first()) {
        unimplemented!(
            "validate WHATWG Infra §5.1.1 ordered set {:?} via {} -> {:?} ({}); algebra {:?}/{:?} (sub={}, sup={}, inter={:?}, union={:?}) [{} mut, {} alg, {} range vectors]",
            m.initial,
            m.op,
            m.expected,
            m.note,
            a.lhs,
            a.rhs,
            a.is_subset,
            a.is_superset,
            a.intersection,
            a.union,
            mutation_cases.len(),
            algebra_cases.len(),
            range_cases.len()
        );
    }
}

/// WHATWG Infra §5.2 Ordered maps: key insertion-order preservation on in-place value update,
/// get/set/remove/clear, re-insertion order after removal, and keys/values/clone views.
#[test]
#[ignore = "spec gap: WHATWG Infra §5.2 ordered map operations not yet implemented in ironside-core"]
fn infra_5_2_ordered_maps_matrix() {
    #[derive(Debug)]
    struct MapOpCase {
        initial: &'static [(&'static str, &'static str)],
        op: &'static str,
        expected_entries: &'static [(&'static str, &'static str)],
        expected_keys: &'static [&'static str],
        expected_values: &'static [&'static str],
        note: &'static str,
    }

    let cases: &[MapOpCase] = &[
        MapOpCase {
            initial: &[("k1", "v1"), ("k2", "v2")],
            op: "set('k3', 'v3')",
            expected_entries: &[("k1", "v1"), ("k2", "v2"), ("k3", "v3")],
            expected_keys: &["k1", "k2", "k3"],
            expected_values: &["v1", "v2", "v3"],
            note: "setting a new key appends entry at end",
        },
        MapOpCase {
            initial: &[("k1", "v1"), ("k2", "v2"), ("k3", "v3")],
            op: "set('k1', 'updated')",
            expected_entries: &[("k1", "updated"), ("k2", "v2"), ("k3", "v3")],
            expected_keys: &["k1", "k2", "k3"],
            expected_values: &["updated", "v2", "v3"],
            note: "updating an existing key MUST preserve original key position",
        },
        MapOpCase {
            initial: &[("k1", "v1"), ("k2", "v2"), ("k3", "v3")],
            op: "remove('k2')",
            expected_entries: &[("k1", "v1"), ("k3", "v3")],
            expected_keys: &["k1", "k3"],
            expected_values: &["v1", "v3"],
            note: "removing a key preserves relative order of remaining entries",
        },
        MapOpCase {
            initial: &[("k1", "v1"), ("k2", "v2")],
            op: "remove('k1'), set('k1', 'v1_new')",
            expected_entries: &[("k2", "v2"), ("k1", "v1_new")],
            expected_keys: &["k2", "k1"],
            expected_values: &["v2", "v1_new"],
            note: "re-inserting a removed key appends it at the end",
        },
        MapOpCase {
            initial: &[("a", "1"), ("b", "2")],
            op: "clear()",
            expected_entries: &[],
            expected_keys: &[],
            expected_values: &[],
            note: "clear empties all entries",
        },
        MapOpCase {
            initial: &[("a", "1"), ("b", "1")],
            op: "clone() + keys() + values()",
            expected_entries: &[("a", "1"), ("b", "1")],
            expected_keys: &["a", "b"],
            expected_values: &["1", "1"],
            note: "keys() returns ordered set; values() returns list allowing duplicates",
        },
    ];

    if let Some(c) = cases.first() {
        unimplemented!(
            "validate WHATWG Infra §5.2 ordered map {:?} via {} -> entries={:?}, keys={:?}, values={:?} ({}) [{} vectors]",
            c.initial,
            c.op,
            c.expected_entries,
            c.expected_keys,
            c.expected_values,
            c.note,
            cases.len()
        );
    }
}

/// WHATWG Infra §6 JSON: `parse JSON bytes to an Infra value` and
/// `serialize an Infra value to JSON bytes` covering UTF-8 BOM stripping, invalid UTF-8
/// replacement, surrogate escapes, number edge cases, and ordered-map key preservation.
#[test]
#[ignore = "spec gap: WHATWG Infra §6 JSON bytes <-> Infra value conversion not yet implemented in ironside-core"]
fn infra_6_json_bytes_parse_and_serialize_matrix() {
    #[derive(Debug)]
    struct JsonParseCase {
        bytes: &'static [u8],
        valid: bool,
        expected_summary: &'static str,
        note: &'static str,
    }

    let parse_cases: &[JsonParseCase] = &[
        JsonParseCase {
            bytes: br#"{"b":1,"a":[true,false,null,"hi"]}"#,
            valid: true,
            expected_summary: "ordered_map(b=1, a=[true, false, null, \"hi\"])",
            note: "object keys map to Infra ordered map; array maps to Infra list",
        },
        JsonParseCase {
            bytes: b"\xEF\xBB\xBF{\"ok\":true}",
            valid: true,
            expected_summary: "ordered_map(ok=true)",
            note: "single leading UTF-8 BOM stripped by UTF-8 decode before JSON.parse",
        },
        JsonParseCase {
            bytes: b"\xEF\xBB\xBF\xEF\xBB\xBF{}",
            valid: false,
            expected_summary: "error",
            note: "second UTF-8 BOM is not stripped and causes JSON syntax error",
        },
        JsonParseCase {
            bytes: b"\"\xFF\"",
            valid: true,
            expected_summary: "string(\"\\u{FFFD}\")",
            note: "invalid UTF-8 byte inside JSON string becomes U+FFFD via UTF-8 decode",
        },
        JsonParseCase {
            bytes: b"\xFF",
            valid: false,
            expected_summary: "error",
            note: "invalid UTF-8 outside string decodes to U+FFFD -> JSON syntax error",
        },
        JsonParseCase {
            bytes: br#""\uD83D\uDE00""#,
            valid: true,
            expected_summary: "string(\"😀\")",
            note: "valid UTF-16 surrogate pair escape decodes to astral scalar U+1F600",
        },
        JsonParseCase {
            bytes: br#""\uD800""#,
            valid: true,
            expected_summary: "string(lone_surrogate_0xD800)",
            note: "unpaired surrogate escape is valid in JSON/JS and Infra strings",
        },
        JsonParseCase {
            bytes: b"-0",
            valid: true,
            expected_summary: "number(-0.0)",
            note: "negative zero parses as IEEE 754 -0.0",
        },
        JsonParseCase {
            bytes: b"01",
            valid: false,
            expected_summary: "error",
            note: "leading zero on integer is invalid JSON",
        },
        JsonParseCase {
            bytes: b"[1,]",
            valid: false,
            expected_summary: "error",
            note: "trailing comma is invalid JSON",
        },
        JsonParseCase {
            bytes: br#"{"a":1,"a":2}"#,
            valid: true,
            expected_summary: "ordered_map(a=2)",
            note: "duplicate object keys: last value wins",
        },
    ];

    let serialize_cases: &[(&str, &[u8])] = &[
        ("null", b"null"),
        ("number(-0.0)", b"0"),
        (
            "string(\"a\\nb\\\"c\\\\d\\u{0000}\")",
            br#""a\nb\"c\\d\u0000""#,
        ),
        ("ordered_map(z=1, a=2)", br#"{"z":1,"a":2}"#),
        ("list([1, \"two\", true])", br#"[1,"two",true]"#),
    ];

    if let Some(c) = parse_cases.first() {
        unimplemented!(
            "validate WHATWG Infra §6 JSON bytes {:?} (valid={}, expected={}) ({}) [{} parse, {} serialize vectors]",
            c.bytes,
            c.valid,
            c.expected_summary,
            c.note,
            parse_cases.len(),
            serialize_cases.len()
        );
    }
}
