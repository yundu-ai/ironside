//! WHATWG Web IDL §3.2 primitive type conversion WPT spec-gap vectors.
//!
//! Covers `boolean`, all 8 integer types (`byte`, `octet`, `short`, `unsigned short`,
//! `long`, `unsigned long`, `long long`, `unsigned long long`) under default modular wrap,
//! `[EnforceRange]`, and `[Clamp]` (IEEE 754 round-ties-to-even), plus `float`,
//! `unrestricted float`, `double`, and `unrestricted double`.

#[derive(Debug)]
struct BoolCase {
    js_input: &'static str,
    expected: bool,
}

#[derive(Debug)]
struct IntCase {
    idl_type: &'static str,
    input: f64,
    expected: Option<i128>,
}

impl IntCase {
    const fn ok(idl_type: &'static str, input: f64, expected: i128) -> Self {
        Self {
            idl_type,
            input,
            expected: Some(expected),
        }
    }

    const fn err(idl_type: &'static str, input: f64) -> Self {
        Self {
            idl_type,
            input,
            expected: None,
        }
    }
}

#[derive(Debug)]
struct FloatCase {
    idl_type: &'static str,
    input: f64,
    expected: Option<&'static str>,
}

impl FloatCase {
    const fn ok(idl_type: &'static str, input: f64, expected: &'static str) -> Self {
        Self {
            idl_type,
            input,
            expected: Some(expected),
        }
    }

    const fn err(idl_type: &'static str, input: f64) -> Self {
        Self {
            idl_type,
            input,
            expected: None,
        }
    }
}

