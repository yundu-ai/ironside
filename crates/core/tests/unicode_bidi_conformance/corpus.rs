use ironside_core::text::{TextDirection, resolve_bidi_paragraph};
use unicode_bidi::{BidiClass, bidi_class};

use crate::fixtures;

const BIDI_TEST: &str = "16.0.0/BidiTest.txt.gz";
const BIDI_TEST_SHA256: &str = "93e5eb9d88ca89dcf895f5576486a3363762ad2aa8f2db2fa56fe60cb82b9520";
const BIDI_CHARACTER_TEST: &str = "16.0.0/BidiCharacterTest.txt.gz";
const BIDI_CHARACTER_TEST_SHA256: &str =
    "d04a51a90052dcd71c4e91ee5b3a9d973ee35c12406b5a99875ac8163c8f2804";

const MAX_REPORTED_FAILURES: usize = 10;

fn class_representative(symbol: &str) -> (char, BidiClass) {
    match symbol {
        "L" => ('a', BidiClass::L),
        "R" => ('\u{05D0}', BidiClass::R),
        "AL" => ('\u{0627}', BidiClass::AL),
        "EN" => ('0', BidiClass::EN),
        "ES" => ('+', BidiClass::ES),
        "ET" => ('$', BidiClass::ET),
        "AN" => ('\u{0660}', BidiClass::AN),
        "CS" => (',', BidiClass::CS),
        "NSM" => ('\u{0300}', BidiClass::NSM),
        "BN" => ('\u{00AD}', BidiClass::BN),
        "B" => ('\u{2029}', BidiClass::B),
        "S" => ('\t', BidiClass::S),
        "WS" => (' ', BidiClass::WS),
        "ON" => ('!', BidiClass::ON),
        "LRE" => ('\u{202A}', BidiClass::LRE),
        "LRO" => ('\u{202D}', BidiClass::LRO),
        "RLE" => ('\u{202B}', BidiClass::RLE),
        "RLO" => ('\u{202E}', BidiClass::RLO),
        "PDF" => ('\u{202C}', BidiClass::PDF),
        "LRI" => ('\u{2066}', BidiClass::LRI),
        "RLI" => ('\u{2067}', BidiClass::RLI),
        "FSI" => ('\u{2068}', BidiClass::FSI),
        "PDI" => ('\u{2069}', BidiClass::PDI),
        other => panic!("unmapped Bidi_Class token: {other}"),
    }
}

fn parse_level_tokens(tokens: &str) -> Vec<Option<u8>> {
    tokens
        .split_whitespace()
        .map(|token| {
            if token == "x" {
                None
            } else {
                Some(
                    token
                        .parse::<u8>()
                        .unwrap_or_else(|error| panic!("bad level token {token}: {error}")),
                )
            }
        })
        .collect()
}

fn parse_order_tokens(tokens: &str) -> Vec<usize> {
    tokens
        .split_whitespace()
        .map(|token| {
            token
                .parse::<usize>()
                .unwrap_or_else(|error| panic!("bad reorder token {token}: {error}"))
        })
        .collect()
}

/// Compares resolved levels and visual order against a corpus expectation, ignoring indices the
/// corpus marks `x` (removed by UAX #9 rule X9 and therefore unspecified by the algorithm).
fn compare_resolution(
    actual_levels: &[u8],
    actual_order: &[usize],
    expected_levels: &[Option<u8>],
    expected_order: &[usize],
) -> Result<usize, String> {
    if actual_levels.len() != expected_levels.len() {
        return Err(format!(
            "level length mismatch: actual {} expected {}",
            actual_levels.len(),
            expected_levels.len()
        ));
    }
    let mut level_mismatches = Vec::new();
    for (index, expected) in expected_levels.iter().enumerate() {
        if let Some(level) = expected
            && actual_levels[index] != *level
        {
            level_mismatches.push(format!(
                "index {index}: actual level {} expected {level}",
                actual_levels[index]
            ));
        }
    }
    if !level_mismatches.is_empty() {
        return Err(level_mismatches.join("; "));
    }

    let actual_filtered: Vec<usize> = actual_order
        .iter()
        .copied()
        .filter(|index| *index < expected_levels.len() && expected_levels[*index].is_some())
        .collect();
    if actual_filtered != expected_order {
        return Err(format!(
            "reorder mismatch: actual {actual_filtered:?} expected {expected_order:?}"
        ));
    }
    Ok(expected_levels.len())
}

fn direction_for_mode(mode: u8) -> Option<TextDirection> {
    match mode {
        1 => None,
        2 => Some(TextDirection::Ltr),
        4 => Some(TextDirection::Rtl),
        other => panic!("unsupported paragraph mode bitset {other:#x}"),
    }
}

#[test]
fn bidi_class_representative_chars_map_exactly() {
    for symbol in [
        "L", "R", "AL", "EN", "ES", "ET", "AN", "CS", "NSM", "BN", "B", "S", "WS", "ON", "LRE",
        "LRO", "RLE", "RLO", "PDF", "LRI", "RLI", "FSI", "PDI",
    ] {
        let (ch, class) = class_representative(symbol);
        assert_eq!(
            bidi_class(ch),
            class,
            "representative for {symbol} has wrong class"
        );
    }
}

