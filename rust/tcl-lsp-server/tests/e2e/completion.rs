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

//! Completion, end-to-end against the packaged server. The text-edit assertions
//! matter on the live surface, since an editor applies `textEdit` verbatim.

use crate::common::helpers::*;
use crate::common::{Lsp, unique_uri};

use serde_json::Value;

/// The completion labels at a position.
fn labels(lsp: &mut Lsp, uri: &str, line: u32, ch: u32) -> Vec<String> {
    completion_labels(&lsp.completion(uri, line, ch))
}

/// Completion items keyed by label at a position.
fn by_label(
    lsp: &mut Lsp,
    uri: &str,
    line: u32,
    ch: u32,
) -> std::collections::BTreeMap<String, Value> {
    let mut out = std::collections::BTreeMap::new();
    for item in completion_items(&lsp.completion(uri, line, ch)) {
        let label = item
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        out.insert(label, item);
    }
    out
}

/// The `documentation` text of a completion item (string or `MarkupContent`).
fn doc_text(item: &Value) -> String {
    match item.get("documentation") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(o)) => o
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}

#[test]
fn empty_line_returns_commands() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "");
    let ls: std::collections::BTreeSet<String> = labels(&mut lsp, &uri, 0, 0).into_iter().collect();
    for expected in ["set", "proc", "puts"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
}

#[test]
fn partial_command() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "pu");
    let ls = labels(&mut lsp, &uri, 0, 2);
    assert!(ls.contains(&"puts".to_owned()));
    assert!(!ls.contains(&"set".to_owned()));
}

#[test]
fn no_math_operators() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "");
    let ls = labels(&mut lsp, &uri, 0, 0);
    assert!(!ls.contains(&"+".to_owned()));
    assert!(!ls.contains(&"-".to_owned()));
}

#[test]
fn user_proc_in_completions() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc myHelper {x} { return $x }\nmy");
    assert!(labels(&mut lsp, &uri, 1, 2).contains(&"myHelper".to_owned()));
}

#[test]
fn builtin_command_has_documentation() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "se");
    let item = by_label(&mut lsp, &uri, 0, 2)["set"].clone();
    let dt = doc_text(&item).to_lowercase();
    assert!(
        dt.contains("variable") || dt.contains("value"),
        "doc: {dt:?}"
    );
}

#[test]
fn dollar_triggers_vars() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs $");
    assert!(labels(&mut lsp, &uri, 1, 6).contains(&"$greeting".to_owned()));
}

#[test]
fn partial_var_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nset goodbye bye\nputs $gre");
    let ls = labels(&mut lsp, &uri, 2, 9);
    assert!(ls.contains(&"$greeting".to_owned()));
    assert!(!ls.contains(&"$goodbye".to_owned()));
}

#[test]
fn var_in_proc_scope() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc foo {x} {\n    set local 1\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 2, 10);
    assert!(ls.contains(&"$x".to_owned()));
    assert!(ls.contains(&"$local".to_owned()));
}

#[test]
fn namespace_var_completion() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval myns {\n    variable nsVar 1\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    assert!(labels(&mut lsp, &uri, 2, 10).contains(&"$nsVar".to_owned()));
}

#[test]
fn dollar_text_edit_replaces_dollar_sign() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set testvar Test\nputs $");
    let edit = by_label(&mut lsp, &uri, 1, 6)["$testvar"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 6);
    assert_eq!(edit["newText"], "$testvar");
}

#[test]
fn dollar_text_edit_replaces_partial_var_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs $gre");
    let edit = by_label(&mut lsp, &uri, 1, 9)["$greeting"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 9);
    assert_eq!(edit["newText"], "$greeting");
}

#[test]
fn dollar_text_edit_brace_form() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs ${gre");
    let edit = by_label(&mut lsp, &uri, 1, 10)["$greeting"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 10);
    assert_eq!(edit["newText"], "${greeting}");
}

#[test]
fn dollar_text_edit_brace_form_consumes_existing_close() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs ${gre}");
    let edit = by_label(&mut lsp, &uri, 1, 10)["$greeting"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 11);
    assert_eq!(edit["newText"], "${greeting}");
}

#[test]
fn dollar_text_edit_brace_form_empty_with_close() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs ${}");
    let edit = by_label(&mut lsp, &uri, 1, 7)["$greeting"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 8);
    assert_eq!(edit["newText"], "${greeting}");
}

#[test]
fn dollar_text_edit_midword_replaces_full_token() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs $greeting");
    let edit = by_label(&mut lsp, &uri, 1, 9)["$greeting"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 14);
    assert_eq!(edit["newText"], "$greeting");
}

#[test]
fn dollar_text_edit_midword_brace_form_replaces_full_token() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs ${greeting}");
    let edit = by_label(&mut lsp, &uri, 1, 10)["$greeting"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 16);
    assert_eq!(edit["newText"], "${greeting}");
}

#[test]
fn dollar_completion_omits_unsubstitutable_brace_names() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set a_\\}_closebrace 1\nputs $");
    for label in labels(&mut lsp, &uri, 1, 6) {
        assert!(!label.contains('}'), "label had brace: {label:?}");
    }
}

#[test]
fn dollar_text_edit_brace_midword_with_hyphenated_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set \"foo-bar\" 1\nputs ${foo-bar}");
    let by = by_label(&mut lsp, &uri, 1, 10);
    assert!(by.contains_key("$foo-bar"));
    let edit = by["$foo-bar"]["textEdit"].clone();
    assert_eq!(edit["range"]["start"]["character"], 5);
    assert_eq!(edit["range"]["end"]["character"], 15);
    assert_eq!(edit["newText"], "${foo-bar}");
}

#[test]
fn dollar_auto_braces_var_name_with_hyphen() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set \"foo-bar\" 1\nputs $");
    let by = by_label(&mut lsp, &uri, 1, 6);
    assert!(by.contains_key("$foo-bar"));
    assert_eq!(by["$foo-bar"]["textEdit"]["newText"], "${foo-bar}");
}

#[test]
fn dollar_cross_namespace_offers_qualified_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "namespace eval ::other {\n    variable baz 3\n}\nnamespace eval ::myns {\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    let by = by_label(&mut lsp, &uri, 4, 10);
    assert!(by.contains_key("$::other::baz"));
    assert_eq!(by["$::other::baz"]["textEdit"]["newText"], "$::other::baz");
}

#[test]
fn dollar_same_namespace_uses_bare_minimal_form() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::myns {\n    variable foo 1\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 2, 10);
    assert!(ls.contains(&"$foo".to_owned()));
    assert!(!ls.contains(&"$::myns::foo".to_owned()));
}

#[test]
fn dollar_partial_filters_cross_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::other {\n    variable baz 3\n}\nnamespace eval ::myns {\n    variable foo 1\n    puts $::ot\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 5, 14);
    assert!(ls.contains(&"$::other::baz".to_owned()));
    assert!(!ls.contains(&"$foo".to_owned()));
}

#[test]
fn dollar_completion_offers_dict_for_loop_vars() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    dict for {k v} {a 1 b 2} {\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 2, 14);
    assert!(ls.contains(&"$k".to_owned()));
    assert!(ls.contains(&"$v".to_owned()));
}

#[test]
fn dollar_completion_offers_dict_with_keys_from_const_literal() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "proc p {} {\n    set d {name alice age 30}\n    dict with d {\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 3, 14);
    assert!(ls.contains(&"$name".to_owned()));
    assert!(ls.contains(&"$age".to_owned()));
}

#[test]
fn dollar_completion_tolerates_cursor_past_eol() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set greeting hello\nputs $");
    assert!(labels(&mut lsp, &uri, 1, 100).contains(&"$greeting".to_owned()));
}

