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

//! `namespace eval`, `inscope`, `code`, `path`, `import` and `export`.

use super::*;

// handle_namespace_export_command

#[test]
fn handle_namespace_export_records_pattern() {
    let mut a = Analyser::new();
    a.handle_namespace_export_command(
        &["export".to_string(), "bar".to_string()],
        &[esc_tok(span(0, 6)), esc_tok(span(7, 10))],
        &[],
    );
    assert_eq!(a.result.namespace_exports.len(), 1);
    assert_eq!(a.result.namespace_exports[0].ns, "::");
    assert_eq!(a.result.namespace_exports[0].pattern, "bar");
}

#[test]
fn handle_namespace_export_records_multiple_patterns() {
    let mut a = Analyser::new();
    a.handle_namespace_export_command(
        &["export".to_string(), "bar".to_string(), "b*".to_string()],
        &[
            esc_tok(span(0, 6)),
            esc_tok(span(7, 10)),
            esc_tok(span(11, 13)),
        ],
        &[],
    );
    let patterns: Vec<&str> = a
        .result
        .namespace_exports
        .iter()
        .map(|e| e.pattern.as_str())
        .collect();
    assert_eq!(patterns, vec!["bar", "b*"]);
}

/// `NamespaceExportCmd` calls `Tcl_Export` per pattern and returns on the
/// first failure, so a qualified pattern aborts the loop — the patterns
/// *before* it are committed, the ones after are never exported at all.
/// Oracle rows (identical on tclsh 8.6.16 and 9.0.4, `namespace export`
/// read back from the namespace afterwards):
///
/// | script | exports |
/// |---|---|
/// | `namespace export ::bad ok` | nothing |
/// | `namespace export ok ::bad` | `ok` |
/// | `namespace export one ::bad three` | `one` |
#[test]
fn handle_namespace_export_stops_at_the_first_qualified_pattern() {
    let recorded = |words: &[&str]| -> Vec<String> {
        let mut a = Analyser::new();
        let args: Vec<String> = std::iter::once("export".to_string())
            .chain(words.iter().map(|w| (*w).to_string()))
            .collect();
        let tokens: Vec<Token> = (0..args.len())
            .map(|i| {
                let start = u32::try_from(i).expect("small index") * 10;
                esc_tok(span(start, start + 5))
            })
            .collect();
        a.handle_namespace_export_command(&args, &tokens, &[]);
        a.result
            .namespace_exports
            .iter()
            .map(|e| e.pattern.clone())
            .collect()
    };

    // The bad pattern is first: nothing is exported.
    assert_eq!(recorded(&["::bad", "ok"]), [] as [std::string::String; 0]);
    // …and after a valid one: only the valid one survives.
    assert_eq!(recorded(&["ok", "::bad"]), vec!["ok".to_string()]);
    assert_eq!(
        recorded(&["one", "::bad", "three"]),
        vec!["one".to_string()]
    );
    // A *relative* qualifier is equally invalid (oracle: `namespace
    // export sub::pat` errors), so it aborts too.
    assert_eq!(
        recorded(&["sub::pat", "ok"]),
        [] as [std::string::String; 0]
    );
    // A lone colon is not a separator, so `a:b` is a perfectly valid
    // pattern and must not abort (oracle: exports `a:b`).
    assert_eq!(
        recorded(&["a:b", "ok"]),
        vec!["a:b".to_string(), "ok".to_string()]
    );
    // The empty pattern is valid too (oracle: exports `{} ok`).
    assert_eq!(recorded(&["", "ok"]), vec![String::new(), "ok".to_string()]);
}

#[test]
fn handle_namespace_export_skips_dynamic_pattern() {
    let mut a = Analyser::new();
    a.handle_namespace_export_command(
        &["export".to_string(), "$dyn".to_string()],
        &[esc_tok(span(0, 6)), esc_tok(span(7, 11))],
        &[],
    );
    assert_eq!(
        a.result.namespace_exports.len(),
        0,
        "a dynamic pattern can't be statically recorded"
    );
}

// handle_namespace_path_command

/// The two-word literal set form records entries under the declaring
/// namespace; a later declaration replaces the whole path (C Tcl
/// semantics), and entries are kept as written (rooting happens in the
/// shared candidate builder).
#[test]
fn handle_namespace_path_records_and_replaces() {
    let mut a = Analyser::new();
    a.handle_namespace_path_command(&["path".to_string(), "::u ::v".to_string()], &[], &[]);
    assert_eq!(
        a.namespace_paths.get("::").map(Vec::as_slice),
        Some(&["::u".to_string(), "::v".to_string()][..]),
    );
    a.handle_namespace_path_command(&["path".to_string(), "inner".to_string()], &[], &[]);
    assert_eq!(
        a.namespace_paths.get("::").map(Vec::as_slice),
        Some(&["inner".to_string()][..]),
        "each namespace path declaration replaces the whole path",
    );
}

/// TN control — the same text **unbraced** really is a substitution, so
/// the command still abstains.
#[test]
fn handle_namespace_path_still_skips_an_unbraced_dollar_word() {
    let mut a = Analyser::new();
    a.handle_namespace_path_command(
        &["path".to_string(), "$entries".to_string()],
        &[esc_tok(span(0, 4)), Token::new(TokenType::Var, span(5, 13))],
        &[],
    );
    assert_eq!(a.namespace_paths.len(), 0);
}

/// The query form (no list) and a dynamic list (`$var` / `[cmd]`)
/// record nothing — the conservative empty path stands.
#[test]
fn handle_namespace_path_skips_query_and_dynamic_forms() {
    let mut a = Analyser::new();
    a.handle_namespace_path_command(&["path".to_string()], &[], &[]);
    a.handle_namespace_path_command(&["path".to_string(), "$entries".to_string()], &[], &[]);
    a.handle_namespace_path_command(
        &["path".to_string(), "[current_path]".to_string()],
        &[],
        &[],
    );
    assert_eq!(a.namespace_paths.len(), 0);
}

/// A declaration inside a namespace scope keys to that namespace's
/// accumulated name, so settlement applies it to the right call sites.
#[test]
fn handle_namespace_path_keys_to_declaring_namespace() {
    let mut a = Analyser::new();
    a.result
        .global_scope
        .children
        .push(crate::analyser::types::Scope::new(
            crate::analyser::types::ScopeKind::Namespace,
            "outer",
        ));
    a.handle_namespace_path_command(&["path".to_string(), "::helpers".to_string()], &[], &[0]);
    assert_eq!(
        a.namespace_paths.get("::outer").map(Vec::as_slice),
        Some(&["::helpers".to_string()][..]),
    );
}
