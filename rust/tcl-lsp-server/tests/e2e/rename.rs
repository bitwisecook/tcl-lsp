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

//! Rename, end-to-end against the packaged server. Safety refusals can return
//! a JSON-RPC error without edits. `prepareRename` is registered server-side
//! and returns a `{range, placeholder}` or an error carrying a refusal reason.

// Test column math indexes tiny in-memory sources; a `find`/`len` result
// always fits u32, so the pedantic truncation the lint warns of can't occur.
#![allow(clippy::cast_possible_truncation)]

use crate::common::helpers::*;
use crate::common::{Lsp, unique_uri};

use serde_json::{Value, json};

/// The set of `newText` values for edits applied to `uri`.
fn texts(
    lsp: &mut Lsp,
    uri: &str,
    line: u32,
    ch: u32,
    new_name: &str,
) -> std::collections::BTreeSet<String> {
    let result = lsp.rename(uri, line, ch, new_name);
    let edits = rename_edits(&result);
    edits
        .get(uri)
        .into_iter()
        .flatten()
        .map(|e| {
            e.get("newText")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

/// The source after applying every rename edit returned for `uri`.
fn renamed(lsp: &mut Lsp, uri: &str, src: &str, pos: (u32, u32), new_name: &str) -> String {
    let result = lsp.rename(uri, pos.0, pos.1, new_name);
    apply_all_edits(
        &rename_edits(&result).get(uri).cloned().unwrap_or_default(),
        src,
    )
}

#[test]
fn prepare_rename_proc_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {name} { puts \"Hello $name\" }\ngreet World\n",
    );
    let result = lsp.prepare_rename(&uri, 0, 6);
    assert!(!result.is_null());
    assert_eq!(result["placeholder"], "greet");
}

#[test]
fn prepare_rename_variable() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 42\nputs $x\n");
    let result = lsp.prepare_rename(&uri, 1, 7);
    assert!(!result.is_null());
    assert_eq!(result["placeholder"], "x");
}

#[test]
fn prepare_rename_variable_from_definition_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 42\nputs $x\n");
    let result = lsp.prepare_rename(&uri, 0, 4);
    assert!(!result.is_null());
    assert_eq!(result["placeholder"], "x");
}

#[test]
fn prepare_rename_builtin_rejected() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "puts hello\n");
    let response = lsp.prepare_rename_response(&uri, 0, 1);
    assert_eq!(response["error"]["code"], -32602, "{response}");
    assert!(
        response["error"]["message"]
            .as_str()
            .is_some_and(|reason| !reason.is_empty()),
        "{response}"
    );
}

#[test]
fn prepare_rename_unknown_rejected() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "something_unknown\n");
    let response = lsp.prepare_rename_response(&uri, 0, 5);
    assert_eq!(response["error"]["code"], -32602, "{response}");
    assert!(
        response["error"]["message"]
            .as_str()
            .is_some_and(|reason| !reason.is_empty()),
        "{response}"
    );
}

#[test]
fn rename_definition_and_calls() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {name} { puts \"Hello $name\" }\ngreet World\ngreet Everyone\n";
    lsp.open_ready(&uri, src);
    let result = lsp.rename(&uri, 0, 6, "welcome");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    assert!(for_uri.len() >= 3);
    assert!(for_uri.iter().all(|e| e["newText"] == "welcome"));
}

/// A cursor placed
/// directly on a proc parameter's own bareword declaration (not a
/// `$`-prefixed read) must produce rename edits, not zero — an LSP
/// silently no-oping a rename request is worse than an explicit failure,
/// since the user has no signal anything went wrong. Both the parameter's
/// declaration and its `$name` read must be rewritten.
#[test]
fn rename_from_proc_param_bareword_declaration_rewrites_every_use_e2e() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {name} { puts \"Hello $name\" }\n";
    lsp.open_ready(&uri, src);
    // Cursor on `name` inside the parameter list, col 12-16.
    assert_eq!(
        renamed(&mut lsp, &uri, src, (0, 13), "label"),
        "proc greet {label} { puts \"Hello $label\" }\n"
    );
}

#[test]
fn rename_namespaced_proc_preserves_qualifier() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval utils {\n    proc helper {x} { return $x }\n}\nutils::helper 42\n";
    lsp.open_ready(&uri, src);
    let t = texts(&mut lsp, &uri, 1, 10, "assist");
    assert!(t.contains("assist"), "{t:?}");
    assert!(t.contains("utils::assist"), "{t:?}");
}

