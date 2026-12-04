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

//! Moved from `tcl-compiler/src/subst_nocommands.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;

/// `subst -nocommands {template}` rendered through its plan.
fn subst_nocommands(template: &str, const_map: &HashMap<String, String>) -> Option<String> {
    let registry = tcl_registry::CommandRegistry::build_default();
    let plan = tcl_binding::command_binding::source_word_plans::literal_template_plan(
        registry.facts(),
        "subst",
        &["-nocommands", template],
        |index| tcl_binding::command_binding::source_word_plans::SourceWord::of(None, index == 1),
    )?;
    tcl_compiler::subst_nocommands::subst_nocommands(template, &plan, const_map)
}

fn map_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

#[test]
fn array_ref_refused() {
    crate::install_surfaces();
    let m = map_of(&[("a", "x")]);
    assert!(subst_nocommands("$a(idx)", &m).is_none());
}

#[test]
fn backslash_before_multibyte_char() {
    crate::install_surfaces();
    // `\é` must not split the 2-byte `é` and panic; the
    // backslash is dropped and the following char is emitted verbatim.
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands(r"\é", &m).as_deref(), Some("é"));
    assert_eq!(subst_nocommands(r"a\€b", &m).as_deref(), Some("a€b"));
    assert_eq!(subst_nocommands(r"\🎉", &m).as_deref(), Some("🎉"));
}

#[test]
fn backslash_n_decoded() {
    crate::install_surfaces();
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands(r"\n", &m).as_deref(), Some("\n"));
}

#[test]
fn backslash_x_hex() {
    crate::install_surfaces();
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands(r"\x41", &m).as_deref(), Some("A"));
}

#[test]
fn backslash_x_hex_capped_at_two_digits() {
    crate::install_surfaces();
    // Tcl 9 caps `\x` at two hex digits (TclParseBackslash): the rest of
    // the digit run is literal text.
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands(r"\x41BC", &m).as_deref(), Some("ABC"));
}

#[test]
fn braced_var_substitution() {
    crate::install_surfaces();
    let m = map_of(&[("name", "world")]);
    assert_eq!(
        subst_nocommands("hello ${name}", &m).as_deref(),
        Some("hello world")
    );
}

#[test]
fn brackets_kept_literal() {
    crate::install_surfaces();
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(
        subst_nocommands("[cmd arg]", &m).as_deref(),
        Some("[cmd arg]")
    );
}

#[test]
fn dollar_dollar_keeps_first_literal() {
    crate::install_surfaces();
    // ``$$`` — first ``$`` followed by ``$`` (not a name char).
    // The first ``$`` stays literal, then the second ``$`` is
    // also followed by end-of-string, so it stays literal too.
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands("$$", &m).as_deref(), Some("$$"));
}

#[test]
fn empty_braced_var_refused() {
    crate::install_surfaces();
    let m: HashMap<String, String> = HashMap::new();
    assert!(subst_nocommands("${}", &m).is_none());
}

#[test]
fn empty_template() {
    crate::install_surfaces();
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands("", &m).as_deref(), Some(""));
}

#[test]
fn missing_var_inside_brackets_refused() {
    crate::install_surfaces();
    // A variable miss anywhere (even inside brackets) refuses the whole
    // evaluation so the caller keeps the runtime dispatch path.
    let m: HashMap<String, String> = HashMap::new();
    assert!(subst_nocommands("[cmd $missing]", &m).is_none());
}

#[test]
fn missing_var_returns_none() {
    crate::install_surfaces();
    let m: HashMap<String, String> = HashMap::new();
    assert!(subst_nocommands("$missing", &m).is_none());
}

#[test]
fn mixed_var_and_brackets() {
    crate::install_surfaces();
    let m = map_of(&[("name", "foo")]);
    assert_eq!(
        subst_nocommands("$name [list a b]", &m).as_deref(),
        Some("foo [list a b]")
    );
}

#[test]
fn namespace_qualified_refused() {
    crate::install_surfaces();
    let m = map_of(&[("a", "x")]);
    assert!(subst_nocommands("$a::b", &m).is_none());
    assert!(subst_nocommands("$::name", &m).is_none());
}

#[test]
fn only_raw_lf_is_a_backslash_newline_continuation() {
    crate::install_surfaces();
    // TclParseBackslash recognises raw LF here. A channel may translate
    // CRLF before this parser seam, but raw CR and CRLF remain data.
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(subst_nocommands("a\\\n   b", &m).as_deref(), Some("a b"));
    assert_eq!(
        subst_nocommands("a\\\r\n\t b", &m).as_deref(),
        Some("a\r\n\t b")
    );
    assert_eq!(subst_nocommands("a\\\rb", &m).as_deref(), Some("a\rb"));
}

#[test]
fn simple_var_substitution() {
    crate::install_surfaces();
    let m = map_of(&[("name", "world")]);
    assert_eq!(
        subst_nocommands("hello $name", &m).as_deref(),
        Some("hello world")
    );
}

#[test]
fn unbalanced_bracket_is_literal() {
    crate::install_surfaces();
    // -nocommands disables command substitution, so `[` is an
    // ordinary character and an unclosed `[` is NOT an error
    // (matches tclsh: `subst -nocommands {[unbalanced}` → `[unbalanced`).
    let m: HashMap<String, String> = HashMap::new();
    assert_eq!(
        subst_nocommands("[unbalanced", &m).as_deref(),
        Some("[unbalanced")
    );
}

#[test]
fn vars_inside_brackets_are_substituted() {
    crate::install_surfaces();
    // `$field` inside `[...]` still substitutes under
    // -nocommands; only the command is not executed. `\$obj` decodes to
    // a literal `$obj`. Mirrors tclsh:
    //   subst -nocommands {[dict get \$obj $field]} → [dict get $obj email]
    let m = map_of(&[("field", "email")]);
    assert_eq!(
        subst_nocommands(r"[dict get \$obj $field]", &m).as_deref(),
        Some("[dict get $obj email]")
    );
}