#[test]
fn bidi_test_16_0_0_full_conformance() {
    let text = fixtures::load_verified_fixture(BIDI_TEST, BIDI_TEST_SHA256);
    fixtures::assert_header(&text, "# BidiTest-16.0.0.txt");

    let mut expected_levels: Vec<Option<u8>> = Vec::new();
    let mut expected_order: Vec<usize> = Vec::new();
    let mut data_lines = 0usize;
    let mut cases = 0usize;
    let mut passed = 0usize;
    let mut level_positions = 0usize;
    let mut removed_positions = 0usize;
    let mut failures = Vec::new();

    for (line_index, raw_line) in text.lines().enumerate() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("@Levels:") {
            expected_levels = parse_level_tokens(rest);
            continue;
        }
        if let Some(rest) = line.strip_prefix("@Reorder:") {
            expected_order = parse_order_tokens(rest);
            continue;
        }
        if line.starts_with('@') {
            continue;
        }
        let (input, bitset) = line
            .split_once(';')
            .unwrap_or_else(|| panic!("malformed BidiTest line {}: {line}", line_index + 1));
        let symbols: Vec<&str> = input.split_whitespace().collect();
        let bits = u32::from_str_radix(bitset.trim(), 16)
            .unwrap_or_else(|error| panic!("bad bitset on line {}: {error}", line_index + 1));
        let mut sample = String::new();
        for symbol in &symbols {
            sample.push(class_representative(symbol).0);
        }
        if expected_levels.len() != symbols.len() {
            failures.push(format!(
                "line {}: @Levels length {} != input length {}",
                line_index + 1,
                expected_levels.len(),
                symbols.len()
            ));
            continue;
        }
        data_lines += 1;
        level_positions += expected_levels
            .iter()
            .filter(|level| level.is_some())
            .count();
        removed_positions += expected_levels
            .iter()
            .filter(|level| level.is_none())
            .count();

        for mode in [1u8, 2, 4] {
            if bits & u32::from(mode) == 0 {
                continue;
            }
            cases += 1;
            let resolution = resolve_bidi_paragraph(&sample, direction_for_mode(mode));
            match compare_resolution(
                &resolution.char_levels,
                &resolution.visual_char_order,
                &expected_levels,
                &expected_order,
            ) {
                Ok(_) => passed += 1,
                Err(detail) => {
                    if failures.len() < MAX_REPORTED_FAILURES {
                        failures.push(format!(
                            "line {} (mode {mode}, classes {}): {detail}",
                            line_index + 1,
                            symbols.join(" ")
                        ));
                    }
                }
            }
        }
    }

    println!(
        "BidiTest-16.0.0: data_lines={data_lines} cases={cases} matched={passed} \
         level_positions={level_positions} x9_removed_positions={removed_positions}"
    );
    assert!(
        failures.is_empty(),
        "BidiTest failures ({}/{cases}):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(data_lines, 490_846, "unexpected BidiTest data line count");
}

#[test]
fn bidi_character_test_16_0_0_full_conformance() {
    let text = fixtures::load_verified_fixture(BIDI_CHARACTER_TEST, BIDI_CHARACTER_TEST_SHA256);
    fixtures::assert_header(&text, "# BidiCharacterTest-16.0.0.txt");

    let mut cases = 0usize;
    let mut passed = 0usize;
    let mut level_positions = 0usize;
    let mut removed_positions = 0usize;
    let mut failures = Vec::new();

    for (line_index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(';').collect();
        if fields.len() != 5 {
            failures.push(format!(
                "line {}: expected 5 fields, found {}",
                line_index + 1,
                fields.len()
            ));
            continue;
        }
        let mut sample = String::new();
        for code_point in fields[0].split_whitespace() {
            let value = u32::from_str_radix(code_point, 16)
                .unwrap_or_else(|error| panic!("bad code point {code_point}: {error}"));
            sample.push(char::from_u32(value).unwrap_or_else(|| panic!("invalid U+{code_point}")));
        }
        let direction_mode = fields[1].trim().parse::<u8>().unwrap_or(0xff);
        let explicit = match direction_mode {
            0 => Some(TextDirection::Ltr),
            1 => Some(TextDirection::Rtl),
            2 => None,
            other => {
                failures.push(format!("line {}: bad direction {other}", line_index + 1));
                continue;
            }
        };
        let expected_paragraph_level = fields[2].trim().parse::<u8>().unwrap_or(0xff);
        let expected_levels = parse_level_tokens(fields[3]);
        let expected_order = parse_order_tokens(fields[4]);
        cases += 1;
        level_positions += expected_levels
            .iter()
            .filter(|level| level.is_some())
            .count();
        removed_positions += expected_levels
            .iter()
            .filter(|level| level.is_none())
            .count();

        let resolution = resolve_bidi_paragraph(&sample, explicit);
        let actual_direction = match resolution.paragraph_direction {
            TextDirection::Ltr => 0u8,
            TextDirection::Rtl => 1u8,
        };
        if actual_direction != expected_paragraph_level {
            failures.push(format!(
                "line {}: paragraph level {actual_direction} expected {expected_paragraph_level}",
                line_index + 1
            ));
            continue;
        }
        match compare_resolution(
            &resolution.char_levels,
            &resolution.visual_char_order,
            &expected_levels,
            &expected_order,
        ) {
            Ok(_) => passed += 1,
            Err(detail) => {
                if failures.len() < MAX_REPORTED_FAILURES {
                    failures.push(format!("line {}: {detail}", line_index + 1));
                }
            }
        }
    }

    println!(
        "BidiCharacterTest-16.0.0: cases={cases} matched={passed} \
         level_positions={level_positions} x9_removed_positions={removed_positions}"
    );
    assert!(
        failures.is_empty(),
        "BidiCharacterTest failures ({}/{cases}):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(cases, 91_707, "unexpected BidiCharacterTest case count");
}
