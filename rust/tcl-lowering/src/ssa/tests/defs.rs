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

//! `defs_of`: assignments, calls, dynamic targets and the barrier forms the registry describes.

use super::*;

// defs_of tests

#[test]
fn defs_of_assign_const() {
    let stmt = Statement::AssignConst {
        span: Span::new(0, 10),
        name: "x".into(),
        name_braced: false,
        value: "1".into(),
        value_span: None,
    };
    assert_eq!(defs_of(&stmt), vec!["x"]);
}

#[test]
fn defs_of_dynamic_target_name_has_no_static_def() {
    // `set $p 1` / `set ${p} 1` write the variable *named by* `$p`, not
    // `p` itself — an opaque place, so there is no static def.
    for name in ["$p", "${p}", "a$b", "[gen]"] {
        let stmt = Statement::AssignValue {
            span: Span::new(0, 10),
            name: name.into(),
            name_braced: false,
            value: "1".into(),
            value_needs_backsubst: false,
            tokens: None,
        };
        assert_eq!(
            defs_of(&stmt).len(),
            0,
            "dynamic target {name:?} must not be a static def"
        );
    }
    // A constant-keyed array element defs its own per-element variable
    // (the rename walk adds the base def alongside); a dynamic key
    // stays on the base.
    let arr = Statement::AssignValue {
        span: Span::new(0, 10),
        name: "arr(idx)".into(),
        name_braced: false,
        value: "1".into(),
        value_needs_backsubst: false,
        tokens: None,
    };
    assert_eq!(defs_of(&arr), vec!["arr(idx)"]);
    let dyn_key = Statement::AssignValue {
        span: Span::new(0, 10),
        name: "arr($i)".into(),
        name_braced: false,
        value: "1".into(),
        value_needs_backsubst: false,
        tokens: None,
    };
    assert_eq!(defs_of(&dyn_key), vec!["arr"]);
    // Braces suppress substitution: the key is the literal text `$i`.
    let braced = Statement::AssignValue {
        span: Span::new(0, 10),
        name: "arr($i)".into(),
        name_braced: true,
        value: "1".into(),
        value_needs_backsubst: false,
        tokens: None,
    };
    assert_eq!(defs_of(&braced), vec!["arr($i)"]);
}

#[test]
fn is_dynamic_write_target_classifies_names() {
    assert!(is_dynamic_write_target("$p", false));
    assert!(is_dynamic_write_target("${p}", false));
    assert!(is_dynamic_write_target("a$b", false));
    assert!(is_dynamic_write_target("[gen]", false));
    assert!(!is_dynamic_write_target("p", false));
    assert!(!is_dynamic_write_target("arr(idx)", false));
    assert!(!is_dynamic_write_target("ns::var", false));
}

#[test]
fn brace_quoted_write_target_is_not_dynamic() {
    // `set {$n} 1` names the literal variable `$n`; the braces suppress
    // every substitution, so nothing about the target is computed.
    // tclsh 9.0.4 / 8.6.14 (identical):
    //   set {$n} v; info exists {$n} → 1 ; info exists n → 0
    assert!(!is_dynamic_write_target("$n", true));
    assert!(!is_dynamic_write_target("${n}", true));
    assert!(!is_dynamic_write_target("[gen]", true));
    assert!(!is_dynamic_write_target("$a(k)", true));
    // TN control: the same spellings *unbraced* are still dynamic.
    assert!(is_dynamic_write_target("$n", false));
    assert!(is_dynamic_write_target("[gen]", false));
}

#[test]
fn defs_of_incr() {
    let stmt = Statement::Incr {
        span: Span::new(0, 10),
        name: "i".into(),
        name_braced: false,
        amount: None,
        amount_braced: false,
        safe_on_uninit: false,
    };
    assert_eq!(defs_of(&stmt), vec!["i"]);
}

#[test]
fn defs_of_call_with_defs() {
    let stmt = Statement::Call {
        span: Span::new(0, 20),
        command: "lappend".into(),
        canonical_command: None,
        args: vec!["list".into(), "item".into()],
        defs: vec!["list".into()],
        reads: vec![],
        reads_own_defs: true,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    };
    assert_eq!(defs_of(&stmt), vec!["list"]);
}

#[test]
fn defs_of_call_no_defs() {
    let stmt = Statement::Call {
        span: Span::new(0, 10),
        command: "puts".into(),
        canonical_command: None,
        args: vec!["hello".into()],
        defs: vec![],
        reads: vec![],
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    };
    assert_eq!(defs_of(&stmt), [] as [std::string::String; 0]);
}

#[test]
fn defs_of_return() {
    let stmt = Statement::Return {
        tokens: None,
        span: Span::new(0, 10),
        value: Some("1".into()),
        value_word: None,
        expr: None,
        expr_base: None,
        command_binding: None,
        braced: false,
    };
    assert_eq!(defs_of(&stmt), [] as [std::string::String; 0]);
}

#[test]
fn defs_of_barrier_trace() {
    let stmt = Statement::Barrier {
        span: Span::new(0, 30),
        reason: "trace".into(),
        command: "trace".into(),
        canonical_command: None,
        args: vec!["add".into(), "variable".into(), "$x".into()],
        tokens: None,
    };
    assert_eq!(defs_of(&stmt), vec!["x"]);
}

#[test]
fn defs_of_barrier_dict_for() {
    let stmt = Statement::Barrier {
        span: Span::new(0, 30),
        reason: "dict for".into(),
        command: "dict::for".into(),
        canonical_command: None,
        args: vec!["k v".into(), "$d".into()],
        tokens: None,
    };
    assert_eq!(defs_of(&stmt), vec!["k", "v"]);
}