#[test]
fn rename_proc_in_two_level_nested_namespace_does_not_leak_across_namespaces() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval a {\n    namespace eval b {\n        proc helper {} { return 1 }\n    }\n}\nnamespace eval c {\n    namespace eval d {\n        proc helper {} { return 2 }\n        proc caller {} { return [helper] }\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.rename(&uri, 7, 14, "assist");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    // Only ::c::d::helper's decl + its own bare call rewritten (2 edits),
    // never ::a::b::helper (a known leak across namespaces).
    assert_eq!(for_uri.len(), 2, "{for_uri:?}");
    assert!(for_uri.iter().all(|e| e["newText"] == "assist"));
}

#[test]
fn rename_from_call_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {name} { puts \"Hello $name\" }\ngreet World\n",
    );
    let result = lsp.rename(&uri, 1, 0, "welcome");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    assert!(for_uri.len() >= 2);
}

/// idx=61 (differential-audit main wave, critical severity): before this
/// fix, an unbraced `if`-body call site (`if {1} foo`) was invisible to
/// `command_invocations`, so a rename built on that list silently skipped
/// it — the LSP presented the rename as complete while leaving this call
/// site referring to the old (now nonexistent) name, breaking the program
/// at runtime. Both the declaration and the unbraced call site must be
/// rewritten together.
#[test]
fn rename_rewrites_unbraced_if_body_bareword_call_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc foo {} { return 1 }\nif {1} foo\n");
    let result = lsp.rename(&uri, 0, 6, "bar");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    assert_eq!(
        for_uri.len(),
        2,
        "decl + unbraced if-body call site must both be rewritten: {for_uri:?}"
    );
    assert!(for_uri.iter().all(|e| e["newText"] == "bar"));
}

#[test]
fn rename_var() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 42\nputs $x\n");
    let t = texts(&mut lsp, &uri, 1, 7, "newvar");
    assert!(t.contains("newvar"), "{t:?}");
    assert!(t.contains("$newvar"), "{t:?}");
}

#[test]
fn rename_var_from_definition_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 42\nputs $x\n");
    let t = texts(&mut lsp, &uri, 0, 4, "newvar");
    assert!(t.contains("newvar"), "{t:?}");
    assert!(t.contains("$newvar"), "{t:?}");
}

#[test]
fn rename_var_preserves_braced_form() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 1\nputs ${x}\n";
    lsp.open_ready(&uri, src);
    assert_eq!(
        renamed(&mut lsp, &uri, src, (0, 4), "newvar"),
        "set newvar 1\nputs ${newvar}\n"
    );
}

#[test]
fn rename_var_applying_the_braced_reference_edit_does_not_duplicate_the_closing_brace() {
    // Applied end-to-end against the packaged server
    // over real JSON-RPC, from the reference rather than the store. The `Var`
    // token's own lexer span for a non-degenerate `${name}` form stops
    // one byte short of the closing `}`, so using it verbatim as the
    // edit range would leave the source's original `}` behind, corrupting
    // `${x}` into `${y}}`.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 1\nputs ${x}\n";
    lsp.open_ready(&uri, src);
    assert_eq!(
        renamed(&mut lsp, &uri, src, (1, 7), "y"),
        "set y 1\nputs ${y}\n"
    );
}

#[test]
fn rename_var_applying_the_dir_view_idiom_reference_edit_does_not_corrupt_the_source() {
    // A one-byte-short range would apply `${dir}view` as `${direction}}view`,
    // which tclsh 8.6/9.0 cannot parse. In the `tk.tcl` form `$w ${dir}view`
    // the computed head may read `dir` through `upvar 1`: tclsh 8.6.18 and
    // 9.0.4 with a peek proc give y before and can't read "d" after, so the
    // rename refuses. Without a computed head the edit closes one brace.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc p {dir} {\n    return ${dir}view\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.rename(&uri, 1, 14, "direction");
    let uri_edits = rename_edits(&result).get(&uri).cloned().unwrap_or_default();
    assert_eq!(
        apply_all_edits(&uri_edits, src),
        "proc p {direction} {\n    return ${direction}view\n}\n"
    );
    let uri = unique_uri("tcl");
    let src = "proc m {w dir} {\n    $w ${dir}view scroll 1 units\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.rename(&uri, 1, 9, "direction");
    assert_eq!(
        rename_edits(&result).get(&uri).cloned().unwrap_or_default(),
        [] as [Value; 0]
    );
}

#[test]
fn rename_qualified_var_preserves_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set myns::count 0\nputs $myns::count\n");
    let t = texts(&mut lsp, &uri, 0, 10, "total");
    assert!(t.contains("myns::total"), "{t:?}");
    assert!(t.contains("$myns::total"), "{t:?}");
}