#[test]
fn array_element_completion_offers_known_indices() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set arr(name) hello\n    set arr(age) 42\n    puts $arr(\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 3, 14);
    assert!(ls.contains(&"$arr(name)".to_owned()));
    assert!(ls.contains(&"$arr(age)".to_owned()));
}

#[test]
fn array_element_completion_filters_by_partial() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set arr(name) hello\n    set arr(age) 42\n    puts $arr(na\n}\n";
    lsp.open_ready(&uri, src);
    let mut ls = labels(&mut lsp, &uri, 3, 16);
    ls.sort();
    assert_eq!(ls, vec!["$arr(name)".to_owned()]);
}

#[test]
fn array_element_completion_consumes_existing_close_paren() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set arr(name) hello\n    puts $arr()\n}\n";
    lsp.open_ready(&uri, src);
    let edit = by_label(&mut lsp, &uri, 2, 14)["$arr(name)"]["textEdit"].clone();
    assert_eq!(edit["range"]["end"]["character"], 15);
    assert_eq!(edit["newText"], "$arr(name)");
}

#[test]
fn string_subcommands() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "string ");
    let ls: std::collections::BTreeSet<String> = labels(&mut lsp, &uri, 0, 7).into_iter().collect();
    for expected in ["length", "match", "tolower"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
}

#[test]
fn partial_subcommand() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "string to");
    let ls: std::collections::BTreeSet<String> = labels(&mut lsp, &uri, 0, 9).into_iter().collect();
    for expected in ["tolower", "toupper", "totitle"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
    assert!(!ls.contains("length"));
}

#[test]
fn history_bare_subcommands() {
    // `history` is a `WithSubcommands` registry command like `string`, but a
    // bare call is itself valid Tcl (defaults to `history info`); completion
    // at the bare position must still offer its subcommand list.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "history ");
    let ls: std::collections::BTreeSet<String> = labels(&mut lsp, &uri, 0, 8).into_iter().collect();
    for expected in ["add", "clear", "info", "keep"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
}

#[test]
fn namespace_subcommands() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "namespace ");
    let ls: std::collections::BTreeSet<String> =
        labels(&mut lsp, &uri, 0, 10).into_iter().collect();
    for expected in ["eval", "export"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
}

#[test]
fn regexp_switches() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "regexp -");
    let ls: std::collections::BTreeSet<String> = labels(&mut lsp, &uri, 0, 8).into_iter().collect();
    for expected in ["-nocase", "-all"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
}

#[test]
fn partial_switch() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "lsort -no");
    assert!(labels(&mut lsp, &uri, 0, 9).contains(&"-nocase".to_owned()));
}

#[test]
fn socket_switches() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "socket -");
    let ls: std::collections::BTreeSet<String> = labels(&mut lsp, &uri, 0, 8).into_iter().collect();
    for expected in ["-server", "-myaddr"] {
        assert!(ls.contains(expected), "missing {expected:?} in {ls:?}");
    }
}

#[test]
fn switch_completion_ignores_semicolon_in_quoted_arg() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "socket \"a;b\" -";
    lsp.open_ready(&uri, source);
    assert!(
        labels(&mut lsp, &uri, 0, u32::try_from(source.len()).unwrap())
            .contains(&"-server".to_owned())
    );
}

#[test]
fn switch_text_edit_replaces_partial_dash_prefix() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "lsort -no";
    lsp.open_ready(&uri, source);
    let edit =
        by_label(&mut lsp, &uri, 0, u32::try_from(source.len()).unwrap())["-nocase"]["textEdit"]
            .clone();
    assert_eq!(edit["range"]["start"]["character"], 6);
    assert_eq!(edit["range"]["end"]["character"], 9);
    assert_eq!(edit["newText"], "-nocase");
}

#[test]
fn switch_text_edit_bare_dash() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "regexp -";
    lsp.open_ready(&uri, source);
    let edit =
        by_label(&mut lsp, &uri, 0, u32::try_from(source.len()).unwrap())["-nocase"]["textEdit"]
            .clone();
    assert_eq!(edit["range"]["start"]["character"], 7);
    assert_eq!(edit["range"]["end"]["character"], 8);
    assert_eq!(edit["newText"], "-nocase");
}

#[test]
fn switch_has_documentation() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "socket -");
    let item = by_label(&mut lsp, &uri, 0, 8)["-server"].clone();
    let ds = doc_text(&item);
    assert!(!ds.is_empty(), "doc empty");
}

#[test]
fn switch_text_edit_with_single_char_partial() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "regexp -n";
    lsp.open_ready(&uri, source);
    let edit =
        by_label(&mut lsp, &uri, 0, u32::try_from(source.len()).unwrap())["-nocase"]["textEdit"]
            .clone();
    assert_eq!(edit["range"]["start"]["character"], 7);
    assert_eq!(edit["range"]["end"]["character"], 9);
    assert_eq!(edit["newText"], "-nocase");
}

#[test]
fn switch_text_edit_with_longer_partial() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let source = "lsort -noc";
    lsp.open_ready(&uri, source);
    let edit =
        by_label(&mut lsp, &uri, 0, u32::try_from(source.len()).unwrap())["-nocase"]["textEdit"]
            .clone();
    assert_eq!(edit["range"]["start"]["character"], 6);
    assert_eq!(edit["range"]["end"]["character"], 10);
    assert_eq!(edit["newText"], "-nocase");
}

#[test]
fn dollar_global_var_from_namespace_offers_qualified() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set ::globalvar 9\nnamespace eval ::myns {\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    assert!(labels(&mut lsp, &uri, 2, 10).contains(&"$::globalvar".to_owned()));
}

#[test]
fn dollar_completion_offers_global_local_alias() {
    for decl in ["global myglobal", "global ::myglobal"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let src = format!("set ::myglobal 9\nproc p {{}} {{\n    {decl}\n    puts $\n}}\n");
        lsp.open_ready(&uri, &src);
        let ls: std::collections::BTreeSet<String> =
            labels(&mut lsp, &uri, 3, 10).into_iter().collect();
        assert!(ls.contains("$myglobal"), "decl={decl:?} labels={ls:?}");
        assert!(ls.contains("$::myglobal"), "decl={decl:?} labels={ls:?}");
    }
}

#[test]
fn dollar_completion_offers_upvar_alias() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc inner {var} {\n    upvar 1 $var alias\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    assert!(labels(&mut lsp, &uri, 2, 10).contains(&"$alias".to_owned()));
}

#[test]
fn dollar_completion_offers_namespace_upvar_alias() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::ns { variable foo 1 }\nproc p {} {\n    namespace upvar ::ns foo localfoo\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    assert!(labels(&mut lsp, &uri, 3, 10).contains(&"$localfoo".to_owned()));
}

#[test]
fn dollar_completion_offers_try_on_error_bindings() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    try {\n        error boom\n    } on error {try_msg try_opts} {\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 4, 18);
    assert!(ls.contains(&"$try_msg".to_owned()));
    assert!(ls.contains(&"$try_opts".to_owned()));
}

#[test]
fn dollar_completion_offers_dict_update_aliases() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set d {a 1 b 2}\n    dict update d a varA b varB {\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 3, 14);
    assert!(ls.contains(&"$varA".to_owned()));
    assert!(ls.contains(&"$varB".to_owned()));
}

#[test]
fn dollar_completion_uplevel_zero_uses_global_scope() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set ::globalvar 9\nproc p {} {\n    set local_var 1\n    uplevel #0 {\n        set inside_var 99\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 5, 18);
    assert!(ls.contains(&"$::globalvar".to_owned()));
    assert!(ls.contains(&"$inside_var".to_owned()));
    assert!(!ls.contains(&"$local_var".to_owned()));
}

