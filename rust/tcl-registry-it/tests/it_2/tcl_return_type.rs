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

use tcl_registry::types::TclType;

fn returns(command: &str, args: &[&str]) -> Option<TclType> {
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    registry
        .get_for_surface(
            command,
            registry.profile().and_then(|profile| {
                tcl_native_model::InvocationDialect::of_profile(profile).authoring_query()
            }),
        )
        .expect("command is registered")
        .return_type_for_call(args)
}

/// `regexp -inline` is not the int a bare
/// `regexp` returns, so iterating its result draws no shimmer warning.
/// It is not typed `List` either — `regexp -inline z a` is a *pure
/// string* on tclsh 9.0.4, only a match builds a list.
#[test]
fn regexp_inline_is_not_an_int_and_not_a_guaranteed_list() {
    super::install_surfaces();
    assert_eq!(returns("regexp", &["-all", "-inline", "{p}", "s"]), None);
    assert_eq!(returns("regexp", &["-inline", "{p}", "s"]), None);
    assert_eq!(returns("regexp", &["{p}", "s"]), Some(TclType::Int));
    assert_eq!(
        returns("regexp", &["-all", "{p}", "s"]),
        Some(TclType::Int),
        "-all without -inline is a match count"
    );
}

/// `-about` never matches at all, so its two-element
/// `{subexpressionCount propertyList}` is a guaranteed list.
#[test]
fn regexp_about_is_a_guaranteed_list() {
    super::install_surfaces();
    assert_eq!(returns("regexp", &["-about", "{p}"]), Some(TclType::List));
}

/// `--` ends switch parsing, so a following `-inline` is the pattern.
#[test]
fn a_switch_past_the_terminator_is_an_operand() {
    super::install_surfaces();
    assert_eq!(
        returns("regexp", &["--", "-inline", "s"]),
        Some(TclType::Int)
    );
}

/// `Tcl_RegexpObjCmd` reads its table with `TCL_EXACT`, so `-inl` is not
/// `-inline` — tclsh 8.6 and 9.0.4 both answer `bad option "-inl"`.
/// `Tcl_LsearchObjCmd` uses the abbreviating default, so `lsearch -al` is
/// `-all` and really is the untypeable form.
#[test]
fn an_abbreviation_resolves_exactly_where_tcl_resolves_one() {
    super::install_surfaces();
    assert_eq!(
        returns("regexp", &["-inl", "{p}", "s"]),
        Some(TclType::Int),
        "regexp matches switches exactly, so -inl is the pattern"
    );
    assert_eq!(
        returns("lsearch", &["-al", "l", "a"]),
        None,
        "lsearch resolves unique prefixes, so -al is -all"
    );
}

/// Tcl parses options *after* substitution, so a word arriving as `$mode`
/// can be `-inline` at run time (`set mode -inline; regexp $mode {.+} $x`
/// returns the matched text on tclsh 9.0.4). Typing that from the visible
/// switches would let `is_sanitiser` launder attacker-derived text.
#[test]
fn a_dynamic_word_where_a_switch_could_go_is_unknown() {
    super::install_surfaces();
    assert_eq!(returns("regexp", &["$mode", "{p}", "s"]), None);
    assert_eq!(returns("lsearch", &["$mode", "l", "a"]), None);
    assert_eq!(returns("regsub", &["$mode", "p", "s", "b"]), None);
    assert_eq!(
        returns("regexp", &["[getMode]", "{p}", "s"]),
        None,
        "a command substitution is just as unresolved"
    );
}

/// `--` settles it — which is exactly what W304 tells authors to write.
/// A literal in the same position never was a switch.
#[test]
fn a_terminator_or_a_literal_makes_the_switch_run_certain() {
    super::install_surfaces();
    assert_eq!(returns("regexp", &["--", "$pat", "$s"]), Some(TclType::Int));
    assert_eq!(returns("regexp", &["{p}", "$s"]), Some(TclType::Int));
    assert_eq!(
        returns("regexp", &["-nocase", "--", "$pat", "$s"]),
        Some(TclType::Int)
    );
}

/// A switch we did resolve stays authoritative — substitution can add
/// words but never remove them.
#[test]
fn a_resolved_switch_survives_a_later_dynamic_word() {
    super::install_surfaces();
    assert_eq!(returns("regexp", &["-inline", "$pat", "$s"]), None);
    assert_eq!(returns("regexp", &["-about", "$pat"]), Some(TclType::List));
}