#[test]
fn rename_qualified_var_braced_form() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set myns::count 0\nputs ${myns::count}\n";
    lsp.open_ready(&uri, src);
    assert_eq!(
        renamed(&mut lsp, &uri, src, (0, 10), "total"),
        "set myns::total 0\nputs ${myns::total}\n"
    );
}

#[test]
fn rename_preserves_array_index() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set arr 1\nputs $arr\nputs $arr(a)\nputs $arr($i)\nputs ${arr(b)}\n";
    lsp.open_ready(&uri, src);
    assert_eq!(
        renamed(&mut lsp, &uri, src, (0, 4), "new"),
        "set new 1\nputs $new\nputs $new(a)\nputs $new($i)\nputs ${new(b)}\n"
    );
}

#[test]
fn rename_respects_scope() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 1\nproc demo {} {\n    set x 2\n    puts $x\n}\n";
    lsp.open_ready(&uri, src);
    let result = lsp.rename(&uri, 3, 10, "y");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: std::collections::BTreeSet<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    assert!(!lines.contains(&0), "{lines:?}");
}

#[test]
fn rejects_invalid_new_symbol_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {name} { puts \"Hello $name\" }\ngreet World\n",
    );
    // `bad-name` is a valid command name (tclsh: `proc bad-name {} {puts hi};
    // bad-name` prints `hi`), and spaced or bracketed names are quoted; only
    // an empty name cannot be spelt as a command.
    let error = lsp.rename_error(&uri, 0, 6, "");
    assert_eq!(
        error["data"]["code"], "invalid-original-command-tail",
        "{error}"
    );
}

#[test]
fn rejects_proc_collision() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {name} { puts \"Hello $name\" }\nproc hello {name} { puts \"Hi $name\" }\ngreet World\n";
    lsp.open_ready(&uri, src);
    let response = lsp.request_response(
        "textDocument/rename",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 0, "character": 6 },
            "newName": "hello",
        }),
        std::time::Duration::from_mins(1),
    );
    assert_eq!(response["jsonrpc"], "2.0", "{response}");
    assert_eq!(response["error"]["code"], -32602, "{response}");
    assert_eq!(
        response["error"]["data"]["code"], "original-command-collision",
        "{response}"
    );
    assert!(response.get("result").is_none(), "{response}");
    assert!(rename_edits(&response).is_empty(), "{response}");
}

#[test]
fn rejects_proc_rename_to_builtin() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {name} { puts \"Hello $name\" }\ngreet World\n",
    );
    let error = lsp.rename_error(&uri, 0, 6, "puts");
    assert_eq!(error["code"], -32602, "{error}");
    assert_eq!(
        error["data"]["code"], "original-command-collision",
        "{error}"
    );
}

#[test]
fn rejects_var_collision_in_same_scope() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc demo {} {\n    set x 1\n    set y 2\n    puts $x\n}\n";
    lsp.open_ready(&uri, src);
    let response = lsp.request_response(
        "textDocument/rename",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 3, "character": 10 },
            "newName": "y",
        }),
        std::time::Duration::from_mins(1),
    );
    assert_eq!(response["jsonrpc"], "2.0", "{response}");
    assert_eq!(response["error"]["code"], -32600, "{response}");
    assert_eq!(
        response["error"]["message"], "the replacement names another variable in this document",
        "{response}"
    );
    assert!(response.get("result").is_none(), "{response}");
    assert!(rename_edits(&response).is_empty(), "{response}");
}

// -- TclOO instance-variable rename must not corrupt the body --

/// End-to-end (real server / incremental path): renaming a `TclOO`
/// instance variable rewrites its `variable` declaration and its `$var`
/// uses — and NEVER the whole method body.  Before the fix the declaration
/// edit spanned `{return $n}`, replacing the body with the new name.
#[test]
fn rename_tcloo_instance_variable_does_not_rewrite_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // line 0: oo::class create C {
    // line 1:     variable n
    // line 2:     method get {} {return $n}
    // line 3:     method set {x} {set n $x}
    // line 4: }
    let src = "oo::class create C {\n    variable n\n    method get {} {return $n}\n    method set {x} {set n $x}\n}\n";
    lsp.open_ready(&uri, src);
    // cursor on `$n` in `get` (line 2). `    method get {} {return $n}`
    let col = src.lines().nth(2).unwrap().find("$n").unwrap() as u32 + 1;
    let result = lsp.rename(&uri, 2, col, "w");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    assert!(!for_uri.is_empty(), "expected a rename: {result:?}");
    for e in &for_uri {
        let sl = e["range"]["start"]["line"].as_u64().unwrap();
        let el = e["range"]["end"]["line"].as_u64().unwrap();
        assert_eq!(sl, el, "no edit may span lines (body-destroying): {e:?}");
        // No edit may cover the method body `{return $n}` (line 2, cols 18..28).
        let sc = e["range"]["start"]["character"].as_u64().unwrap();
        let ec = e["range"]["end"]["character"].as_u64().unwrap();
        let covers_body = sl == 2 && sc <= 18 && ec >= 28;
        assert!(!covers_body, "edit covers the whole method body: {e:?}");
    }
    // The `variable n` declaration (line 1) is renamed.
    assert!(
        for_uri
            .iter()
            .any(|e| e["range"]["start"]["line"] == 1 && e["newText"] == "w"),
        "expected the `variable n` declaration to be renamed: {for_uri:?}"
    );
}