#[test]
fn dollar_completion_uplevel_one_abstains_from_proc_scope() {
    // A non-`#0` `uplevel` body runs in the *caller's* frame (statically
    // unknown), where the enclosing proc's locals are not accessible.  Unlike
    // `uplevel #0` (which resolves to the global frame), completion must
    // abstain on the proc's locals here — offering `$local_var` would suggest a
    // variable that is not in scope at runtime — while still offering the
    // body's own declarations.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set local_var 1\n    uplevel 1 {\n        set body_var 5\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 4, 14);
    assert!(
        !ls.contains(&"$local_var".to_owned()),
        "proc-local must not be offered inside an `uplevel 1` body: {ls:?}"
    );
    assert!(
        ls.contains(&"$body_var".to_owned()),
        "the uplevel body's own variable should be offered: {ls:?}"
    );
}

#[test]
fn array_element_completion_picks_up_read_only_indices() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {} {\n    set arr(name) hello\n    puts $arr(role)\n    puts $arr(\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 3, 14);
    assert!(ls.contains(&"$arr(name)".to_owned()));
    assert!(ls.contains(&"$arr(role)".to_owned()));
}

// The fuzzy fallback only runs when the prefix filter yields nothing, so
// every test here pairs a typo case with the byte-identity guarantee that
// prefix responses never change (see `string_to_prefix_list_is_unchanged`).

/// A typo'd command fragment falls back to fuzzy matching: the item keeps the
/// typed fragment as `filterText` (so client-side subsequence filters don't
/// hide it) and carries a rank-encoding `sortText`.
#[test]
fn fuzzy_command_fallback_offers_lsearch() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "lsaerch");
    let items = by_label(&mut lsp, &uri, 0, 7);
    let item = items.get("lsearch").expect("lsearch offered for lsaerch");
    assert_eq!(
        item.get("filterText").and_then(Value::as_str),
        Some("lsaerch")
    );
    assert_eq!(
        item.get("sortText").and_then(Value::as_str),
        Some("F00_lsearch")
    );
}

/// One-character fragments never fall back to fuzzy matching.
#[test]
fn fuzzy_fallback_skips_one_char_fragment() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "q");
    assert!(labels(&mut lsp, &uri, 0, 1).is_empty());
}

/// A typo'd switch word offers the real switch with a replace edit covering
/// the typed fragment.
#[test]
fn fuzzy_switch_fallback_offers_nocase() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "lsort -ncoase");
    let items = by_label(&mut lsp, &uri, 0, 13);
    let item = items.get("-nocase").expect("-nocase offered for -ncoase");
    assert_eq!(
        item.get("filterText").and_then(Value::as_str),
        Some("-ncoase")
    );
    let edit = item.get("textEdit").expect("replace edit present");
    let range = edit.get("range").expect("range");
    assert_eq!(range["start"]["character"].as_u64(), Some(6));
    assert_eq!(range["end"]["character"].as_u64(), Some(13));
    assert_eq!(edit.get("newText").and_then(Value::as_str), Some("-nocase"));
}

/// A typo'd subcommand offers exactly the intended subcommand.
#[test]
fn fuzzy_subcommand_fallback_offers_length() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "string lenght");
    let items = by_label(&mut lsp, &uri, 0, 13);
    assert_eq!(items.len(), 1, "exactly one item; got {:?}", items.keys());
    let item = items.get("length").expect("length offered for lenght");
    assert_eq!(
        item.get("filterText").and_then(Value::as_str),
        Some("lenght")
    );
}

/// Byte-identity guard: a prefix that matches today keeps its exact response —
/// no fuzzy padding, no filterText decoration.
#[test]
fn string_to_prefix_list_is_unchanged() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "string to");
    let items = by_label(&mut lsp, &uri, 0, 9);
    assert_eq!(
        items.keys().cloned().collect::<Vec<_>>(),
        vec!["tolower", "totitle", "toupper"],
        "prefix response must be exactly the to* subcommands"
    );
    for (label, item) in &items {
        assert!(
            item.get("filterText").is_none(),
            "{label}: prefix items must not carry filterText"
        );
    }
}

/// A typo'd variable fragment offers the real variable, replacing the whole
/// `$…` token.
#[test]
fn fuzzy_variable_fallback_offers_banana() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set banana 2\nputs $bnaana");
    let items = by_label(&mut lsp, &uri, 1, 12);
    let item = items.get("$banana").expect("$banana offered for $bnaana");
    assert_eq!(
        item.get("filterText").and_then(Value::as_str),
        Some("$bnaana")
    );
    let edit = item.get("textEdit").expect("replace edit present");
    assert_eq!(edit["range"]["start"]["character"].as_u64(), Some(5));
    assert_eq!(edit["range"]["end"]["character"].as_u64(), Some(12));
    assert_eq!(edit.get("newText").and_then(Value::as_str), Some("$banana"));
}

/// A typo'd method word on a known instance offers the method via the
/// response-level fallback…
#[test]
fn fuzzy_method_fallback_offers_bark() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "oo::class create Dog {\n    method bark {} { return woof }\n}\nset d [Dog new]\n$d brk";
    lsp.open_ready(&uri, src);
    let items = by_label(&mut lsp, &uri, 4, 6);
    assert!(
        items.contains_key("bark"),
        "bark offered for brk; got {:?}",
        items.keys()
    );
}

/// …but never hijacks a fragment that already prefix-matches something in the
/// assembled response: `xy` still reaches the proc `xyz` fall-through, with no
/// fuzzy method items and no filterText decoration.
#[test]
fn fuzzy_method_fallback_does_not_hijack_prefix_match() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc xyz {} { return 1 }\noo::class create Dog {\n    method bark {} { return woof }\n}\nset d [Dog new]\n$d xy";
    lsp.open_ready(&uri, src);
    let items = by_label(&mut lsp, &uri, 5, 5);
    assert!(
        items.contains_key("xyz"),
        "prefix fall-through must survive; got {:?}",
        items.keys()
    );
    assert!(!items.contains_key("bark"), "no fuzzy method items");
    for (label, item) in &items {
        assert!(
            item.get("filterText").is_none(),
            "{label}: prefix items must not carry filterText"
        );
    }
}

// -- Dialect-profile availability in completion
// (dialect-profile-model.md): the composed vendor masks, the iRules
// exclusions, and the §5.1 subcommand gap — end-to-end over JSON-RPC.

#[test]
fn iapps_completion_gates_the_85_core_end_to_end() {
    // iApps ride the `f5-tcl` trunk — a fork of Tcl at 8.4.6 (measured,
    // bigip-irule-parser-measurements.md §4a: `dict` fails in
    // `IAppImplementation`) — so 8.5 core must NOT complete, while the
    // 8.4 core does.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("iapp");
    lsp.open_document_lang(&uri, "dic\n", "tcl-iapp", 1);
    let got = labels(&mut lsp, &uri, 0, 3);
    assert!(
        !got.iter().any(|l| l == "dict"),
        "dict (8.5 core) must not complete in an iApp buffer: {got:?}"
    );
    let uri2 = unique_uri("iapp");
    lsp.open_document_lang(&uri2, "lappen\n", "tcl-iapp", 1);
    let got = labels(&mut lsp, &uri2, 0, 6);
    assert!(
        got.iter().any(|l| l == "lappend"),
        "lappend (8.4 core) must complete in an iApp buffer: {got:?}"
    );
}

#[test]
fn irules_completion_never_offers_banned_commands_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("irule");
    lsp.open_document_lang(&uri, "when HTTP_REQUEST {\n  exe\n}\n", "tcl-irule", 1);
    let got = labels(&mut lsp, &uri, 1, 5);
    assert!(
        !got.iter().any(|l| l == "exec"),
        "exec is banned in iRules and must not be completed: {got:?}"
    );
}

