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

//! O100: constants substituted into call words, `$var` references and interpolated strings under the release's grammar.

use super::*;

// end-to-end tests

#[test]
fn constant_int_propagates_into_call_arg() {
    crate::install_surfaces();
    let opts = run_pass("set x 42\nputs $x");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O100 && o.replacement == "42"),
        "expected O100 propagating 42, got {opts:?}",
    );
}

#[test]
fn unsafe_string_constant_is_not_propagated() {
    crate::install_surfaces();
    // Tcl metacharacters in the value → must not inline as
    // a bare word.
    let opts = run_pass("set x \"$other\"\nputs $x");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O100),
        "unsafe string should not be propagated, got {opts:?}",
    );
}

#[test]
fn o100_multi_word_constant_renders_via_quoter() {
    crate::install_surfaces();
    // A constant containing whitespace or
    // metacharacters is re-rendered as a single self-contained word
    // via the canonical quoter instead of bailing.
    // `return` value position → `return {Hello World}`.
    let ret = run_pass("proc ::f {} { set msg {Hello World}\nreturn $msg }");
    assert!(
        ret.iter()
            .any(|o| o.code == DiagCode::O100 && o.replacement == "return {Hello World}"),
        "expected O100 `return {{Hello World}}`, got {ret:?}",
    );
    // Command-argument position → `puts {Hello World}`.
    let arg = run_pass("proc ::f {} { set msg {Hello World}\nputs $msg }");
    assert!(
        arg.iter()
            .any(|o| o.code == DiagCode::O100 && o.replacement == "{Hello World}"),
        "expected O100 `{{Hello World}}` arg, got {arg:?}",
    );
    // A `$`/`[`-bearing literal constant is brace-quoted (the value
    // is literal — braces suppress the would-be substitution).
    let meta = run_pass("proc ::f {} { set m {a$b}\nputs $m }");
    assert!(
        meta.iter()
            .any(|o| o.code == DiagCode::O100 && o.replacement == "{a$b}"),
        "expected O100 `{{a$b}}` arg, got {meta:?}",
    );
}

#[test]
fn non_const_lattice_skipped() {
    crate::install_surfaces();
    // Two different writes to x → ConstSet or Overdefined,
    // not a single Const.
    let opts = run_pass("set x 1\nif {$cond} { set x 2 }\nputs $x");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O100),
        "non-const lattice should be skipped, got {opts:?}",
    );
}

#[test]
fn braced_var_reference_also_propagated() {
    crate::install_surfaces();
    let opts = run_pass("set x 7\nputs ${x}");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O100 && o.replacement == "7"),
        "expected O100 for braced var ref, got {opts:?}",
    );
}

#[test]
fn string_interpolation_const_is_inlined() {
    crate::install_surfaces();
    // `set count 42` → Const(42) in SCCP → interpolation into
    // `"count is $count"` substitutes to `"count is 42"`.
    let opts = run_pass("set count 42\nputs \"count is $count\"");
    assert!(
        opts.iter()
            .any(|o| o.code == DiagCode::O100 && o.replacement.contains("42")),
        "expected O100 inlining count into interpolation, got {opts:?}",
    );
}

#[test]
fn string_interpolation_unknown_var_skipped() {
    crate::install_surfaces();
    // `$name` is not in the constants map → must not fire.
    let opts = run_pass("puts \"hello $name\"");
    assert!(
        opts.iter().all(|o| o.code != DiagCode::O100),
        "unknown var should not be inlined, got {opts:?}",
    );
}

#[test]
fn whole_word_cmd_sub_not_wrapped_as_string_interpolation() {
    crate::install_surfaces();
    // Regression: `puts [expr {$a + $b}]` is a free-standing command
    // substitution, not a `"…"` string. The interpolation path must not
    // wrap it in quotes / mis-span it (which produced the corrupt
    // `puts "[expr {3 + 4}]"]`). No O100 string-interpolation rewrite may
    // fire on a whole-word `[…]`.
    let opts = run_pass("set a 3\nset b 4\nputs [expr {$a + $b}]");
    assert!(
        opts.iter()
            .all(|o| o.replacement != "\"[expr {3 + 4}]\"" && !o.replacement.contains("\"]")),
        "whole-word cmd-sub must not be string-interpolated, got {opts:?}",
    );
}

#[test]
fn list_constant_not_inlined_into_string_cmd_sub() {
    crate::install_surfaces();
    // Regression: `[lsearch -exact $tokens uic]` must NOT become
    // `[lsearch -exact tran 1n 100n uic uic]` — that splits the list into
    // separate args and errors at runtime (`bad option "tran"`).
    let opts = run_pass("set tokens {tran 1n 100n uic}\nputs \"r: [lsearch -exact $tokens uic]\"");
    assert!(
        opts.iter()
            .all(|o| !o.replacement.contains("tran 1n 100n uic uic")),
        "list literal must not be word-split into the cmd-sub, got {opts:?}",
    );
}