/// WHATWG Web IDL §3.2.3 ECMAScript ToBoolean conversion for IDL `boolean`.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.3 ECMAScript ToBoolean conversion for IDL boolean"]
fn webidl_gap_3_2_3_boolean_conversion_matrix() {
    const CASES: &[BoolCase] = &[
        BoolCase {
            js_input: "undefined",
            expected: false,
        },
        BoolCase {
            js_input: "null",
            expected: false,
        },
        BoolCase {
            js_input: "false",
            expected: false,
        },
        BoolCase {
            js_input: "+0.0",
            expected: false,
        },
        BoolCase {
            js_input: "-0.0",
            expected: false,
        },
        BoolCase {
            js_input: "NaN",
            expected: false,
        },
        BoolCase {
            js_input: "\"\"",
            expected: false,
        },
        BoolCase {
            js_input: "0n",
            expected: false,
        },
        BoolCase {
            js_input: "true",
            expected: true,
        },
        BoolCase {
            js_input: "-1.0",
            expected: true,
        },
        BoolCase {
            js_input: "1.0",
            expected: true,
        },
        BoolCase {
            js_input: "Infinity",
            expected: true,
        },
        BoolCase {
            js_input: "-Infinity",
            expected: true,
        },
        BoolCase {
            js_input: "\"false\"",
            expected: true,
        },
        BoolCase {
            js_input: "\"0\"",
            expected: true,
        },
        BoolCase {
            js_input: "{}",
            expected: true,
        },
        BoolCase {
            js_input: "[]",
            expected: true,
        },
        BoolCase {
            js_input: "1n",
            expected: true,
        },
        BoolCase {
            js_input: "Symbol()",
            expected: true,
        },
    ];

    if let Some(case) = CASES.first() {
        let BoolCase { js_input, expected } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.3 boolean conversion ({js_input} -> {expected}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.4–§3.2.9 default modular integer conversions across all 8 integer types.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.4–§3.2.9 default modular wrap for all 8 integer types including 2^53 - 1 precision boundary"]
fn webidl_gap_3_2_4_integer_default_modular_wrap_matrix() {
    // 2^53 - 1 = 9_007_199_254_740_991 (MAX_SAFE_INTEGER)
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    const CASES: &[IntCase] = &[
        // byte (-128..=127)
        IntCase::ok("byte", 0.0, 0),
        IntCase::ok("byte", -0.0, 0),
        IntCase::ok("byte", 127.0, 127),
        IntCase::ok("byte", 128.0, -128),
        IntCase::ok("byte", -129.0, 127),
        IntCase::ok("byte", 256.0, 0),
        IntCase::ok("byte", 1.9, 1),
        IntCase::ok("byte", -1.9, -1),
        IntCase::ok("byte", f64::NAN, 0),
        IntCase::ok("byte", f64::INFINITY, 0),
        IntCase::ok("byte", f64::NEG_INFINITY, 0),
        // octet (0..=255)
        IntCase::ok("octet", 0.0, 0),
        IntCase::ok("octet", 255.0, 255),
        IntCase::ok("octet", 256.0, 0),
        IntCase::ok("octet", 257.9, 1),
        IntCase::ok("octet", -1.0, 255),
        IntCase::ok("octet", -257.0, 255),
        IntCase::ok("octet", f64::NAN, 0),
        IntCase::ok("octet", f64::INFINITY, 0),
        // short (-32768..=32767)
        IntCase::ok("short", 32_767.0, 32_767),
        IntCase::ok("short", 32_768.0, -32_768),
        IntCase::ok("short", -32_769.0, 32_767),
        IntCase::ok("short", 65_536.0, 0),
        IntCase::ok("short", f64::NAN, 0),
        // unsigned short (0..=65535)
        IntCase::ok("unsigned short", 65_535.0, 65_535),
        IntCase::ok("unsigned short", 65_536.0, 0),
        IntCase::ok("unsigned short", -1.0, 65_535),
        IntCase::ok("unsigned short", f64::NEG_INFINITY, 0),
        // long (-2^31..=2^31-1)
        IntCase::ok("long", 2_147_483_647.0, 2_147_483_647),
        IntCase::ok("long", 2_147_483_648.0, -2_147_483_648),
        IntCase::ok("long", -2_147_483_649.0, 2_147_483_647),
        IntCase::ok("long", 4_294_967_296.0, 0),
        // unsigned long (0..=2^32-1)
        IntCase::ok("unsigned long", 4_294_967_295.0, 4_294_967_295),
        IntCase::ok("unsigned long", 4_294_967_296.0, 0),
        IntCase::ok("unsigned long", -1.0, 4_294_967_295),
        // long long (-2^63..=2^63-1) including 2^53 - 1 precision boundary
        IntCase::ok("long long", MAX_SAFE, 9_007_199_254_740_991),
        IntCase::ok("long long", -MAX_SAFE, -9_007_199_254_740_991),
        IntCase::ok("long long", 9_007_199_254_740_992.0, 9_007_199_254_740_992),
        IntCase::ok("long long", 9_223_372_036_854_775_808.0, i64::MIN as i128),
        IntCase::ok("long long", f64::NAN, 0),
        IntCase::ok("long long", f64::INFINITY, 0),
        // unsigned long long (0..=2^64-1) including 2^53 - 1 precision boundary
        IntCase::ok("unsigned long long", 0.0, 0),
        IntCase::ok("unsigned long long", MAX_SAFE, 9_007_199_254_740_991),
        IntCase::ok("unsigned long long", -1.0, u64::MAX as i128),
        IntCase::ok("unsigned long long", 18_446_744_073_709_551_616.0, 0),
        IntCase::ok("unsigned long long", f64::NAN, 0),
    ];

    if let Some(case) = CASES.first() {
        let IntCase {
            idl_type,
            input,
            expected,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.4–§3.2.9 default integer conversion ({idl_type} {input} -> {expected:?}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.3.6 `[EnforceRange]` across all 8 integer types (including `±(2^53 - 1)`).
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.3.6 [EnforceRange] integer conversion and TypeError boundaries"]
fn webidl_gap_3_3_6_enforce_range_integer_matrix() {
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    const ABOVE_SAFE: f64 = 9_007_199_254_740_992.0; // 2^53 -> MUST throw for [EnforceRange] 64-bit
    const CASES: &[IntCase] = &[
        // byte
        IntCase::ok("byte", -128.9, -128),
        IntCase::ok("byte", 127.9, 127),
        IntCase::err("byte", -129.0),
        IntCase::err("byte", 128.0),
        IntCase::err("byte", f64::NAN),
        IntCase::err("byte", f64::INFINITY),
        // octet
        IntCase::ok("octet", 0.0, 0),
        IntCase::ok("octet", -0.9, 0),
        IntCase::ok("octet", 255.9, 255),
        IntCase::err("octet", -1.0),
        IntCase::err("octet", 256.0),
        IntCase::err("octet", f64::NAN),
        IntCase::err("octet", f64::NEG_INFINITY),
        // short & unsigned short
        IntCase::ok("short", -32_768.9, -32_768),
        IntCase::ok("short", 32_767.9, 32_767),
        IntCase::err("short", 32_768.0),
        IntCase::err("short", -32_769.0),
        IntCase::ok("unsigned short", 65_535.9, 65_535),
        IntCase::err("unsigned short", -1.0),
        IntCase::err("unsigned short", 65_536.0),
        // long & unsigned long
        IntCase::ok("long", 2_147_483_647.9, 2_147_483_647),
        IntCase::ok("long", -2_147_483_648.9, -2_147_483_648),
        IntCase::err("long", 2_147_483_648.0),
        IntCase::err("long", -2_147_483_649.0),
        IntCase::ok("unsigned long", 4_294_967_295.9, 4_294_967_295),
        IntCase::err("unsigned long", -1.0),
        IntCase::err("unsigned long", 4_294_967_296.0),
        // long long & unsigned long long: Web IDL §3.2.4 enforces ±(2^53 - 1) safe range
        IntCase::ok("long long", MAX_SAFE, 9_007_199_254_740_991),
        IntCase::ok("long long", -MAX_SAFE, -9_007_199_254_740_991),
        IntCase::err("long long", ABOVE_SAFE),
        IntCase::err("long long", -ABOVE_SAFE),
        IntCase::err("long long", f64::INFINITY),
        IntCase::ok("unsigned long long", 0.0, 0),
        IntCase::ok("unsigned long long", MAX_SAFE, 9_007_199_254_740_991),
        IntCase::err("unsigned long long", -1.0),
        IntCase::err("unsigned long long", ABOVE_SAFE),
        IntCase::err("unsigned long long", f64::NAN),
    ];

    if let Some(case) = CASES.first() {
        unimplemented!(
            "WHATWG Web IDL §3.3.6 [EnforceRange] integer conversion: {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.3.3 `[Clamp]` integer conversion with IEEE 754 round-ties-to-even.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.3.3 [Clamp] saturation and IEEE 754 round-ties-to-even (banker's rounding)"]
fn webidl_gap_3_3_3_clamp_bankers_rounding_matrix() {
    const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
    const CASES: &[IntCase] = &[
        // IEEE 754 round-ties-to-even (banker's rounding)
        IntCase::ok("octet", 0.5, 0),
        IntCase::ok("octet", 1.5, 2),
        IntCase::ok("octet", 2.5, 2),
        IntCase::ok("octet", 3.5, 4),
        IntCase::ok("octet", 4.5, 4),
        IntCase::ok("byte", -0.5, 0),
        IntCase::ok("byte", -1.5, -2),
        IntCase::ok("byte", -2.5, -2),
        IntCase::ok("byte", -3.5, -4),
        // Saturation & non-finite handling across all 8 integer types
        IntCase::ok("octet", -10.0, 0),
        IntCase::ok("octet", 999.0, 255),
        IntCase::ok("octet", f64::NAN, 0),
        IntCase::ok("octet", f64::INFINITY, 255),
        IntCase::ok("octet", f64::NEG_INFINITY, 0),
        IntCase::ok("byte", -200.0, -128),
        IntCase::ok("byte", 200.0, 127),
        IntCase::ok("byte", f64::NAN, 0),
        IntCase::ok("short", -99_999.0, -32_768),
        IntCase::ok("short", 99_999.0, 32_767),
        IntCase::ok("unsigned short", -5.0, 0),
        IntCase::ok("unsigned short", 100_000.0, 65_535),
        IntCase::ok("long", -3_000_000_000.0, -2_147_483_648),
        IntCase::ok("long", 3_000_000_000.0, 2_147_483_647),
        IntCase::ok("unsigned long", -1.0, 0),
        IntCase::ok("unsigned long", 5_000_000_000.0, 4_294_967_295),
        // [Clamp] on 64-bit integers clamps to ±(2^53 - 1) / 0..=(2^53 - 1)
        IntCase::ok("long long", f64::INFINITY, MAX_SAFE as i128),
        IntCase::ok("long long", f64::NEG_INFINITY, -(MAX_SAFE as i128)),
        IntCase::ok("long long", f64::NAN, 0),
        IntCase::ok("unsigned long long", f64::INFINITY, MAX_SAFE as i128),
        IntCase::ok("unsigned long long", -100.0, 0),
    ];

    if let Some(case) = CASES.first() {
        unimplemented!(
            "WHATWG Web IDL §3.3.3 [Clamp] integer conversion: {case:?} [{} vectors]",
            CASES.len()
        );
    }
}

/// WHATWG Web IDL §3.2.5–§3.2.8 `float`, `unrestricted float`, `double`, `unrestricted double`.
#[test]
#[ignore = "spec gap: WHATWG Web IDL §3.2.5–§3.2.8 float/double -0.0 normalization, NaN/Infinity rejection, and f32 overflow"]
fn webidl_gap_3_2_5_float_and_double_matrix() {
    const CASES: &[FloatCase] = &[
        // float (finite IEEE 754 binary32; -0.0 normalizes to +0.0)
        FloatCase::ok("float", 0.0, "+0.0"),
        FloatCase::ok("float", -0.0, "+0.0"),
        FloatCase::ok("float", 1.5, "1.5f32"),
        FloatCase::ok("float", 3.402_823_4e38, "f32::MAX"),
        FloatCase::ok("float", 1e-46, "+0.0 (underflow to zero)"),
        FloatCase::err("float", f64::NAN),
        FloatCase::err("float", f64::INFINITY),
        FloatCase::err("float", f64::NEG_INFINITY),
        FloatCase::err("float", 3.402_823_6e38),
        FloatCase::err("float", -3.402_823_6e38),
        // unrestricted float (allows NaN/±Infinity and f32 overflow to ±Infinity)
        FloatCase::ok("unrestricted float", -0.0, "+0.0"),
        FloatCase::ok("unrestricted float", f64::NAN, "NaN"),
        FloatCase::ok("unrestricted float", f64::INFINITY, "+Infinity"),
        FloatCase::ok("unrestricted float", f64::NEG_INFINITY, "-Infinity"),
        FloatCase::ok(
            "unrestricted float",
            3.402_823_6e38,
            "+Infinity (f32 overflow)",
        ),
        FloatCase::ok(
            "unrestricted float",
            -3.402_823_6e38,
            "-Infinity (f32 overflow)",
        ),
        // double (finite IEEE 754 binary64; -0.0 normalizes to +0.0)
        FloatCase::ok("double", 0.0, "+0.0"),
        FloatCase::ok("double", -0.0, "+0.0"),
        FloatCase::ok("double", f64::MAX, "f64::MAX"),
        FloatCase::ok("double", -f64::MAX, "-f64::MAX"),
        FloatCase::ok("double", f64::MIN_POSITIVE, "f64::MIN_POSITIVE"),
        FloatCase::err("double", f64::NAN),
        FloatCase::err("double", f64::INFINITY),
        FloatCase::err("double", f64::NEG_INFINITY),
        // unrestricted double (allows NaN/±Infinity; -0.0 normalizes to +0.0)
        FloatCase::ok("unrestricted double", -0.0, "+0.0"),
        FloatCase::ok("unrestricted double", f64::NAN, "NaN"),
        FloatCase::ok("unrestricted double", f64::INFINITY, "+Infinity"),
        FloatCase::ok("unrestricted double", f64::NEG_INFINITY, "-Infinity"),
        FloatCase::ok("unrestricted double", f64::MAX, "f64::MAX"),
    ];

    if let Some(case) = CASES.first() {
        let FloatCase {
            idl_type,
            input,
            expected,
        } = case;
        unimplemented!(
            "WHATWG Web IDL §3.2.5–§3.2.8 float/double conversion ({idl_type} {input} -> {expected:?}): {case:?} [{} vectors]",
            CASES.len()
        );
    }
}