fn irule_completion_server_2733() -> Lsp {
    let lsp = Lsp::tcl();
    let timeout = std::time::Duration::from_secs(30);
    let reload = lsp.await_notification("tcl-lsp/specPacksReloaded", timeout);
    // Startup sends its folding refresh after the workspace scan and
    // diagnostic reschedule. A changed pack set sends a refresh before reload completes.
    let method = "workspace/foldingRange/refresh";
    let since = if reload["params"]["changed"].as_bool().unwrap() {
        let refresh = lsp.await_server_request(method, timeout, 0);
        lsp.server_requests()
            .iter()
            .position(|request| *request == refresh)
            .unwrap()
            + 1
    } else {
        0
    };
    lsp.await_server_request(method, timeout, since);
    lsp
}

fn assert_irule_clock_subcommands(source: &str, line: u32, column: u32) {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, line, column);
    assert_eq!(
        by_label(&mut lsp, &uri, line, column),
        items,
        "{}",
        lsp.stderr_text()
    );
    assert_eq!(
        items.keys().map(String::as_str).collect::<Vec<_>>(),
        ["scan", "seconds"],
        "{items:?}\n{}",
        lsp.stderr_text()
    );
    assert_eq!(items["scan"]["detail"], "Parse a date/time string.");
    assert_eq!(
        items["seconds"]["detail"],
        "Return current time in seconds."
    );
}

#[test]
fn irule_clock_completes_inside_same_line_substitution_2733() {
    let source = "when CLIENT_ACCEPTED {
    set maxquery 2
    set holdtime 10
}

when CLIENT_DATA {
    set srcip [IP::client_addr]
    set c [clock s]
}
";
    assert_irule_clock_subcommands(source, 7, 18);
}

#[test]
fn irule_clock_completes_inside_multiline_substitution_2733() {
    let source = "when CLIENT_ACCEPTED {
    set maxquery 2
    set holdtime 10
}

when CLIENT_DATA {
    set srcip [IP::client_addr]
    set c [
        clock s
        ]
}
";
    assert_irule_clock_subcommands(source, 8, 15);
}

const TCL_ROOT_CONTROL_SUBSTITUTION: &str = "if {1} {set c [string le]}\n";

#[test]
fn tcl_string_completes_inside_root_control_body_substitution() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, TCL_ROOT_CONTROL_SUBSTITUTION);
    let items = by_label(&mut lsp, &uri, 0, 24);
    assert_eq!(
        items.keys().map(String::as_str).collect::<Vec<_>>(),
        ["length"],
        "{items:?}"
    );
}

#[test]
fn tcl_subcommands_complete_inside_root_and_proc_control_bodies() {
    let mut lsp = irule_completion_server_2733();
    let clock: &[&str] = &["scan", "seconds"];
    let string: &[&str] = &["length"];
    for (source, line, column, expected) in [
        ("foreach x {1} {set c [clock s]}\n", 0, 29, clock),
        ("while {1} {set c [string le]; break}\n", 0, 27, string),
        (
            "for {set i 0} {$i < 1} {incr i} {set c [string le]}\n",
            0,
            49,
            string,
        ),
        ("if {$x} {} else {set c [string le]}\n", 0, 33, string),
        (
            "if {1} {\n    foreach x {1} {\n        set c [string le]\n    }\n}\n",
            2,
            24,
            string,
        ),
        ("proc p {} {set c [string le]}\n", 0, 27, string),
        (
            "proc p {} {\n    foreach x {1} {set c [clock s]}\n}\n",
            1,
            33,
            clock,
        ),
    ] {
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, source);
        let items = by_label(&mut lsp, &uri, line, column);
        assert_eq!(
            items.keys().map(String::as_str).collect::<Vec<_>>(),
            expected,
            "{source:?}: {items:?}"
        );
    }
}

fn string_subcommand_in_written_body(source: &str) -> Option<String> {
    string_subcommand_at_needle(&mut irule_completion_server_2733(), source)
}

fn string_subcommand_at_needle(lsp: &mut Lsp, source: &str) -> Option<String> {
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    let needle = "string le";
    let (line, text) = source
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(needle))
        .unwrap();
    let column = text.find(needle).unwrap() + needle.len();
    let items = by_label(
        lsp,
        &uri,
        u32::try_from(line).unwrap(),
        u32::try_from(column).unwrap(),
    );
    items
        .get("length")
        .and_then(|item| item["detail"].as_str())
        .map(str::to_owned)
}

#[test]
fn completion_2733_inside_namespace_proc() {
    let source = "namespace eval ns {
    proc length {} {
        set value [string le abc]
        return $value
    }
}
puts [ns::length]
";
    assert_eq!(
        string_subcommand_in_written_body(source).as_deref(),
        Some("Return number of characters.")
    );
}

#[test]
fn completion_2733_inside_switch_arm() {
    let source = "switch -- a {
    a {puts [string le abc]}
    default {puts other}
}
";
    assert_eq!(
        string_subcommand_in_written_body(source).as_deref(),
        Some("Return number of characters.")
    );
}

#[test]
fn completion_2733_inside_catch_body() {
    let source = "catch {
    puts [string le abc]
} result
";
    assert_eq!(
        string_subcommand_in_written_body(source).as_deref(),
        Some("Return number of characters.")
    );
}

#[test]
fn completion_2733_inside_class_method() {
    let source = "oo::class create Example {
    method length {} {
        return [string le abc]
    }
}
set instance [Example new]
puts [$instance length]
";
    assert_eq!(
        string_subcommand_in_written_body(source).as_deref(),
        Some("Return number of characters.")
    );
}

#[test]
fn completion_2733_keeps_namespace_shadowing() {
    let source = "namespace eval ns {
    proc string {subcommand argument} {return local}
    proc length {} {return [string le abc]}
}
puts [ns::length]
";
    assert_ne!(
        string_subcommand_in_written_body(source).as_deref(),
        Some("Return number of characters.")
    );
}

#[test]
fn completion_2733_keeps_tcloo_command_bindings() {
    let call = "set instance [Example new]\nputs [$instance length]\n";
    let receiver_local = "set instance [Example new]
namespace eval [info object namespace $instance] {
    proc string {subcommand argument} {return instance-local}
}
puts [$instance length]
";
    let receiver_eval = "set instance [Example new]
oo::objdefine $instance export eval
$instance eval {proc string {subcommand argument} {return instance-local}}
puts [$instance length]
";
    let rebound_definer = "rename ::oo::define::method {}
proc ::oo::define::method {name args body} {puts ignored}
";
    for (before_class, in_method, after_class) in [
        ("", "proc string {subcommand argument} {return local}", call),
        ("", "", receiver_local),
        ("", "", receiver_eval),
        (rebound_definer, "", ""),
    ] {
        let source = format!(
            "{before_class}oo::class create Example {{
    method length {{}} {{
        {in_method}
        return [string le abc]
    }}
}}
{after_class}"
        );
        assert_ne!(
            string_subcommand_in_written_body(&source).as_deref(),
            Some("Return number of characters."),
            "{source}"
        );
    }
}

/// Each source holds one `string le`; the completions that offer the registry
/// `length` there must be exactly `expected`.
fn assert_string_length_offered(expected: bool, sources: &[&str]) {
    let mut lsp = irule_completion_server_2733();
    for source in sources {
        let offered = string_subcommand_at_needle(&mut lsp, source).as_deref()
            == Some("Return number of characters.");
        assert_eq!(offered, expected, "{source}");
    }
}

#[test]
fn completion_3019_inside_nested_procedures() {
    assert_string_length_offered(
        true,
        &[
            "proc outer {} {proc inner {} {return [string le abc]}; return [inner]}\nputs [outer]\n",
            "proc a {} {if {1} {proc b {} {return [string le abc]}}}\n",
            "namespace eval n {proc a {} {proc b {} {return [string le abc]}}}\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "namespace eval n {proc string {a b} {return local}\nproc a {} {proc b {} {return [string le abc]}}}\n",
            "proc outer {} {proc inner {} {return [string le abc]}}\nrename proc {}\n",
        ],
    );
}

