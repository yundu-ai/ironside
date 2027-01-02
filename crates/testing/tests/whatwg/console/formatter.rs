//! WHATWG Console §2.2 `Formatter(args)` and §2.2.1 format specifier WPT acceptance vectors.

/// Typed JS/Console argument representation used in normative §2.2 `Formatter(args)` vectors.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
enum ConsoleArg {
    Str(&'static str),
    Int(i64),
    Float(f64),
    Bool(bool),
    Null,
    Undefined,
    Symbol(&'static str),
    BigInt(&'static str),
    Object(&'static str),
}

/// WHATWG Console §2.2.1 `%s`, `%d`, `%i`, and `%f` specifier conversion vectors (16 cases).
#[test]
#[ignore = "spec gap: WHATWG Console §2.2.1 %s/%d/%i/%f Formatter conversions not yet implemented in ironside-debug"]
fn console_gap_formatter_string_integer_and_float_specifiers() {
    #[derive(Debug)]
    struct ScalarFormatCase {
        target: &'static str,
        args: &'static [ConsoleArg],
        expected_text: &'static str,
        expected_trailing: &'static [ConsoleArg],
    }

    let cases: &[ScalarFormatCase] = &[
        // %s: converts argument via %String%(current).
        ScalarFormatCase {
            target: "hello %s",
            args: &[ConsoleArg::Str("world")],
            expected_text: "hello world",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "%s %s %s %s",
            args: &[
                ConsoleArg::Bool(true),
                ConsoleArg::Null,
                ConsoleArg::Undefined,
                ConsoleArg::Int(42),
            ],
            expected_text: "true null undefined 42",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "sym=%s",
            args: &[ConsoleArg::Symbol("tok")],
            expected_text: "sym=Symbol(tok)",
            expected_trailing: &[],
        },
        // %d / %i: integer conversion via %parseInt%(current, 10), Symbol -> NaN, BigInt preserved.
        ScalarFormatCase {
            target: "count=%d idx=%i",
            args: &[ConsoleArg::Int(7), ConsoleArg::Int(-12)],
            expected_text: "count=7 idx=-12",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "trunc=%d neg=%i",
            args: &[ConsoleArg::Float(3.99), ConsoleArg::Float(-3.99)],
            expected_text: "trunc=3 neg=-3",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "sym-d=%d sym-i=%i",
            args: &[ConsoleArg::Symbol("a"), ConsoleArg::Symbol("b")],
            expected_text: "sym-d=NaN sym-i=NaN",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "big=%d big2=%i",
            args: &[
                ConsoleArg::BigInt("9007199254740993"),
                ConsoleArg::BigInt("-42"),
            ],
            expected_text: "big=9007199254740993 big2=-42",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "str-int=%d hex-radix10=%i bad=%d",
            args: &[
                ConsoleArg::Str("42px"),
                ConsoleArg::Str("0x10"),
                ConsoleArg::Str("abc"),
            ],
            expected_text: "str-int=42 hex-radix10=0 bad=NaN",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "null=%d undef=%i bool=%d",
            args: &[
                ConsoleArg::Null,
                ConsoleArg::Undefined,
                ConsoleArg::Bool(true),
            ],
            expected_text: "null=NaN undef=NaN bool=NaN",
            expected_trailing: &[],
        },
        // %f: float conversion via %parseFloat%(current), Symbol -> NaN.
        ScalarFormatCase {
            target: "val=%f neg=%f",
            args: &[ConsoleArg::Float(3.25), ConsoleArg::Float(-0.5)],
            expected_text: "val=3.25 neg=-0.5",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "sym-f=%f",
            args: &[ConsoleArg::Symbol("f")],
            expected_text: "sym-f=NaN",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "str-f=%f bad-f=%f",
            args: &[ConsoleArg::Str("2.5em"), ConsoleArg::Str("nope")],
            expected_text: "str-f=2.5 bad-f=NaN",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "inf=%f ninf=%f nan=%f",
            args: &[
                ConsoleArg::Float(f64::INFINITY),
                ConsoleArg::Float(f64::NEG_INFINITY),
                ConsoleArg::Float(f64::NAN),
            ],
            expected_text: "inf=Infinity ninf=-Infinity nan=NaN",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "big-f=%f",
            args: &[ConsoleArg::BigInt("123456")],
            expected_text: "big-f=123456",
            expected_trailing: &[],
        },
        // Mixed scalar specifiers in a single target string.
        ScalarFormatCase {
            target: "%s=%d (ratio=%f)",
            args: &[
                ConsoleArg::Str("fps"),
                ConsoleArg::Float(60.8),
                ConsoleArg::Float(0.95),
            ],
            expected_text: "fps=60 (ratio=0.95)",
            expected_trailing: &[],
        },
        ScalarFormatCase {
            target: "%i/%d/%f/%s",
            args: &[
                ConsoleArg::Int(1),
                ConsoleArg::Int(2),
                ConsoleArg::Float(3.5),
                ConsoleArg::Str("ok"),
            ],
            expected_text: "1/2/3.5/ok",
            expected_trailing: &[],
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Console §2.2.1 {:?} args={:?} -> {:?} trailing={:?} [{} vectors]",
            case.target,
            case.args,
            case.expected_text,
            case.expected_trailing,
            cases.len(),
        );
    }
}

/// WHATWG Console §2.2.1 `%o` (optimally useful), `%O` (generic JS object), and `%c` (CSS styling)
/// formatting directives (8 cases).
#[test]
#[ignore = "spec gap: WHATWG Console §2.2.1 %o/%O object formatting and %c CSS styling directives not yet implemented"]
fn console_gap_formatter_object_and_css_specifiers() {
    #[allow(dead_code)]
    #[derive(Debug, Clone, Copy)]
    enum OutputSegment {
        Text(&'static str),
        OptimalObject(&'static str),
        GenericObject(&'static str),
        CssStyle(&'static str),
    }

    #[derive(Debug)]
    struct RichFormatCase {
        target: &'static str,
        args: &'static [ConsoleArg],
        expected_segments: &'static [OutputSegment],
    }

    let cases: &[RichFormatCase] = &[
        // %o: optimally useful formatting (e.g., DOM/widget representation).
        RichFormatCase {
            target: "node: %o",
            args: &[ConsoleArg::Object("<div id='app'>")],
            expected_segments: &[
                OutputSegment::Text("node: "),
                OutputSegment::OptimalObject("<div id='app'>"),
            ],
        },
        // %O: generic JavaScript object formatting (own enumerable properties tree).
        RichFormatCase {
            target: "raw: %O",
            args: &[ConsoleArg::Object("{ id: 'app', tagName: 'DIV' }")],
            expected_segments: &[
                OutputSegment::Text("raw: "),
                OutputSegment::GenericObject("{ id: 'app', tagName: 'DIV' }"),
            ],
        },
        // %o and %O side-by-side preserve distinct representation kinds.
        RichFormatCase {
            target: "opt=%o gen=%O",
            args: &[ConsoleArg::Object("Element"), ConsoleArg::Object("Element")],
            expected_segments: &[
                OutputSegment::Text("opt="),
                OutputSegment::OptimalObject("Element"),
                OutputSegment::Text(" gen="),
                OutputSegment::GenericObject("Element"),
            ],
        },
        // %c: applies CSS declaration string to subsequent text.
        RichFormatCase {
            target: "%cstyled",
            args: &[ConsoleArg::Str("color: red; font-weight: bold")],
            expected_segments: &[
                OutputSegment::CssStyle("color: red; font-weight: bold"),
                OutputSegment::Text("styled"),
            ],
        },
        // Multiple %c directives switch and reset styling spans.
        RichFormatCase {
            target: "%cwarn %cplain",
            args: &[ConsoleArg::Str("color: orange"), ConsoleArg::Str("")],
            expected_segments: &[
                OutputSegment::CssStyle("color: orange"),
                OutputSegment::Text("warn "),
                OutputSegment::CssStyle(""),
                OutputSegment::Text("plain"),
            ],
        },
        // %c combined with %s and %d substitutes each specifier in left-to-right order.
        RichFormatCase {
            target: "%c[%s] count=%d",
            args: &[
                ConsoleArg::Str("color: cyan"),
                ConsoleArg::Str("net"),
                ConsoleArg::Int(3),
            ],
            expected_segments: &[
                OutputSegment::CssStyle("color: cyan"),
                OutputSegment::Text("[net] count=3"),
            ],
        },
        // %c with non-string argument converts style argument via String(current).
        RichFormatCase {
            target: "%ctext",
            args: &[ConsoleArg::Null],
            expected_segments: &[OutputSegment::CssStyle("null"), OutputSegment::Text("text")],
        },
        // Unmatched %c without a corresponding argument stays literal text.
        RichFormatCase {
            target: "%cfirst %cliteral",
            args: &[ConsoleArg::Str("color: green")],
            expected_segments: &[
                OutputSegment::CssStyle("color: green"),
                OutputSegment::Text("first %cliteral"),
            ],
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Console §2.2.1 {:?} args={:?} -> {:?} [{} vectors]",
            case.target,
            case.args,
            case.expected_segments,
            cases.len(),
        );
    }
}

/// WHATWG Console §2.2 `Formatter(args)` edge cases: literal/unknown specifiers, argument count
/// mismatches, non-string first argument bypass, and non-recursive substitution (12 cases).
#[test]
#[ignore = "spec gap: WHATWG Console §2.2 Formatter edge cases (literal %, arity mismatch, non-string first arg, non-recursive %s) not yet implemented"]
fn console_gap_formatter_edge_cases_and_non_recursive_substitution() {
    #[derive(Debug)]
    struct EdgeCase {
        args: &'static [ConsoleArg],
        expected_first: ConsoleArg,
        expected_rest: &'static [ConsoleArg],
        note: &'static str,
    }

    let cases: &[EdgeCase] = &[
        // Single-argument call returns args unchanged even if target contains specifiers.
        EdgeCase {
            args: &[ConsoleArg::Str("literal %s %d")],
            expected_first: ConsoleArg::Str("literal %s %d"),
            expected_rest: &[],
            note: "args.len() == 1 short-circuits Formatter",
        },
        // Unknown specifiers (%z, %S, trailing %) remain verbatim; unused arg stays trailing.
        EdgeCase {
            args: &[ConsoleArg::Str("keep %z %S %"), ConsoleArg::Int(1)],
            expected_first: ConsoleArg::Str("keep %z %S %"),
            expected_rest: &[ConsoleArg::Int(1)],
            note: "unknown and case-mismatched specifiers are not substituted",
        },
        // Literal `%%` without a valid specifier stays verbatim; extra arg remains trailing.
        EdgeCase {
            args: &[ConsoleArg::Str("100%%"), ConsoleArg::Int(1)],
            expected_first: ConsoleArg::Str("100%%"),
            expected_rest: &[ConsoleArg::Int(1)],
            note: "WHATWG Console §2.2.1 does not define %% as an escape sequence",
        },
        // `%%s`: first '%' is literal, followed by valid specifier `%s` which consumes the arg.
        EdgeCase {
            args: &[ConsoleArg::Str("%%s"), ConsoleArg::Str("ok")],
            expected_first: ConsoleArg::Str("%ok"),
            expected_rest: &[],
            note: "first valid specifier in '%%s' is '%s'",
        },
        // Fewer arguments than specifiers: unmatched trailing specifiers remain literal.
        EdgeCase {
            args: &[ConsoleArg::Str("%s %d %f"), ConsoleArg::Str("only")],
            expected_first: ConsoleArg::Str("only %d %f"),
            expected_rest: &[],
            note: "fewer args than specifiers leaves remaining specifiers verbatim",
        },
        // Extra trailing arguments beyond consumed specifiers are appended in order.
        EdgeCase {
            args: &[
                ConsoleArg::Str("id=%d"),
                ConsoleArg::Int(9),
                ConsoleArg::Str("extra1"),
                ConsoleArg::Bool(false),
            ],
            expected_first: ConsoleArg::Str("id=9"),
            expected_rest: &[ConsoleArg::Str("extra1"), ConsoleArg::Bool(false)],
            note: "excess arguments preserved after formatted target string",
        },
        // Non-string first argument skips Formatter completely (even if later args are strings).
        EdgeCase {
            args: &[
                ConsoleArg::Int(42),
                ConsoleArg::Str("%s"),
                ConsoleArg::Str("ignored"),
            ],
            expected_first: ConsoleArg::Int(42),
            expected_rest: &[ConsoleArg::Str("%s"), ConsoleArg::Str("ignored")],
            note: "non-string first arg bypasses Formatter",
        },
        EdgeCase {
            args: &[ConsoleArg::Object("{a: 1}"), ConsoleArg::Str("%d")],
            expected_first: ConsoleArg::Object("{a: 1}"),
            expected_rest: &[ConsoleArg::Str("%d")],
            note: "object first arg bypasses Formatter",
        },
        // Non-recursive substitution: specifiers inside a substituted %s value are NOT re-parsed.
        EdgeCase {
            args: &[
                ConsoleArg::Str("%s"),
                ConsoleArg::Str("%d"),
                ConsoleArg::Int(99),
            ],
            expected_first: ConsoleArg::Str("%d"),
            expected_rest: &[ConsoleArg::Int(99)],
            note: "substituted '%d' from %s must NOT consume trailing 99",
        },
        EdgeCase {
            args: &[
                ConsoleArg::Str("a=%s b=%d"),
                ConsoleArg::Str("%s"),
                ConsoleArg::Int(7),
                ConsoleArg::Str("tail"),
            ],
            expected_first: ConsoleArg::Str("a=%s b=7"),
            expected_rest: &[ConsoleArg::Str("tail")],
            note: "Formatter continues scanning original target after substituted span",
        },
        // Empty target string with extra args leaves target empty and preserves all extras.
        EdgeCase {
            args: &[ConsoleArg::Str(""), ConsoleArg::Int(1), ConsoleArg::Int(2)],
            expected_first: ConsoleArg::Str(""),
            expected_rest: &[ConsoleArg::Int(1), ConsoleArg::Int(2)],
            note: "empty target string with no specifiers",
        },
        // Adjacent specifiers without delimiter.
        EdgeCase {
            args: &[
                ConsoleArg::Str("%s%d%f"),
                ConsoleArg::Str("v"),
                ConsoleArg::Int(2),
                ConsoleArg::Float(0.5),
            ],
            expected_first: ConsoleArg::Str("v20.5"),
            expected_rest: &[],
            note: "adjacent specifiers concatenate directly",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG Console §2.2 edge {:?} -> first={:?} rest={:?} ({}) [{} vectors]",
            case.args,
            case.expected_first,
            case.expected_rest,
            case.note,
            cases.len(),
        );
    }
}
