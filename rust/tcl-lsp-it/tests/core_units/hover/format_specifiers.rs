// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Specifier tables for `clock format`, `format` and `binary format`.

use tcl_ide_assist::hover::registry_pattern_format_hover;

pub(super) fn embedded_hover(source: &str, needle: &str, dialect: &str) -> Option<String> {
    super::super::install_surfaces();
    let analysis = super::analyse_for(source, dialect);
    let (line, character) = super::position_of(source, needle);
    let registry = analysis.resolved_registry().expect("retained registry");
    registry_pattern_format_hover(source, line, character, &analysis, registry)
        .map(|card| card.value)
}

fn embedded_card(source: &str, needle: &str, dialect: &str) -> String {
    embedded_hover(source, needle, dialect)
        .unwrap_or_else(|| panic!("missing {dialect} operand hover for {source}"))
}

fn clock_format_card(spec: &str) -> String {
    embedded_card(
        &format!("clock format 0 -format {{{spec}}}"),
        spec,
        "tcl8.6",
    )
}

fn sprintf_format_card(spec: &str, dialect: &str) -> String {
    embedded_card(&format!("format {{{spec}}}"), spec, dialect)
}

fn binary_format_card(spec: &str, dialect: &str) -> String {
    embedded_card(&format!("binary format {{{spec}}}"), spec, dialect)
}

fn rendered_specs(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| {
            line.strip_prefix("| `")?
                .split_once("` |")
                .map(|(spec, _)| spec)
        })
        .collect()
}

#[test]
fn binary_field_bytes_saturates_instead_of_overflowing() {
    for spec in ["d600000000", "i4294967295"] {
        let text = binary_format_card(spec, "tcl8.6");
        assert!(text.contains(&format!("| `{spec}` |")), "{text}");
        assert!(text.contains("| ? |"), "{text}");
    }
    let text = binary_format_card("i4", "tcl8.6");
    assert!(text.contains("| `i4` | i4 | int32 LE ×4 | 16 |"), "{text}");
}

// clock format hover

#[test]
fn scan_clock_specifiers_finds_each_specifier() {
    let text = clock_format_card("%Y-%m-%d %H:%M:%S");
    assert_eq!(rendered_specs(&text), ["%Y", "%m", "%d", "%H", "%M", "%S"]);
}

#[test]
fn scan_clock_specifiers_handles_locale_prefix() {
    let text = clock_format_card("%EY-%Om");
    assert_eq!(rendered_specs(&text), ["%EY", "%Om"]);
}

#[test]
fn scan_clock_specifiers_handles_literal_percent() {
    let text = clock_format_card("100%% complete");
    assert_eq!(rendered_specs(&text), ["%%"]);
}

#[test]
fn clock_format_hover_renders_specifier_table() {
    let text = clock_format_card("%Y-%m-%d");
    assert!(text.contains("**Clock format string**"), "{text}");
    assert!(text.contains("| `%Y` | 4-digit year |"), "{text}");
    assert!(text.contains("| `%m` | Month (01–12) |"), "{text}");
    assert!(text.contains("| `%d` | Day of month (01–31) |"), "{text}");
}

#[test]
fn clock_format_hover_marks_locale_modified_specifiers() {
    let text = clock_format_card("%EY");
    assert!(text.contains("(locale-modified)"), "{text}");
}

#[test]
fn clock_format_hover_handles_empty_format() {
    // An incomplete percent marker has no complete specifiers to display.
    let text = clock_format_card("no specifiers here %");
    assert!(text.contains("No specifiers found"), "{text}");
}

// sprintf format hover

#[test]
fn format_hover_uses_the_selected_complete_specifiers() {
    for (dialect, int64, long_long) in [
        ("tcl8.4", false, false),
        ("tcl8.6", false, true),
        ("tcl9.1", true, true),
    ] {
        let text = sprintf_format_card("%*d %ld %I64d %lld", dialect);
        let specs = rendered_specs(&text);
        assert!(specs.starts_with(&["%*d", "%ld"]), "{dialect}: {text}");
        assert_eq!(specs.contains(&"%I64d"), int64, "{dialect}: {text}");
        assert_eq!(specs.contains(&"%lld"), long_long, "{dialect}: {text}");
        let text = binary_format_card("cs", dialect);
        assert!(text.contains("2 fields, 3 bytes"), "{dialect}: {text}");
    }

    // The shipped Jim analysis surface has no format or binary hover schema.
    // Check Jim's accepted spellings at the public grammar boundary.
    let jim = tcl_registry::model::ingress::resolve_environment("jimtcl").analyser_profile();
    for (spelling, available) in [
        ("%*d", true),
        ("%ld", true),
        ("%I64d", false),
        ("%lld", true),
    ] {
        let mut end = 1;
        let spec = tcl_syntax::format::parse_spec(spelling.as_bytes(), &mut end).unwrap();
        assert_eq!(end, spelling.len(), "{spelling}");
        assert_eq!(
            tcl_syntax::format::is_available(&spec, jim),
            available,
            "{spelling}"
        );
    }
    let fields = tcl_cmd_core::binary::complete_specifiers(b"cs", jim).expect("Jim binary fields");
    assert_eq!(
        fields.iter().map(|field| field.letter).collect::<Vec<_>>(),
        [b'c', b's']
    );
}