#[test]
fn completion_3458_inside_a_procedure_defined_in_a_method() {
    assert_string_length_offered(
        true,
        &[
            "oo::class create C {method m {} {proc z {} {return [string le abc]}}}\n",
            "oo::class create C {constructor {} {proc z {} {return [string le abc]}}}\n",
            "oo::class create C {method m {} {proc a {} {proc b {} {return [string le abc]}}}}\n",
            "namespace eval n {oo::class create C {method m {} {proc z {} {return [string le abc]}}}}\n",
        ],
    );
    // `proc string` in a method makes `string` of the object's namespace, so
    // the procedures defined there call it.
    assert_string_length_offered(
        false,
        &[
            "oo::class create C {method m {} {proc string {a b} {return local}\nproc z {} {return [string le abc]}}}\n",
            "oo::class create C {constructor {} {proc string {a b} {return local}}\nmethod m {} {proc z {} {return [string le abc]}}}\n",
            "proc ::oo::Helpers::string {a b} {return local}\noo::class create C {method m {} {proc z {} {return [string le abc]}}}\n",
        ],
    );
}

#[test]
fn completion_3278_inside_a_quoted_word_still_being_written() {
    assert_string_length_offered(
        true,
        &[
            "puts \"x [string le\"\n",
            "puts \"x [string le\nset y 1\n",
            "puts \"x [string le\"\nset y 1\n",
            "puts [string le\nset y 1\n",
            "puts \"$a([string le\"\n",
            "puts \"$a([string le)\"\n",
            "expr {\"$b [string le\"}\n",
            "if {\"$b [string le\" eq \"q\"} {puts 1}\n",
            "proc p {} {\n  puts \"x [string le\"\n  puts \"y\"\n}\n",
            "puts \"x [format \"a b\" [string le\"\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "puts \"x \\[string le\"\nset y 1\n",
            "puts {x [string le\"}\nset y 1\n",
            "# x [string le\"\nset y 1\n",
            "expr {{$b [string le\"}}\n",
            "proc string {a b} {return local}\nputs \"x [string le\"\nset y 1\n",
        ],
    );
}

#[test]
fn completion_3278_inside_a_bracketed_namespace_script() {
    assert_string_length_offered(
        true,
        &[
            "puts [namespace eval n {set c [string le abc]}]\n",
            "puts [namespace eval n {namespace eval m {set c [string le abc]}}]\n",
            "proc p {} {return [namespace eval n {set c [string le abc]}]}\n",
        ],
    );
    // `n::string` answers `local` on Tcl 8.4 to 9.1, wherever it is defined.
    assert_string_length_offered(
        false,
        &[
            "namespace eval n {proc string {a b} {return local}}\nputs [namespace eval n {set c [string le abc]}]\n",
            "puts [namespace eval n {proc string {a b} {return local}; set c [string le abc]}]\n",
            "namespace eval m {puts [namespace eval n {set c [string le abc]}]}\nproc ::m::n::string {a b} {return local}\n",
            "puts [namespace eval n [set c {[string le abc]}]]\n",
        ],
    );
}

#[test]
fn completion_3019_inside_apply_bodies() {
    assert_string_length_offered(
        true,
        &[
            "puts [apply {{} {return [string le abc]}}]\n",
            "apply {{} {return [string le abc]}}\n",
            "proc p {} {return [apply {{x} {return [string le abc]}} 1]}\n",
            "namespace eval n {}\napply {{} {return [string le abc]} n}\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "namespace eval n {proc string {a b} {return local}}\nputs [apply {{} {return [string le abc]} n}]\n",
            "proc apply {args} {}\nputs [apply {{} {return [string le abc]}}]\n",
            "apply {{[string le]} {return 1}} 1\n",
            "apply {\n{}\n# c\n{set r [string le abc]}}\n",
            "apply {{} {set r [string le abc]};}\n",
            "apply {{} {set r [string le abc]} n extra}\n",
        ],
    );
}

#[test]
fn completion_3019_inside_uplevel_bodies() {
    assert_string_length_offered(
        true,
        &[
            "proc p {} {uplevel 0 {set r [string le abc]}; return $r}\nputs [p]\n",
            "proc p {} {uplevel {set r [string le abc]}}\np\n",
            "proc p {} {return [uplevel #0 {set r [string le abc]}]}\np\n",
        ],
    );
    // The body runs in the caller's namespace, so any shadow may be the one
    // it reaches: `n::go` answers `local` on Tcl 8.4 to 9.1.
    assert_string_length_offered(
        false,
        &[
            "namespace eval n {proc string {a b} {return local}\nproc go {} {::p}}\nproc p {} {uplevel 1 {set r [string le abc]}}\nn::go\n",
            "namespace eval n {proc string {a b} {return local}\nproc go {} {::p}}\nproc p {} {return [uplevel 1 {set r [string le abc]}]}\nn::go\n",
            "proc uplevel {args} {}\nproc p {} {uplevel 1 {set r [string le abc]}}\n",
        ],
    );
}

#[test]
fn completion_3019_inside_expressions() {
    assert_string_length_offered(
        true,
        &[
            "set a(3) 7\nputs [expr {$a([string le abc])}]\n",
            "if {[string le abc] > 1} {}\n",
            "proc p {} {while {$a([string le abc]) > 9} {}}\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "puts [expr {{[string le]} eq 1}]\n",
            "rename expr {}\nproc expr {a} {}\nputs [expr {[string le abc]}]\n",
        ],
    );
}