/// End-to-end: go-to-definition on `$g` inside `uplevel #0 { … }`
/// resolves to the GLOBAL `set g` (line 0), not the same-named proc-local.
#[test]
fn definition_uplevel_zero_var_resolves_global() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // line 0: set g 1
    // line 2:     set g 99   (proc-local)
    // line 3:     uplevel #0 { puts $g }
    let src = "set g 1\nproc p {} {\n    set g 99\n    uplevel #0 { puts $g }\n}\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(3).unwrap().find("$g").unwrap() as u32 + 1;
    let result = lsp.definition(&uri, 3, col);
    // definition returns a Location or [Location]; extract the target line(s).
    let locs = match &result {
        Value::Array(a) => a.clone(),
        Value::Null => vec![],
        other => vec![other.clone()],
    };
    let lines: Vec<u64> = locs
        .iter()
        .filter_map(|l| l["range"]["start"]["line"].as_u64())
        .collect();
    assert!(
        lines.contains(&0),
        "uplevel #0 `$g` must go to the global `set g` (line 0); got {result:?}"
    );
    assert!(
        !lines.contains(&2),
        "must NOT go to the proc-local `set g 99` (line 2); got {result:?}"
    );
}

// -- rename from a call site targets the caller's namespace --

/// End-to-end: renaming from the `helper` call site inside `::a::run` renames
/// `::a::helper` and its call, never the same-named `::b::helper`.
#[test]
fn rename_from_callsite_does_not_touch_same_named_proc_in_other_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // line 1: ::a::helper decl; line 2: the `helper` call; line 5: ::b::helper decl
    let src = "namespace eval ::a {\n    proc helper {} { return 1 }\n    proc run {} { helper }\n}\nnamespace eval ::b {\n    proc helper {} { return 2 }\n}\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(2).unwrap().find("{ helper }").unwrap() as u32 + 2;
    let result = lsp.rename(&uri, 2, col, "assist");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<u64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_u64())
        .collect();
    assert!(
        lines.contains(&1),
        "::a::helper decl (line 1) must rename: {for_uri:?}"
    );
    assert!(
        lines.contains(&2),
        "the call (line 2) must rename: {for_uri:?}"
    );
    assert!(
        !lines.contains(&5),
        "must NOT rename ::b::helper (line 5): {for_uri:?}"
    );
}

/// End-to-end: renaming an `expr` math-function override renames both its
/// declaration and the call site's bare tail token (`pf(1)` ->
/// `pfRenamed(1)`), and never touches an unrelated same-named ordinary proc.
#[test]
fn rename_mathfunc_override_updates_call_site_and_skips_unrelated_proc() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // line 0: unrelated proc pf; line 2: the override decl; line 4: the expr call
    let src = "proc pf {y} { return bogus }\n\
               namespace eval ::nsa::tcl::mathfunc {}\n\
               proc ::nsa::tcl::mathfunc::pf {x} { return 20 }\n\
               namespace eval ::nsa {\n    proc caller {} { return [expr {pf(1)}] }\n}\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(2).unwrap().rfind("pf").unwrap() as u32;
    let result = lsp.rename(&uri, 2, col, "pfRenamed");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<u64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_u64())
        .collect();
    assert!(
        lines.contains(&2),
        "the override decl (line 2) must rename: {for_uri:?}"
    );
    assert!(
        lines.contains(&4),
        "the expr call site (line 4) must rename: {for_uri:?}"
    );
    assert!(
        !lines.contains(&0),
        "must NOT rename the unrelated proc pf (line 0): {for_uri:?}"
    );
    // The declaration's own name token is written in source as the full
    // qualified name (`proc ::nsa::tcl::mathfunc::pf {...}`), so its edit
    // rewrites the whole qualified string; the `expr` call site only ever
    // has the bare tail written (`pf(1)`), so its edit rewrites just that.
    let new_texts: std::collections::BTreeSet<&str> = for_uri
        .iter()
        .filter_map(|e| e["newText"].as_str())
        .collect();
    assert_eq!(
        new_texts,
        std::collections::BTreeSet::from(["::nsa::tcl::mathfunc::pfRenamed", "pfRenamed"]),
        "decl rewrites the qualified name, the call site rewrites only the tail: {for_uri:?}"
    );
}