/// `-all` builds a list only when it matches (`lsearch -all {a b} z` is a
/// pure string), and `-inline` yields an element whose intrep is the
/// caller's — neither is typeable. A bare `lsearch` really is an index.
#[test]
fn lsearch_all_and_inline_are_untypeable_but_a_bare_search_is_an_int() {
    super::install_surfaces();
    assert_eq!(returns("lsearch", &["l", "a"]), Some(TclType::Int));
    assert_eq!(returns("lsearch", &["-all", "l", "a"]), None);
    assert_eq!(returns("lsearch", &["-all", "-inline", "l", "a"]), None);
    assert_eq!(returns("lsearch", &["-inline", "l", "a"]), None);
}

/// `-subindices` is the one lsearch form that *is* guaranteed a list: its
/// no-match answer is `-1 0`, not a bare `-1`. `-inline` still dominates
/// it, since that yields the element.
#[test]
fn subindices_is_a_guaranteed_list_but_inline_still_dominates() {
    super::install_surfaces();
    assert_eq!(
        returns("lsearch", &["-index", "0", "-subindices", "l", "b"]),
        Some(TclType::List)
    );
    assert_eq!(
        returns("lsearch", &["-index", "0", "l", "b"]),
        Some(TclType::Int),
        "-index alone is a single index"
    );
    assert_eq!(
        returns(
            "lsearch",
            &["-inline", "-index", "0", "-subindices", "l", "b"]
        ),
        None
    );
}

/// `Tcl_LsearchObjCmd` scans `i < objc - 2`, so the list and pattern
/// operands are never option candidates however they are spelled:
/// `lsearch -all foo` searches the one-element list `-all` for `foo` and
/// returns -1 on tclsh 9.0.4.
#[test]
fn a_reserved_operand_spelled_like_a_switch_is_not_one() {
    super::install_surfaces();
    assert_eq!(returns("lsearch", &["-all", "foo"]), Some(TclType::Int));
    assert_eq!(
        returns("lsearch", &["-inline", "-exact"]),
        Some(TclType::Int)
    );
}

/// A switch's value word is consumed by it, so it is neither read as a
/// switch nor counted as a positional.
#[test]
fn a_switch_value_word_does_not_shift_the_result() {
    super::install_surfaces();
    assert_eq!(
        returns("lsearch", &["-start", "2", "l", "c"]),
        Some(TclType::Int)
    );
}

/// tclsh 9.0.4: `regsub -all {8} "tcl 8.6" 9` is `tcl 9.6`; the same call
/// with a `varName` is `1`. Both forms are guaranteed.
#[test]
fn regsub_returns_a_string_until_a_varname_makes_it_a_count() {
    super::install_surfaces();
    assert_eq!(
        returns("regsub", &["-all", "a", "s", "b"]),
        Some(TclType::String)
    );
    assert_eq!(returns("regsub", &["a", "s", "b"]), Some(TclType::String));
    assert_eq!(
        returns("regsub", &["-all", "a", "s", "b", "out"]),
        Some(TclType::Int)
    );
}

/// The variable-writing `scan` really is a conversion count; the inline
/// form is a list only once something converts (`scan "" {%d %d}` is a
/// pure string).
#[test]
fn scan_counts_conversions_but_its_inline_form_is_untypeable() {
    super::install_surfaces();
    assert_eq!(returns("scan", &["s", "{%d %d}"]), None);
    assert_eq!(
        returns("scan", &["s", "{%d %d}", "a", "b"]),
        Some(TclType::Int)
    );
}

/// Bare `pid` is this process's id; the `fileId` form is a list only for a
/// real pipeline, and a pure string otherwise.
#[test]
fn pid_is_an_int_alone_and_untypeable_for_a_channel() {
    super::install_surfaces();
    assert_eq!(returns("pid", &[]), Some(TclType::Int));
    assert_eq!(returns("pid", &["chan"]), None);
}

/// A command with no hook still answers from its static `return_type`.
#[test]
fn a_hookless_command_keeps_its_static_return_type() {
    super::install_surfaces();
    assert_eq!(returns("llength", &["l"]), Some(TclType::Int));
    assert_eq!(returns("list", &["a", "b"]), Some(TclType::List));
}