#[test]
fn completion_3019_inside_unfinished_array_indices() {
    assert_string_length_offered(
        true,
        &[
            "set c $a([string le",
            "set c $a([string le\nputs hi\n",
            "set c $a([string le]\n",
            "set c $a($b([string le\n",
            "proc p {} {set c $a([string le}\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "set c $a(\\[string le\n",
            "set c {$a([string le}\n",
            // An open index swallows the lines below it.
            "set c $a(x\n# old: [string le abc]\nputs hi\n",
            "set c $a(\nregexp {^[string le]$} $x\n",
            "set c $a([list 1\nproc string {a b} {}\nputs [string le abc]\n",
            "proc p {} {set c $a(\nif {$y} {puts {usage: [string le]}}}\n",
        ],
    );
}

#[test]
fn completion_3019_inside_unfinished_expression_indices() {
    assert_string_length_offered(
        true,
        &[
            "if {$a([string le) > 1} {}\n",
            "if {$a([string le} {}\n",
            "puts [expr {1 + $a([string le}]\n",
            "if {$x && ($y || $a([string le} {}\n",
            "puts [expr {max(1, $a([string le}]\n",
            "puts [expr {$x ? $a([string le}]\n",
            "puts [expr {\"$a([string le}]\n",
            "proc p {} {while {$a([string le} {}}\n",
            "if {(((($a([string le} {}\n",
            "if {$x?$y:$a([string le} {}\n",
            "puts [expr {max(1, min(2, (abs($a([string le}]\n",
            "puts [expr {($x ? $a([string le}]\n",
            "puts [expr {$x ? \"$a([string le}]\n",
            "puts [expr {$x ? $y ? $a([string le}]\n",
            "puts [expr {((\"x $a([string le}]\n",
            "puts [expr {$::n::x == [llength \")\"] + $a([string le}]\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "puts [expr {1 == {$a([string le}}]\n",
            "puts [expr {$a(\\[string le}]\n",
            "puts [expr {1 1 $a([string le}]\n",
            "if {$x$a([string le} {}\n",
            "if {1$a([string le} {}\n",
            "if {$x == 1$a([string le} {}\n",
            "if {$x$a([string le])} {}\n",
            "if {1$a([string le])} {}\n",
            "if {$a(x\n# old: [string le abc]\n} {}\n",
        ],
    );
}

#[test]
fn completion_3019_inside_eval_bodies() {
    assert_string_length_offered(
        true,
        &[
            "eval {set c [string le abc]}\n",
            "proc p {} {eval {set c [string le abc]}}\n",
            "puts [eval {set c [string le abc]}]\n",
            // The words after the script only add to its end.
            "eval {set c [string le abc]} {}\n",
            "if {1} {eval {if {1} {set c [string le abc]}}}\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "proc eval {args} {}\neval {set c [string le abc]}\n",
            "eval set c {[string le abc]}\n",
            "namespace eval n {proc string {a b} {}\neval {set c [string le abc]}}\n",
            "proc string {a b} {}\neval {set c [string le abc]}\n",
        ],
    );
}

/// One command whose script or target is computed does not withhold
/// completion from the rest of the file.
#[test]
fn completion_3019_beside_a_dynamic_command() {
    assert_string_length_offered(
        true,
        &[
            "proc p {x} {uplevel 1 $x}\nset c [string le abc]\n",
            "puts [apply {{} {set x 1}}]\nset c $a([string le])\n",
            "proc p {} {uplevel {set x 1}}\nproc q {} {return [string le abc]}\n",
            "proc p {x} {eval $x}\nif {1} {set c [string le abc]}\n",
            "proc p {x} {eval $x}\noo::class create C {method n {} {set c [string le abc]}}\n",
            "oo::class create C {method m {} {eval $x}\nmethod n {} {set c [string le abc]}}\n",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "proc p {x} {uplevel 1 $x}\nrename string {}\nset c [string le abc]\n",
            "eval {rename string {}}\nset c [string le abc]\n",
            "oo::class create C {method n {} {set c [string le abc]}}\nproc [info object namespace [C new]]::string {a b} {}\n",
            "oo::class create C {constructor {} {interp alias {} [self namespace]::string {} list}\nmethod n {} {set c [string le abc]}}\n",
            "oo::class create C {constructor {} {namespace path ::other}\nmethod n {} {set c [string le abc]}}\n",
            "oo::class create C {constructor {} {foreach n {string} {proc [self namespace]::$n args {}}}\nmethod n {} {set c [string le abc]}}\n",
            "namespace eval m {proc string {a b} {}}\neval $x\noo::class create C {method n {} {set c [string le abc]}}\n",
            "uplevel #0 {proc string {a b} {}}\nset c [string le abc]\n",
        ],
    );
    // A rebinding the file spells out counts wherever it is written.
    for rebinding in [
        "puts [eval {rename string {}}]",
        "eval \"proc string {a b} {}\"",
        "eval \"rename string {}\"",
        "eval \"rename \\\"string\\\" {}\"",
        "uplevel #0 \"rename string {}\"",
        "puts [namespace eval :: {rename string {}}]",
        "puts [apply {{} {rename string {}}}]",
        "proc p {} {puts [uplevel 1 {rename string {}}]}",
        "oo::class create C {method m {} {rename ::string {}}}",
        "interp eval {} rename string {{}}",
        "{*}{rename string {}}",
        "puts [eval [list rename string {}]]",
        "namespace eval n {eval \"proc string {a b} {}\"}",
        "set s {rename string {}}; eval $s",
        "eval {interp alias {} string {} list}; eval $s",
    ] {
        assert_string_length_offered(false, &[&format!("{rebinding}\nset c [string le abc]\n")]);
    }
    // The same words where they rebind something else.
    assert_string_length_offered(
        true,
        &[
            "proc p {string} {uplevel 1 $string}\nset c [string le abc]\n",
            "eval {rename foo {}}; eval $x\nset c [string le abc]\n",
            "eval \"proc f {string} {}\"\nset c [string le abc]\n",
            "# rename string elements\neval $x\nset c [string le abc]\n",
            "puts \"usage: proc string args body\"\nset c [string le abc]\n",
        ],
    );
}

#[test]
fn completion_3540_wherever_a_command_is_written() {
    assert_string_length_offered(
        true,
        &[
            "set a 1; string le",
            "if {1} {string le abc}\n",
            "proc p {} {string le abc}\n",
            "time {set c [string le abc]} 3\n",
            "after 10 {set c [string le abc]}\n",
            "try {set c [string le abc]} finally {}\n",
            "try {} finally {set c [string le abc]}\n",
            "oo::define C {method m {} {set c [string le abc]}}\n",
            "if {[catch {set c [string le abc]} m]} {}\n",
            "if {1} {set c [expr {[string le",
        ],
    );
    assert_string_length_offered(
        false,
        &[
            "set a {x; string le}\n",
            "set a 1; # string le\n",
            "puts a; puts string le\n",
            "namespace eval n {proc string {a b} {}; string le abc}\n",
            "rename string old; if {1} {string le abc}\n",
            "proc if {a b} {}\nif {1} {string le abc}\n",
            "foreach n {string} {proc $n {a b} {}}; string le abc\n",
        ],
    );
}

#[test]
fn irule_clock_completes_in_a_body_on_one_line_3540() {
    let mut lsp = irule_completion_server_2733();
    for (line, offered) in [
        ("    set a 1; clock s", true),
        ("    if {1} {clock s}", true),
        ("    log local0. {clock s}", false),
    ] {
        let uri = unique_uri("irule");
        let source = format!("when CLIENT_DATA {{\n{line}\n}}\n");
        lsp.open_ready_lang(&uri, &source, "tcl-irule");
        let column = line.find("clock s").expect("the call") + "clock s".len();
        let column = u32::try_from(column).expect("a column");
        let items = by_label(&mut lsp, &uri, 1, column);
        assert_eq!(
            items.contains_key("seconds"),
            offered,
            "{line:?}: {items:?}"
        );
    }
}

#[test]
fn irule_clock_completes_inside_expression_3019() {
    assert_irule_clock_subcommands("when CLIENT_DATA {\n    if {[clock s] > 1} {}\n}\n", 1, 16);
    assert_irule_clock_subcommands(
        "when CLIENT_DATA {\n    if {$a([clock s]) > 1} {}\n}\n",
        1,
        19,
    );
    assert_irule_clock_subcommands("when CLIENT_DATA {\n    set c $a([clock s", 1, 21);
}

#[test]
fn tcl_proc_body_with_rebound_definer_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    for tail in [
        "rename proc {}\n",
        "proc proc {name params body} {return}\n",
    ] {
        let uri = unique_uri("tcl");
        let source = format!("proc p {{}} {{set c [string le]}}\n{tail}");
        lsp.open_ready(&uri, &source);
        let items = by_label(&mut lsp, &uri, 0, 27);
        assert!(!items.contains_key("length"), "{source:?}: {items:?}");
    }
}

#[test]
fn tcl_root_control_body_with_later_rebound_owner_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("tcl");
    let source = format!(
        "{TCL_ROOT_CONTROL_SUBSTITUTION}rename if {{}}\nproc if {{condition body}} {{return}}\n"
    );
    lsp.open_ready(&uri, &source);
    let items = by_label(&mut lsp, &uri, 0, 24);
    assert!(!items.contains_key("length"), "{items:?}");
}

#[test]
fn tcl_string_completes_inside_substitution() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set c [string le]\n");
    let items = by_label(&mut lsp, &uri, 0, 16);
    assert_eq!(
        items.keys().map(String::as_str).collect::<Vec<_>>(),
        ["length"],
        "{items:?}"
    );
}

#[test]
fn tcl_string_completes_in_array_indices() {
    let mut lsp = irule_completion_server_2733();
    for (source, column) in [
        ("set c $a([string le])\n", 19),
        ("set c \"$a([string le])\"\n", 20),
        ("set c $a($b([string le]))\n", 22),
        ("set c $a([lindex [string le]])\n", 27),
        ("proc p {} {set c $a([string le])}\n", 30),
        ("if {1} {set c $a([string le])}\n", 27),
    ] {
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, source);
        let items = by_label(&mut lsp, &uri, 0, column);
        assert_eq!(
            items.keys().map(String::as_str).collect::<Vec<_>>(),
            ["length"],
            "{source:?}: {items:?}"
        );
    }
}