/// A proc
/// declared twice, verbatim, in the same document (plain Tcl's own "last
/// redefinition wins" semantics, tclsh 9.0/8.6-verified — the real corpus
/// shape is `georgtree_tclopt`'s `tclopt.tcl` declaring
/// `::tclopt::List2array` at two separate line ranges).
/// `resolve_workspace_symbols` must identify "the symbol at cursor" without
/// relying solely on a scan of `all_procs` (keyed by qualified name, so a
/// duplicate insert retains only the *winning* declaration's span) — a
/// rename issued from the *shadowed* (non-winning) declaration's own name
/// token must not silently drop every cross-file caller from the edit set.
/// Applying an incomplete edit like that is worse than a no-op: the
/// shadowed declaration being renamed is a real, dead definition still
/// lying around under the old name, so an un-rewritten caller would
/// silently start running it instead, with a program's real output
/// changing and no error surfaced anywhere.
#[test]
fn rename_from_shadowed_duplicate_proc_decl_reaches_cross_document_caller() {
    let mut lsp = Lsp::tcl();
    let lib_uri = unique_uri("tcl");
    lsp.open_ready(
        &lib_uri,
        "proc List2array {lst} { return ONE }\nproc List2array {lst} { return TWO }\n",
    );
    let consumer_uri = unique_uri("tcl");
    lsp.open_ready(&consumer_uri, "List2array x\n");
    // Cursor on the SHADOWED (first, non-winning) declaration's own name
    // token (line 0, col 6 — `proc List2array`).
    let result = lsp.rename(&lib_uri, 0, 6, "ListToArray");
    let edits = rename_edits(&result);
    let consumer_edits = edits.get(&consumer_uri).cloned().unwrap_or_default();
    assert_eq!(
        consumer_edits.len(),
        1,
        "the cross-file caller must be rewritten, or it stays bound to \
         the old name while the dead shadowed definition (also renamed \
         away) silently resurrects for it: {edits:?}"
    );
    assert_eq!(consumer_edits[0]["newText"], "ListToArray");
}

/// `rename OLD
/// NEW`'s own `OLD` word must not be omitted from the reference set
/// find-references and rename both build from — go-to-definition/hover on
/// that exact token resolves it correctly (an independent cursor-token
/// walk), and rename must rewrite it too. The real corpus shape is a
/// tcltest `-setup`/`-body`/`-cleanup` idiom (`proc gaussfunc {...} {...}`
/// / `rename gaussfunc ""`) — an incomplete rename `WorkspaceEdit` for
/// that shape crashes the test at runtime ("can't delete ...: command
/// doesn't exist") with no diagnostic warning anywhere.
#[test]
fn rename_rewrites_the_renames_own_old_word_too() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc helperFunc {x} { return [expr {$x * 2}] }\nhelperFunc 21\nrename helperFunc \"\"\n",
    );
    let result = lsp.rename(&uri, 0, 6, "newName");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    assert_eq!(for_uri.len(), 3, "{for_uri:?}");
    assert!(lines.contains(&0), "decl missing: {for_uri:?}");
    assert!(lines.contains(&1), "call site missing: {for_uri:?}");
    assert!(
        lines.contains(&2),
        "the rename statement's own OLD word must be rewritten too: {for_uri:?}"
    );
    assert!(for_uri.iter().all(|e| e["newText"] == "newName"));
}

/// FP guard: find-references attributes an alias's
/// call sites to the target proc, but **rename must not rewrite them**. A
/// `[sayHi]` call names the *alias*, which keeps its own spelling when the
/// target is renamed — tclsh 9.0.4/8.6.16 confirm `interp alias {} sayHi {}
/// greet` followed by `rename greet hi2` leaves `sayHi` bound (it re-resolves
/// `greet`, which is now gone, and fails) — so rewriting the call site would
/// change a different command's name.
#[test]
fn rename_does_not_rewrite_call_sites_that_go_through_an_alias() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {} { return hi }\ninterp alias {} sayHi {} greet\nputs [sayHi]\n",
    );
    // Line 0: cursor on the `greet` declaration.
    let result = lsp.rename(&uri, 0, 6, "welcome");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    assert!(lines.contains(&0), "decl missing: {for_uri:?}");
    assert!(
        lines.contains(&1),
        "the alias's own TARGET word names `greet` and must be rewritten: {for_uri:?}"
    );
    assert!(
        !lines.contains(&2),
        "the `[sayHi]` call names the alias, not `greet`, and must be left alone: {for_uri:?}"
    );
}