#[test]
fn scan_sprintf_specifiers_finds_basic_types() {
    let text = sprintf_format_card("%d - %s : %x", "tcl8.6");
    assert_eq!(rendered_specs(&text), ["%d", "%s", "%x"]);
}

#[test]
fn scan_sprintf_specifiers_captures_width_and_precision() {
    let text = sprintf_format_card("%05d %-10s %.3f", "tcl8.6");
    assert_eq!(rendered_specs(&text), ["%05d", "%-10s", "%.3f"]);
}

#[test]
fn scan_sprintf_specifiers_captures_positional() {
    let text = sprintf_format_card("%1$s %2$d", "tcl8.6");
    assert_eq!(rendered_specs(&text), ["%1$s", "%2$d"]);
}

#[test]
fn scan_sprintf_specifiers_handles_literal_percent() {
    let text = sprintf_format_card("%% done", "tcl8.6");
    assert_eq!(rendered_specs(&text), ["%%"]);
}

#[test]
fn sprintf_format_hover_renders_specifier_table() {
    let text = sprintf_format_card("%d - %s", "tcl8.6");
    assert!(text.contains("**Format string** (sprintf-style)"), "{text}");
    assert!(text.contains("| `%d` | Signed decimal integer |"), "{text}");
    assert!(text.contains("| `%s` | String |"), "{text}");
}

#[test]
fn sprintf_format_hover_handles_empty_format() {
    // An incomplete percent marker has no complete specifiers to display.
    let text = sprintf_format_card("no specifiers here %", "tcl8.6");
    assert!(text.contains("No specifiers found"), "{text}");
}

// binary format hover

#[test]
fn scan_binary_fields_finds_basic_types() {
    let text = binary_format_card("a4 H2 i", "tcl8.6");
    assert_eq!(rendered_specs(&text), ["a4", "H2", "i"]);
    for (field, bytes) in [("a4", 4), ("H2", 1), ("i", 4)] {
        assert!(
            text.lines().any(|line| {
                line.starts_with(&format!("| `{field}` |"))
                    && line.ends_with(&format!("| {bytes} |"))
            }),
            "{text}"
        );
    }
}

#[test]
fn scan_binary_fields_handles_star_count() {
    let text = binary_format_card("a* I*", "tcl8.6");
    assert_eq!(rendered_specs(&text), ["a*", "I*"]);
    assert_eq!(
        text.lines().filter(|line| line.ends_with("| … |")).count(),
        2,
        "{text}"
    );
}

#[test]
fn binary_format_hover_renders_summary_and_detail_table() {
    let text = binary_format_card("a4 i", "tcl8.6");
    assert!(text.contains("**binary format**"), "{text}");
    assert!(text.contains("2 fields"), "{text}");
    assert!(text.contains("8 bytes"), "{text}");
    // Detail table now has 4 columns and a Bytes column.
    assert!(
        text.contains("| Spec | Variable | Type | Bytes |"),
        "{text}"
    );
    assert!(
        text.contains("| `a4` | a4 | str (null-pad) | 4 |"),
        "{text}"
    );
    assert!(text.contains("| `i` | i | int32 LE | 4 |"), "{text}");
}

#[test]
fn binary_format_hover_renders_byte_ruler_diagram() {
    let text = binary_format_card("c s i", "tcl8.6");
    // Diagram fenced in a code block.
    assert!(text.contains("```"), "{text}");
    // Box-drawing characters for the field boundaries.
    assert!(text.contains('┌'), "{text}");
    assert!(text.contains('┬'), "{text}");
    assert!(text.contains('┐'), "{text}");
    // Numeric ruler — 7 bytes total (1 + 2 + 4).
    assert!(text.contains("0   1"), "{text}");
}

#[test]
fn binary_format_hover_omits_diagram_when_total_exceeds_32_bytes() {
    // `d` is 8 bytes; five of them = 40 bytes — over the
    // 32-byte diagram budget.
    let text = binary_format_card("d5", "tcl8.6");
    assert!(text.contains("**binary format**"), "{text}");
    assert!(!text.contains('┌'), "diagram should be skipped: {text}");
}

#[test]
fn binary_format_hover_omits_diagram_when_size_unknown() {
    // `a*` has unknown byte count.
    let text = binary_format_card("a*", "tcl8.6");
    assert!(!text.contains('┌'), "{text}");
    // The Bytes column still renders `…` for star fields.
    assert!(
        text.contains("| `a*` | a* | str (null-pad) | … |"),
        "{text}"
    );
}

#[test]
fn binary_format_hover_labels_fields_with_arg_names() {
    let text = embedded_card("binary scan $buf {c i} byte word", "c i", "tcl8.6");
    assert!(text.contains("| `c` | byte |"), "{text}");
    assert!(text.contains("| `i` | word |"), "{text}");
    assert!(
        text.lines()
            .any(|line| line.trim_start().starts_with('│') && line.contains("word")),
        "{text}"
    );
}

#[test]
fn binary_format_hover_renders_uint_modifier() {
    let text = binary_format_card("iu", "tcl8.6");
    assert!(text.contains("uint32"), "{text}");
}

#[test]
fn binary_format_hover_no_specifiers_returns_friendly_message() {
    let text = binary_format_card("ZZZ", "tcl8.6");
    assert!(text.contains("No specifiers found"), "{text}");
}