#[test]
fn tcl_array_index_inert_brackets_keep_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    for source in ["set c $a(\\[string le\\])\n", "set x {$a([string le])}\n"] {
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, source);
        let items = by_label(&mut lsp, &uri, 0, 20);
        assert!(!items.contains_key("length"), "{source:?}: {items:?}");
    }
}

#[test]
fn irule_clock_completes_in_array_index() {
    for (line, column) in [
        ("    set c $a([clock s])", 21),
        ("    set c \"$a([clock s])\"", 22),
        ("    set c $a([list [clock s]])", 27),
    ] {
        let source = format!("when CLIENT_DATA {{\n{line}\n}}\n");
        assert_irule_clock_subcommands(&source, 1, column);
    }
}

#[test]
fn irule_array_index_inert_brackets_keep_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    for line in [r"    set c $a(\[clock s])", "    set c {$a([clock s])}"] {
        let uri = unique_uri("irule");
        let source = format!("when CLIENT_DATA {{\n{line}\n}}\n");
        lsp.open_ready_lang(&uri, &source, "tcl-irule");
        let items = by_label(&mut lsp, &uri, 1, 22);
        assert!(!items.contains_key("seconds"), "{line:?}: {items:?}");
        assert_ne!(
            items.get("scan").and_then(|item| item["detail"].as_str()),
            Some("Parse a date/time string."),
            "{line:?}: {items:?}"
        );
    }
}

#[test]
fn irule_eval_in_array_index_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    for line in [
        "    set v $a([eval {rename clock {}}])",
        "    set v [list $a([eval {rename clock {}}])]",
    ] {
        let uri = unique_uri("irule");
        let source = format!("when CLIENT_DATA {{\n{line}\n    set c [clock s]\n}}\n");
        lsp.open_ready_lang(&uri, &source, "tcl-irule");
        let items = by_label(&mut lsp, &uri, 2, 18);
        assert!(!items.contains_key("seconds"), "{line:?}: {items:?}");
    }
}

#[test]
fn tcl_string_completes_after_a_grouped_literal_head_in_substitution() {
    let mut lsp = irule_completion_server_2733();
    for source in ["set c [\"string\" le]\n", "set c [{string} le]\n"] {
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, source);
        let items = by_label(&mut lsp, &uri, 0, 18);
        assert_eq!(
            items.keys().map(String::as_str).collect::<Vec<_>>(),
            ["length"],
            "{source:?}: {items:?}"
        );
    }
}

#[test]
fn tcl_grouped_computed_head_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set head string\nset c [\"$head\" le]\n");
    let items = by_label(&mut lsp, &uri, 1, 17);
    assert!(!items.contains_key("length"), "{items:?}");
}

#[test]
fn tcl_rebound_substitution_head_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    for (head, column) in [("string", 16), ("{string}", 18)] {
        let uri = unique_uri("tcl");
        let source = format!("proc string args {{return}}\nset c [{head} le]\n");
        lsp.open_ready(&uri, &source);
        let items = by_label(&mut lsp, &uri, 1, column);
        assert!(!items.contains_key("length"), "{source:?}: {items:?}");
    }
}

const TCL_PROC_CONTROL_SUBSTITUTION: &str =
    "proc example {} {\n    if {1} {set c [string le]}\n}\n";

#[test]
fn tcl_string_completes_inside_proc_control_body_substitution() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, TCL_PROC_CONTROL_SUBSTITUTION);
    let items = by_label(&mut lsp, &uri, 1, 28);
    assert_eq!(
        items.keys().map(String::as_str).collect::<Vec<_>>(),
        ["length"],
        "{items:?}"
    );
    assert_eq!(by_label(&mut lsp, &uri, 1, 28), items);
}

#[test]
fn tcl_proc_control_body_with_later_rebound_owner_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("tcl");
    let source = format!(
        "{TCL_PROC_CONTROL_SUBSTITUTION}rename if {{}}\nproc if {{condition body}} {{return}}\n"
    );
    lsp.open_ready(&uri, &source);
    let items = by_label(&mut lsp, &uri, 1, 28);
    assert!(!items.contains_key("length"), "{items:?}");
}

#[test]
fn irule_clock_completes_inside_nested_substitution() {
    let source = "when CLIENT_DATA {\n    set c [list [clock s]]\n}\n";
    assert_irule_clock_subcommands(source, 1, 24);
}

#[test]
fn irule_clock_completes_after_braced_bracket_data() {
    let source = "when CLIENT_DATA {\n    set c [list {]} [clock s]]\n}\n";
    assert_irule_clock_subcommands(source, 1, 28);
}

#[test]
fn irule_clock_completes_inside_control_body_substitution() {
    let source = "when CLIENT_DATA {\n    if {1} {set c [clock s]}\n}\n";
    assert_irule_clock_subcommands(source, 1, 26);
}

#[test]
fn irule_clock_completes_inside_foreach_body_substitution() {
    let source = "when CLIENT_DATA {\n    foreach x {1} {set c [clock s]}\n}\n";
    assert_irule_clock_subcommands(source, 1, 33);
}

#[test]
fn irule_clock_in_rebound_control_body_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source =
        "proc if {condition body} {return}\nwhen CLIENT_DATA {\n    if {1} {set c [clock s]}\n}\n";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 26);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_ne!(
        items.get("scan").and_then(|item| item["detail"].as_str()),
        Some("Parse a date/time string."),
        "{items:?}"
    );
}

const NESTED_CONTROL_SUBSTITUTION: &str =
    "when CLIENT_DATA {\n    if {1} {while {1} {set c [list [clock s]]; break}}\n}\n";

#[test]
fn irule_clock_completes_inside_nested_control_bodies() {
    assert_irule_clock_subcommands(NESTED_CONTROL_SUBSTITUTION, 1, 43);
}

#[test]
fn irule_clock_in_nested_body_with_rebound_outer_owner_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = format!("proc if {{condition body}} {{return}}\n{NESTED_CONTROL_SUBSTITUTION}");
    lsp.open_ready_lang(&uri, &source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 43);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_ne!(
        items.get("scan").and_then(|item| item["detail"].as_str()),
        Some("Parse a date/time string."),
        "{items:?}"
    );
}

#[test]
fn irule_clock_completes_before_a_later_substitution_argument() {
    let source =
        "when CLIENT_DATA {\n    set timestamp 0\n    set c [clock s [set timestamp]]\n}\n";
    assert_irule_clock_subcommands(source, 2, 18);
}

const BRACKET_CONTROL_SUBSTITUTION: &str =
    "when CLIENT_DATA {\n    set c [if {1} {set x [clock s]}]\n}\n";

#[test]
fn irule_clock_completes_inside_control_body_in_substitution() {
    assert_irule_clock_subcommands(BRACKET_CONTROL_SUBSTITUTION, 1, 33);
}

#[test]
fn irule_clock_inside_substitution_with_rebound_body_owner_keeps_ordinary_completion() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = format!("proc if {{condition body}} {{return}}\n{BRACKET_CONTROL_SUBSTITUTION}");
    lsp.open_ready_lang(&uri, &source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 33);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_ne!(
        items.get("scan").and_then(|item| item["detail"].as_str()),
        Some("Parse a date/time string."),
        "{items:?}"
    );
}

#[test]
fn irule_clock_substitution_preserves_utf16_caret_2733() {
    let line = r#"    set c "😀 [clock s]""#;
    let (before_close, _) = line.split_once(']').unwrap();
    let column = u32::try_from(before_close.encode_utf16().count()).unwrap();
    let source = format!("when CLIENT_DATA {{\n{line}\n}}\n");
    assert_irule_clock_subcommands(&source, 1, column);
}