/// Renaming the proc an `interp alias` has
/// displaced must rewrite **only** its own header.
///
/// Oracle, byte-identical on tclsh 9.0.4 and 8.6.16. The document prints
/// `classic tk::spinbox: .sb -from 0 -to 100`. Rewriting the header *and*
/// the call site to `::ttk::newname` — the edit set this produced before the
/// fix — changes that to `themed ttk::spinbox: .sb -from 0 -to 100`: the
/// dead proc becomes live again under the new name and the untouched alias
/// stops being consulted. Rewriting the header alone keeps the original
/// output. A rename that silently changes which body runs is the worst
/// answer available, so this is asserted as an exact edit set, not a
/// containment.
#[test]
fn rename_of_an_alias_shadowed_proc_leaves_the_redirected_call_alone() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, ALIAS_SHADOW_SRC);
    // Line 2: cursor on the shadowed `::ttk::spinbox` declaration.
    let result = lsp.rename(&uri, 2, 12, "newname");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    assert_eq!(
        lines,
        vec![2],
        "only the displaced header may be rewritten: {for_uri:?}"
    );
}

/// The symmetric direction: renaming the alias's *target* rewrites its
/// declaration and the alias's own target word, and leaves the call site
/// (which spells the alias's name) untouched.
#[test]
fn rename_of_the_alias_target_rewrites_the_declaration_and_the_alias_word() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, ALIAS_SHADOW_SRC);
    // Line 3: cursor on the `::tk::spinbox` declaration.
    let result = lsp.rename(&uri, 3, 12, "classicbox");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let mut lines: Vec<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    lines.sort_unstable();
    assert_eq!(
        lines,
        vec![3, 4],
        "declaration plus the alias's target word: {for_uri:?}"
    );
}

/// The document, shared by the two tests above.
const ALIAS_SHADOW_SRC: &str = concat!(
    "namespace eval ::ttk {}\n",
    "namespace eval ::tk {}\n",
    "proc ::ttk::spinbox {w args} { puts \"themed ttk::spinbox: $w $args\" }\n",
    "proc ::tk::spinbox {w args} { puts \"classic tk::spinbox: $w $args\" }\n",
    "interp alias {} ::ttk::spinbox {} ::tk::spinbox\n",
    "::ttk::spinbox .sb -from 0 -to 100\n",
);

/// Rename issued from the
/// declaration a later same-named `proc` displaced must still reach every
/// call site — the displaced header declares the same command, so a partial
/// edit would leave callers bound to a name that no longer exists.
#[test]
fn rename_from_a_superseded_declaration_rewrites_every_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc p {} { return first }\np\nproc p {a} { return $a }\np x\n",
    );
    // Line 0: cursor on the *first* (later displaced) `p` declaration.
    let result = lsp.rename(&uri, 0, 5, "q");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    for expected in [1_i64, 2, 3] {
        assert!(
            lines.contains(&expected),
            "line {expected} must be rewritten: {for_uri:?}"
        );
    }
}

/// A proc
/// installed directly into `::oo::Helpers` (the documented "`TclOO` Tricks"
/// idiom — real corpus usage: nico-robert/ticklecharts installs `classvar`/
/// `callback` this way) is bare-callable from every method body in the
/// program via `TclOO`'s own fixed runtime namespace path. Renaming it
/// must not produce a `WorkspaceEdit` that rewrites only the declaration,
/// leaving every bare call site pointed at the now-nonexistent old name —
/// applying that edit verbatim would crash the very next invocation with
/// "invalid command name" at runtime, while the tool reported it as a
/// complete, safe rename.
#[test]
fn rename_rewrites_bare_calls_to_a_proc_installed_into_oo_helpers() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc ::oo::Helpers::classvar {name} {\n    set ns [uplevel 1 {my getONSClass}]\n    tailcall namespace upvar $ns $name $name\n}\noo::class create Counter {\n    variable _label\n    constructor {label} { set _label $label }\n    method getONSClass {} { return [self class] }\n    method bump {} {\n        classvar hits\n        incr hits\n        return \"$_label:$hits\"\n    }\n}\n",
    );
    // Line 0: `proc ::oo::Helpers::classvar {name} {` — cursor on the
    // `classvar` word (column 20).
    let result = lsp.rename(&uri, 0, 20, "renamedClassvar");
    let edits = rename_edits(&result);
    let for_uri = edits.get(&uri).cloned().unwrap_or_default();
    let lines: Vec<i64> = for_uri
        .iter()
        .filter_map(|e| e["range"]["start"]["line"].as_i64())
        .collect();
    assert!(lines.contains(&0), "decl missing: {for_uri:?}");
    assert!(
        lines.contains(&9),
        "the bare classvar call site inside the method body must be rewritten too: {for_uri:?}"
    );
    let replacements: Vec<&str> = for_uri
        .iter()
        .filter_map(|e| e["newText"].as_str())
        .collect();
    assert!(
        replacements.contains(&"::oo::Helpers::renamedClassvar"),
        "expected the qualified replacement at decl; got {replacements:?}"
    );
    assert!(
        replacements.contains(&"renamedClassvar"),
        "expected the short replacement at the bare call site; got {replacements:?}"
    );
}

