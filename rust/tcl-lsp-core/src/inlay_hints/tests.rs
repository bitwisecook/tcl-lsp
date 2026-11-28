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

use super::*;

pub(super) fn whole_document_range(source: &str) -> LspRange {
    let line_count = source.lines().count().max(1);
    LspRange {
        start_line: 0,
        start_character: 0,
        end_line: u32::try_from(line_count - 1).unwrap_or(0),
        end_character: u32::MAX,
    }
}

#[test]
fn empty_hints_when_analysis_is_none() {
    let hints = inlay_hints(
        "set x 1\n",
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        whole_document_range("set x 1\n"),
        None,
        None,
        false,
        true,
    );
    assert_eq!(hints, [] as [crate::inlay_hints::InlayHint; 0]);
}

// built-in command synopsis hints

#[test]
fn synopsis_groups_rejoins_optional_flag_value() {
    let g = synopsis_groups("string compare ?-nocase? ?-length length? a b");
    assert_eq!(
        g,
        vec![
            "string",
            "compare",
            "?-nocase?",
            "?-length length?",
            "a",
            "b"
        ],
    );
}

#[test]
fn param_names_skips_flags_and_keeps_positionals() {
    // After `string compare`, the flags drop out leaving the
    // two required positionals.
    let names = param_names_from_synopsis(
        "string compare ?-nocase? ?-length length? string1 string2",
        2,
    );
    assert_eq!(
        names,
        vec![
            ("string1".to_string(), false),
            ("string2".to_string(), false)
        ],
    );
}

#[test]
fn param_names_stops_at_varargs() {
    let names = param_names_from_synopsis("string cat ?string1? ?string2 ...?", 2);
    // `?string1?` is an optional positional; `?string2 ...?`
    // is varargs → stop.
    assert_eq!(names, vec![("string1".to_string(), true)]);
}

#[test]
fn param_names_tags_optional_and_required() {
    // `puts ?-nonewline? ?channelId? string` — the flag drops,
    // `channelId` is optional, `string` is required.
    let names = param_names_from_synopsis("puts ?-nonewline? ?channelId? string", 1);
    assert_eq!(
        names,
        vec![
            ("channelId".to_string(), true),
            ("string".to_string(), false),
        ],
    );
}

#[test]
fn param_names_drops_flag_group_placeholders() {
    // `?options?` / `?switches?` are flag-group docs, not params.
    let names = param_names_from_synopsis("cmd ?options? path", 1);
    assert_eq!(names, vec![("path".to_string(), false)]);
    let names = param_names_from_synopsis("cmd ?switches? path", 1);
    assert_eq!(names, vec![("path".to_string(), false)]);
}

#[test]
fn param_names_skips_optional_varargs_flag_group_then_labels_positionals() {
    // `lsearch ?option ...? list pattern` (the actual registry hover
    // synopsis) — the `?option ...?` flag-group placeholder must be
    // skipped, NOT treated as a hard varargs stop that drops the real
    // `list` / `pattern` positionals after it.
    let names = param_names_from_synopsis("lsearch ?option ...? list pattern", 1);
    assert_eq!(
        names,
        vec![("list".to_string(), false), ("pattern".to_string(), false)],
    );
    // A *non-optional* `...` repeat marker still stops the parse, after
    // the preceding plain positional is labelled.
    let names = param_names_from_synopsis("cmd first ...", 1);
    assert_eq!(names, vec![("first".to_string(), false)]);
}

#[test]
fn select_prefers_required_trailing_positional() {
    // One supplied arg against `?channelId? string` binds to the
    // required `string`, not the leading optional `channelId`.
    let params = vec![
        ("channelId".to_string(), true),
        ("string".to_string(), false),
    ];
    assert_eq!(select_param_names(&params, 1), vec!["string"]);
    // Two args fill the optional then the required.
    assert_eq!(select_param_names(&params, 2), vec!["channelId", "string"]);
}

// inferred type hints (InlayHintKind::Type)

// format-string specifier hints (InlayHintKind::Type)

// `ss` is two short-integer fields on every release (tclsh 8.4.20 through
// 9.0.4 all pack four bytes), so it earns two hints — the shared owner
// used to swallow the second `s` as a signedness modifier and emit one.