#[test]
fn irule_clock_completes_before_missing_closers_2733() {
    let source = "when CLIENT_DATA {
    set c [clock s";
    assert_irule_clock_subcommands(source, 1, 18);
}

#[test]
fn irule_clock_completes_at_command_level_2733() {
    assert_irule_clock_subcommands("clock s", 0, 7);
}

#[test]
fn irule_clock_subcommands_are_absent_in_braced_data_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = "when CLIENT_DATA {\n    set c {[clock s]}\n}\n";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 1, 19);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_ne!(
        items.get("scan").and_then(|item| item["detail"].as_str()),
        Some("Parse a date/time string."),
        "{items:?}"
    );
}

#[test]
fn irule_deleted_clock_keeps_ordinary_completion_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = "when CLIENT_DATA {\n    eval {rename clock {}}\n    set c [clock s]\n}\n";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 18);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_eq!(items["scan"]["detail"], "built-in", "{items:?}");
}

#[test]
fn irule_deleted_clock_in_unfinished_event_keeps_ordinary_completion_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = "when CLIENT_DATA {\n    eval {rename clock {}}\n    set c [clock s";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 18);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_eq!(
        items.get("scan").and_then(|item| item["detail"].as_str()),
        Some("built-in"),
        "{items:?}"
    );
}

#[test]
fn irule_nested_eval_keeps_ordinary_completion_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source =
        "when CLIENT_DATA {\n    set ignore [eval {rename clock {}}]\n    set c [clock s]\n}\n";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 18);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_eq!(items["scan"]["detail"], "built-in", "{items:?}");
}

#[test]
fn irule_control_flow_in_unfinished_event_keeps_ordinary_completion_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = "when CLIENT_DATA {\n    if {1} {eval {rename clock {}}}\n    set c [clock s";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 18);
    assert!(!items.contains_key("seconds"), "{items:?}");
}

#[test]
fn irule_eval_in_called_proc_keeps_ordinary_completion_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source = "proc alter_clock {} {\n    set script {rename clock {}}\n    eval $script\n}\nwhen RULE_INIT {call alter_clock}\nwhen CLIENT_DATA {\n    set c [clock s]\n}\n";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 6, 18);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_eq!(items["scan"]["detail"], "built-in", "{items:?}");
}

#[test]
fn irule_pure_called_proc_preserves_subcommand_completion_2733() {
    let source = "proc helper {} {return 42}\nwhen RULE_INIT {call helper}\nwhen CLIENT_DATA {\n    set c [clock s]\n}\n";
    assert_irule_clock_subcommands(source, 3, 18);
}

#[test]
fn irule_shadowed_clock_keeps_ordinary_completion_2733() {
    let mut lsp = irule_completion_server_2733();
    let uri = unique_uri("irule");
    let source =
        "proc clock {operation} {return shadowed}\nwhen CLIENT_DATA {\n    set c [clock s]\n}\n";
    lsp.open_ready_lang(&uri, source, "tcl-irule");
    let items = by_label(&mut lsp, &uri, 2, 18);
    assert!(!items.contains_key("seconds"), "{items:?}");
    assert_eq!(items["scan"]["detail"], "built-in", "{items:?}");
}

#[test]
fn subcommand_completion_version_gates_end_to_end() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_document_lang(&uri, "# tcl-dialect: tcl8.6\ndict \n", "tcl", 1);
    let got = labels(&mut lsp, &uri, 1, 5);
    assert!(got.iter().any(|l| l == "get"), "{got:?}");
    assert!(
        !got.iter().any(|l| l == "getwithdefault"),
        "dict getwithdefault (9.0+) must be hidden in an 8.6 buffer: {got:?}"
    );
}

#[test]
fn command_form_locals_complete_inside_a_namespaced_proc() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::ns1 {\n    proc p1 {pp} {\n        lassign {1 2} la lb\n        catch {error boom} cres copts\n        puts $\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 4, 14);
    assert!(ls.contains(&"$pp".to_owned()), "param missing: {ls:?}");
    assert!(
        ls.contains(&"$la".to_owned()),
        "lassign write missing: {ls:?}"
    );
    assert!(
        ls.contains(&"$cres".to_owned()),
        "catch write missing: {ls:?}"
    );
}

#[test]
fn command_form_locals_complete_inside_a_plain_proc() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p1 {pp} {\n    lassign {1 2} la lb\n    puts $\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 2, 10);
    assert!(ls.contains(&"$pp".to_owned()), "param missing: {ls:?}");
    assert!(
        ls.contains(&"$la".to_owned()),
        "lassign write missing: {ls:?}"
    );
}

#[test]
fn command_form_locals_complete_in_the_vscode_fixture() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let fixture = include_str!("../../../../editors/vscode/testFixture/variableContexts.tcl");
    let mut lines: Vec<&str> = fixture.lines().collect();
    let probe = lines
        .iter()
        .position(|l| l.contains("# PROBE_SCAN"))
        .expect("PROBE_SCAN marker");
    lines.insert(probe + 1, "        puts $");
    let src = lines.join("\n");
    lsp.open_ready(&uri, &src);
    let at = u32::try_from(probe + 1).expect("line fits");
    let ls = labels(&mut lsp, &uri, at, 14);
    assert!(ls.contains(&"$sx".to_owned()), "scan write missing: {ls:?}");
}

#[test]
fn uplevel_with_level_word_does_not_corrupt_sibling_scopes() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::ns1 {\n    proc p1 {} {\n        scan \"1 2\" \"%d %d\" sx sy\n        puts $\n    }\n    proc p2 {} {\n        uplevel 1 {\n            set body_var 5\n        }\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let ls = labels(&mut lsp, &uri, 3, 14);
    assert!(ls.contains(&"$sx".to_owned()), "scan write missing: {ls:?}");
}

// expr math functions.

/// Inside an `expr` expression argument the bare math functions are offered —
/// a naive prefix match would surface only same-prefixed procs.
#[test]
fn math_functions_complete_inside_expr_974() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc sizzler {} {}\nset a [expr {si\n");
    let ls = labels(&mut lsp, &uri, 1, 15);
    assert!(ls.contains(&"sin".to_owned()), "sin missing: {ls:?}");
    assert!(ls.contains(&"sinh".to_owned()), "sinh missing: {ls:?}");
    assert!(
        ls.contains(&"sizzler".to_owned()),
        "the proc still surfaces: {ls:?}"
    );
}

/// An `if` condition is an expression argument too — the role map is the
/// registry's, so no command name is special-cased.
#[test]
fn math_functions_complete_in_an_if_condition_974() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "if {ma\n");
    let ls = labels(&mut lsp, &uri, 0, 6);
    assert!(ls.contains(&"max".to_owned()), "max missing: {ls:?}");
}

/// TN: the same prefix outside an expression keeps its previous behaviour.
#[test]
fn math_functions_do_not_complete_outside_expr_974() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc sizzler {} {}\nsi\n");
    let ls = labels(&mut lsp, &uri, 1, 2);
    assert!(!ls.contains(&"sin".to_owned()), "sin leaked: {ls:?}");
    assert!(ls.contains(&"sizzler".to_owned()), "{ls:?}");
}

#[test]
fn weird_set_names_do_not_break_scan_completion() {
    for (name, weird) in [
        ("brace", "set \"weird}name\" 1"),
        ("paren", "set \"arr(weird)stuff)\" 2"),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let src = format!(
            "namespace eval ::ns1 {{\n    proc p1 {{}} {{\n        scan \"1 2\" \"%d %d\" sx sy\n        puts $\n    }}\n}}\n{weird}\n"
        );
        lsp.open_ready(&uri, &src);
        let ls = labels(&mut lsp, &uri, 3, 14);
        assert!(
            ls.contains(&"$sx".to_owned()),
            "{name}: scan write missing: {ls:?}"
        );
    }
}