/// `workspace/didRenameFiles` is the *sole* cleanup a
/// renamed-away path gets — an editor that renames a file from its explorer
/// sends it on its own, with no `didChangeWatchedFiles` alongside — and it
/// must not skip the M9 source-rehoming record.
///
/// The behaviour that record exists to serve is asserted here rather than the
/// record itself (the map is server-internal; `lib.rs`'s unit tests assert it
/// directly): a file `source`d from inside `namespace eval ::ns` resolves as
/// `::ns::rehomed_marker`, and after the file is renamed the very same
/// navigation request must resolve to the new path — never to the dead one —
/// which is only true if the retirement forgot the old path *and* the
/// reconciliation still converges on the new one.
#[test]
fn did_rename_files_retires_the_old_path_and_keeps_source_rehoming() {
    use std::time::Duration;

    let root = crate::common::ScratchDir::at(std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-rename-sourced-{}-{}",
        std::process::id(),
        line!()
    )));
    std::fs::create_dir_all(&root).expect("mk workspace root");
    let old_path = root.join("sourced_old.tcl");
    let new_path = root.join("sourced_new.tcl");
    let main_path = root.join("rename_main.tcl");
    std::fs::write(&old_path, "proc rehomed_marker {} { return 1 }\n").expect("write sourced file");
    let before = "namespace eval ::ns {\n    source sourced_old.tcl\n}\n::ns::rehomed_marker\n";
    std::fs::write(&main_path, before).expect("write main");

    let uri_of = |p: &std::path::Path| {
        tcl_lsp_server::canonical_file_uri(p)
            .expect("fixture path has a representable file URI")
            .to_string()
    };
    let (old_uri, new_uri, main_uri) = (uri_of(&old_path), uri_of(&new_path), uri_of(&main_path));

    let mut lsp = Lsp::at_workspace_root(&root);
    lsp.open_ready(&main_uri, before);

    // The call on line 3 is a `references`/`definition` entry point — one of the
    // ~ten request paths that reconcile source-site views on the way in.
    // `sourced_old.tcl` (and, later, `sourced_new.tcl`) is written straight to
    // disk and never opened — only `rename_main.tcl` is — so this settles the
    // same background-workspace-scan race `Lsp::await_query_settled` documents,
    // through the shared helper rather than an ad-hoc loop.
    let settle = |lsp: &mut Lsp, want: &str, what: &str| {
        let result = lsp.await_query_settled(
            Duration::from_secs(30),
            |lsp| lsp.definition(&main_uri, 3, 6),
            |result| {
                locations(result)
                    .into_iter()
                    .map(|loc| loc.uri)
                    .collect::<Vec<_>>()
                    == vec![want.to_owned()]
            },
        );
        let got: Vec<String> = locations(&result).into_iter().map(|loc| loc.uri).collect();
        assert!(
            got == vec![want.to_owned()],
            "{what}: expected the qualified call to resolve to {want}, got {got:?}"
        );
    };
    settle(
        &mut lsp,
        &old_uri,
        "precondition: the sourced file is re-homed under ::ns",
    );

    // Rename on disk and apply the `willRenameFiles` edit to the open buffer,
    // exactly as an editor does…
    std::fs::rename(&old_path, &new_path).expect("rename on disk");
    let after = "namespace eval ::ns {\n    source sourced_new.tcl\n}\n::ns::rehomed_marker\n";
    std::fs::write(&main_path, after).expect("rewrite main");
    lsp.settle_analysis(&main_uri, 2, after);
    // …then the rename notification, and *only* that: the racing watched-file
    // event is what masks a missing retirement, so this test must not send one.
    lsp.notify(
        "workspace/didRenameFiles",
        json!({ "files": [ { "oldUri": old_uri, "newUri": new_uri } ] }),
    );

    settle(
        &mut lsp,
        &new_uri,
        "after the rename the re-homed definition must follow the file",
    );
}

/// Each program names the renamed thing in every way it can be reached, so the
/// new text is the old one with the name replaced throughout.
#[test]
fn a_rename_edits_the_definition_and_every_way_to_reach_it_3511_3539() {
    for (src, pos, old, new) in [
        (
            "namespace eval n {\n    proc ::helper {} {return global}\n    proc u {} {::helper}\n}\nputs [::helper][n::u]\n",
            (1, 12),
            "helper",
            "fresh",
        ),
        (
            "namespace eval n {\n    oo::class create ::Widget {method m {} {return m}}\n}\nputs [[::Widget new] m]\n",
            (1, 24),
            "Widget",
            "Gadget",
        ),
        (
            "proc {helper} {} {return q}\nputs [helper]\n",
            (0, 7),
            "helper",
            "fresh",
        ),
        (
            "proc helper {} {return q}\nputs [eval helper]\n",
            (0, 7),
            "helper",
            "fresh",
        ),
        (
            "oo::class create Widget {\n    method draw {} {return d}\n    method two {} {return [my draw]2}\n}\nset w [Widget new]\nputs [$w draw][$w two]\n",
            (1, 13),
            "draw",
            "paint",
        ),
        (
            "namespace eval pkg {variable version 1}\nnamespace eval pkg {puts $version}\n",
            (0, 31),
            "version",
            "release",
        ),
        (
            "namespace eval a {namespace export helper; proc helper {} {return a}}\nnamespace eval c {namespace import ::a::helper; proc u {} {helper}}\nputs [c::u]\n",
            (0, 49),
            "helper",
            "fresh",
        ),
    ] {
        // One server each: open files share their global names.
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, src);
        assert_eq!(
            renamed(&mut lsp, &uri, src, pos, new),
            src.replace(old, new)
        );
    }
}

/// The braces stay: only the name inside them changes, in every open file.
#[test]
fn a_rename_keeps_the_braces_around_a_name_another_file_calls_3539() {
    let mut lsp = Lsp::tcl();
    let (braced, caller) = (unique_uri("tcl"), unique_uri("tcl"));
    let braced_src = "proc {helper} {} {return q}\nputs [helper]\n";
    let caller_src = "puts [helper]\n";
    lsp.open_ready(&braced, braced_src);
    lsp.open_ready(&caller, caller_src);
    let result = lsp.rename(&braced, 0, 7, "fresh");
    let edits = rename_edits(&result);
    for (uri, src) in [(&braced, braced_src), (&caller, caller_src)] {
        assert_eq!(
            apply_all_edits(&edits[uri], src),
            src.replace("helper", "fresh"),
            "{result}"
        );
    }
}

/// Where rename cannot tell what a word names, it changes nothing and says
/// which line stops it.
#[test]
fn a_refused_rename_names_the_word_that_stops_it_3539() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval a {\n    namespace export helper\n    proc helper {} {return q}\n}\nset names {helper other}\nputs [a::[lindex $names 0]]\n";
    lsp.open_ready(&uri, src);
    let error = lsp.rename_error(&uri, 2, 10, "fresh");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(message.contains("line 5"), "{error}");
}

/// A document that names no Tcl version proves less about its calls. An edit
/// of the declaration alone would break this program.
#[test]
fn a_rename_never_skips_the_word_it_starts_from_3569() {
    let mut lsp = Lsp::with_config(json!({ "dialect": "tcl" }));
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc p {} {return old}\nputs [p]\nputs [p]\n");
    for line in [1, 2] {
        if lsp.rename_error(&uri, line, 6, "fresh").is_null() {
            let edits = rename_edits(&lsp.rename(&uri, line, 6, "fresh"));
            assert_eq!(edits[&uri].len(), 3, "{edits:?}");
        }
    }
}

/// tclsh 8.6 and 9.0 print `old`, `newold`, `newold` before and after either
/// rename: each edits one of the two procedures that `p` names in turn.
#[test]
fn renaming_one_of_two_successive_procedures_leaves_the_other_3569() {
    let mut lsp = Lsp::tcl();
    let lib = unique_uri("tcl");
    let app = unique_uri("tcl");
    let source =
        "proc p {} {return old}\nputs [p]\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n";
    lsp.open_ready(&lib, source);
    lsp.open_ready(&app, "puts [p][oldp]\n");
    let mut edited = |line: u32| {
        let edits = rename_edits(&lsp.rename(&lib, line, 5, "fresh"));
        [&lib, &app].map(|uri| {
            edits
                .get(uri)
                .into_iter()
                .flatten()
                .map(|edit| edit["range"]["start"]["line"].as_u64().unwrap())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(edited(0), [vec![0, 1, 2], vec![]]);
    assert_eq!(edited(3), [vec![3, 4], vec![0]]);
}
