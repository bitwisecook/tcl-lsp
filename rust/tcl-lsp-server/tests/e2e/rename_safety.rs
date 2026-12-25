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

//! The rename **safety gate**, end-to-end on the wire.
//!
//! Three mandates, one mechanism:
//!
//! * a member dispatched on
//!   a receiver whose class is not tracked;
//! * the object-command residual — `CLASS create NAME` binds
//!   `NAME` in the *creation site's* namespace, so two same-named object
//!   commands in sibling namespaces must never cross-link;
//! * the workspace **namespace-variable** rename tier.
//!
//! A refusal travels as a JSON-RPC **error** with the gate's own reason, not
//! as a `null` result: `null` means "nothing renameable here" and lets the
//! editor quietly do nothing, which is precisely the wrong signal when the
//! symbol *is* renameable but the rename would break the program.
//!
//! Every behavioural claim below is pinned against tclsh 9.0.4 and 8.6.16,
//! which agree byte-for-byte; each test records the transcript it was written
//! against.

use crate::common::helpers::*;
use crate::common::{Lsp, scaled_timeout, unique_uri};
use serde_json::{Value, json};

/// The `newText` values of every edit in the whole workspace edit.
fn all_texts(result: &Value) -> Vec<String> {
    rename_edits(result)
        .values()
        .flatten()
        .map(|e| {
            e.get("newText")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

// Untracked receivers.

// FP guard.  nico-robert/tomato's `Vector3d.tcl` copy-constructor
// shape: `$other` is `[lindex $args 0]`, guarded by a runtime `info object
// isa` test, so it really is a `Vector3d` — but nothing assigns a constructor
// result to it, so the analyser has no binding.
//
// Oracle, tclsh 9.0.4 and 8.6.16 identically:
//   before                      -> `v1 = 7 9`, `v2 = 7 9`
//   after the declaration-only rename (`method X` -> `method GetX`,
//   `export X` -> `export GetX`, `[$other X]` left alone)
//                               -> `unknown method "X": must be Get, GetX, Y
//                                   or destroy` at `"$other X"`, rc=1
//
// That declaration-only edit set must be refused, not returned.
#[test]
fn fp_rename_refuses_a_member_dispatched_on_an_untracked_receiver() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "oo::class create Vector3d {\n\
         \x20   variable _x _y\n\
         \x20   constructor {args} {\n\
         \x20       if {[llength $args] == 1} {\n\
         \x20           set other [lindex $args 0]\n\
         \x20           set _x [$other X]\n\
         \x20       } else {\n\
         \x20           lassign $args _x _y\n\
         \x20       }\n\
         \x20   }\n\
         \x20   method X {} { return $_x }\n\
         \x20   method Get {} { return \"$_x $_y\" }\n\
         \x20   export X Get\n\
         }\n",
    );
    // Cursor on the `X` of `method X`.
    let err = lsp.rename_error(&uri, 10, 11, "GetX");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("not tracked"),
        "the refusal must say why, got {err}"
    );
}

// FN guard: the same class, the same file, renaming a member the untracked
// receiver never names.  `Get` is dispatched only through tracked receivers,
// so the gate must not block it — over-refusal would make the feature
// unusable on any class with an internal `$var method` helper.
//
// Oracle (9.0.4 / 8.6.16): renaming `Get` -> `Fetch` everywhere it appears
// keeps `v1 = 7 9` / `v2 = 7 9`.
#[test]
fn fn_guard_rename_still_applies_for_a_member_the_untracked_receiver_never_names() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "oo::class create Vector3d {\n\
         \x20   variable _x _y\n\
         \x20   constructor {other} {\n\
         \x20       set _x [$other X]\n\
         \x20   }\n\
         \x20   method X {} { return $_x }\n\
         \x20   method Get {} { return \"$_x $_y\" }\n\
         \x20   export X Get\n\
         }\n",
    );
    // Cursor on the `Get` of `method Get`.
    let result = lsp.rename(&uri, 6, 11, "Fetch");
    let texts = all_texts(&result);
    assert!(
        texts.iter().filter(|t| *t == "Fetch").count() >= 2,
        "declaration + export list must both rename, got {texts:?}"
    );
}

// TP: the `export` list is part of the edit set.
//
// Oracle (9.0.4 / 8.6.16): a `method` whose name starts with an upper-case
// letter is *not* exported by default — `oo::class create A { method Foo {}
// {return 1} }; [A new] Foo` errors `unknown method "Foo": must be destroy`.
// With `export Foo` it prints `foo`.  Rename the method and leave the export
// behind and both interpreters answer `unknown method "Bar": must be
// destroy`, so the export word has to travel with the rename.
#[test]
fn tp_rename_rewrites_the_export_list_with_the_method() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "oo::class create A {\n\
         \x20   method Foo {} { return foo }\n\
         \x20   export Foo\n\
         }\n\
         set a [A new]\n\
         puts [$a Foo]\n",
    );
    let result = lsp.rename(&uri, 1, 12, "Bar");
    let texts = all_texts(&result);
    assert!(
        texts.iter().filter(|t| *t == "Bar").count() >= 3,
        "declaration + export + call site must all rename, got {texts:?}"
    );
}

// Object commands are namespace-scoped.

// TN + TP.  Oracle, tclsh 9.0.4 and 8.6.16 identically:
//
//   in ::a -> a-made
//   in ::b -> b-made
//   global a: a-made
//   global b: b-made
//
// Renaming `::b::Widget::make` -> `produce` *and* rewriting `::a`'s own `rex
// make` (what the server did before this fix) makes both interpreters fail
// with `unknown method "produce": must be destroy or make` at `"rex produce"`
// inside `::a`.  Renaming only `::b`'s half keeps the transcript identical.
#[test]
fn tn_object_command_rename_does_not_cross_namespaces() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "namespace eval ::a {\n\
         \x20   oo::class create Factory {\n\
         \x20       method make {} { return \"a-made\" }\n\
         \x20       export make\n\
         \x20   }\n\
         \x20   Factory create rex\n\
         \x20   puts [rex make]\n\
         }\n\
         namespace eval ::b {\n\
         \x20   oo::class create Widget {\n\
         \x20       method make {} { return \"b-made\" }\n\
         \x20       export make\n\
         \x20   }\n\
         \x20   Widget create rex\n\
         \x20   puts [rex make]\n\
         }\n",
    );
    // Cursor on `make` in `::b::Widget`'s declaration (line 10).
    let result = lsp.rename(&uri, 10, 15, "produce");
    let edits = rename_edits(&result);
    let lines: Vec<i64> = edits
        .get(&uri)
        .into_iter()
        .flatten()
        .map(|e| {
            e.get("range")
                .and_then(|r| r.get("start"))
                .and_then(|s| s.get("line"))
                .and_then(Value::as_i64)
                .unwrap_or(-1)
        })
        .collect();
    assert!(
        !lines.contains(&6),
        "::a's own `rex make` (line 6) must never be rewritten (issue #981): {lines:?}"
    );
    assert!(
        lines.contains(&14),
        "::b's own `rex make` (line 14) must rename — the finding's lost-site \
         half: {lines:?}"
    );
    assert!(
        lines.contains(&10),
        "::b's declaration must rename: {lines:?}"
    );
}

// Workspace namespace-variable tier.

// TP: renaming `$::mypkg::version` from a *consumer* document rewrites the
// declaring sibling's `variable version` too.
//
// Oracle (9.0.4 / 8.6.16, sourcing both files): `version : 1.0` before and
// after the complete rename.
#[test]
fn tp_namespace_variable_rename_spans_documents() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(
        &decl,
        "namespace eval mypkg {\n    variable version 1.0\n}\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let result = lsp.rename(&user, 0, 20, "release");
    let edits = rename_edits(&result);
    assert!(
        edits.contains_key(&decl),
        "the declaring document must be edited too: {edits:?}"
    );
    assert!(
        edits.contains_key(&user),
        "the consumer document must be edited: {edits:?}"
    );
    let texts = all_texts(&result);
    assert!(
        texts.iter().any(|t| t == "release"),
        "the declaration renames to a bare name: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t == "$::mypkg::release"),
        "the qualified read keeps its qualifier: {texts:?}"
    );
}

// The first rename of a session can arrive before the startup scan has indexed
// the declaring file. It must answer as it does afterwards, whether that is a
// complete edit or a refusal.
#[test]
fn namespace_variable_rename_waits_for_the_startup_scan_3017() {
    let declaration = "namespace eval mypkg {\n    variable version 1\n}\n";
    let computed = "proc p {v} {\n    upvar #0 $v local\n    return $local\n}\n";
    for refuses in [false, true] {
        let root = std::env::temp_dir().join(format!(
            "tcl-lsp-rename-3017-{}-{refuses}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("workspace");
        let declaring = root.join("a.tcl");
        let reading = root.join("b.tcl");
        let source = if refuses {
            format!("{declaration}{computed}")
        } else {
            declaration.to_owned()
        };
        std::fs::write(&declaring, source).expect("declaring file");
        std::fs::write(&reading, "puts $::mypkg::version\n").expect("reading file");
        let declaring = format!("file://{}", declaring.display());
        let reading = format!("file://{}", reading.display());

        let mut lsp = Lsp::at_workspace_root(&root);
        lsp.open_document(&reading, "puts $::mypkg::version\n");
        for attempt in ["cold", "settled"] {
            if refuses {
                let err = lsp.rename_error(&reading, 0, 20, "release");
                assert!(
                    err.to_string().contains("computed at run time"),
                    "{attempt}: {err}"
                );
            } else {
                let edits = rename_edits(&lsp.rename(&reading, 0, 20, "release"));
                assert!(
                    edits.contains_key(&declaring) && edits.contains_key(&reading),
                    "{attempt}: {edits:?}"
                );
            }
        }
        std::fs::remove_dir_all(&root).ok();
    }
}

// FN guard: a proc-local `variable v` alias in the declaring document — and
// every unqualified `$v` it enables — renames with the cell.  Rewriting only
// the declaration and the qualified read would leave `p` reading a cell that
// no longer exists.
//
// Oracle (9.0.4 / 8.6.16): the script prints `1` / `1` before and after the
// complete rename.
#[test]
fn fn_guard_namespace_variable_rename_rewrites_a_proc_local_alias() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(
        &decl,
        "namespace eval mypkg {\n\
         \x20   variable version 1\n\
         \x20   proc show {} {\n\
         \x20       variable version\n\
         \x20       return $version\n\
         \x20   }\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let result = lsp.rename(&user, 0, 20, "release");
    let edits = rename_edits(&result);
    let decl_lines: Vec<i64> = edits
        .get(&decl)
        .into_iter()
        .flatten()
        .map(|e| {
            e.get("range")
                .and_then(|r| r.get("start"))
                .and_then(|s| s.get("line"))
                .and_then(Value::as_i64)
                .unwrap_or(-1)
        })
        .collect();
    assert!(
        decl_lines.contains(&1),
        "the namespace declaration must rename: {decl_lines:?}"
    );
    assert!(
        decl_lines.contains(&3),
        "the proc-local `variable version` alias must rename: {decl_lines:?}"
    );
    assert!(
        decl_lines.contains(&4),
        "the alias's unqualified `$version` read must rename: {decl_lines:?}"
    );
}

// TN: a same-tailed cell in a sibling namespace is a different variable.
// `$other::v` never searches enclosing namespaces (9.0.4 / 8.6.16 both keep
// `::a::v` and `::b::v` independent), so it must be untouched.
#[test]
fn tn_namespace_variable_rename_leaves_a_sibling_namespaces_cell_alone() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    lsp.open_ready(&a, "namespace eval alpha {\n    variable v 1\n}\n");
    let b = unique_uri("tcl");
    lsp.open_ready(&b, "namespace eval beta {\n    variable v 2\n}\n");
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::alpha::v\nputs $::beta::v\n");

    let result = lsp.rename(&user, 0, 15, "total");
    let edits = rename_edits(&result);
    assert!(
        !edits.contains_key(&b),
        "`::beta::v` must not be touched by a `::alpha::v` rename: {edits:?}"
    );
    assert!(
        edits.contains_key(&a),
        "`::alpha::v` must rename: {edits:?}"
    );
}

// FP guard: a document in the cell's namespace that computes a variable name
// (`set $n …` — a registry `ArgRole::VarWrite` word that
// `names_a_dynamic_variable`) may be naming this very cell, with no word to
// rewrite.  Refuse rather than emit an edit set that silently misses it.
//
// Oracle (9.0.4 / 8.6.16): `namespace eval ns { variable v 1; proc bump {n}
// {variable $n; set $n 2} }; ns::bump v; puts $::ns::v` prints `2` — the
// dynamic name really does reach the cell.
#[test]
fn fp_namespace_variable_rename_refuses_beside_a_computed_variable_name() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(
        &decl,
        "namespace eval mypkg {\n\
         \x20   variable version 1\n\
         \x20   proc bump {n} {\n\
         \x20       variable $n\n\
         \x20       set $n 2\n\
         \x20   }\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let err = lsp.rename_error(&user, 0, 20, "release");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("computed at run time"),
        "the refusal must say why, got {err}"
    );
}

// FP guard, issue #2259: a computed `upvar` otherVar (a registry
// `ArgRole::VarCell` word) can link the cell being renamed just as `set $n`
// can name it, with no word to rewrite.
//
// Oracle (8.6.18 / 9.0.5): `namespace eval mypkg {variable version 1}; proc p
// {v} {upvar #0 $v local; return $local}; p ::mypkg::version` -> 1; after a
// rename that rewrites only the declaration, the same call fails with
// `can't read "local": no such variable`.
#[test]
fn fp_namespace_variable_rename_refuses_beside_a_computed_upvar_cell() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(
        &decl,
        "namespace eval mypkg {\n\
         \x20   variable version 1\n\
         }\n\
         proc p {v} {\n\
         \x20   upvar #0 $v local\n\
         \x20   return $local\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let err = lsp.rename_error(&user, 0, 20, "release");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("computed at run time"),
        "the refusal must say why, got {err}"
    );
}

// TN: the refusal is **per site**.  A dynamic variable name
// written under a *different*, statically-spelled namespace cannot name a
// cell in `::mypkg`, so it must not block the rename — the gate must not
// refuse merely because a dynamic variable word appears anywhere in a
// touched document.
//
// tclsh-proof (8.6.14): `namespace eval ::ns {variable v 1}; namespace eval
// ::other {}; set n {::ns::v}; set ::other::$n 99` fails with `can't set
// "::other::::ns::v": parent namespace doesn't exist` — the substituted value
// lands *under* the written prefix, so no value of `$n` can reach `::ns::v`.
#[test]
fn tn_namespace_variable_rename_ignores_a_dynamic_name_under_another_namespace() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(
        &decl,
        "namespace eval mypkg {\n\
         \x20   variable version 1\n\
         }\n\
         namespace eval other {\n\
         \x20   proc bump {n} { set ::other::$n 2 }\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let result = lsp.rename(&user, 0, 20, "release");
    let edits = rename_edits(&result);
    assert!(
        edits.contains_key(&decl) && edits.contains_key(&user),
        "an out-of-namespace dynamic name must not refuse the rename: {edits:?}",
    );
}

// Fan-out coverage.

// FP guard: the hazard lives in a **pure-consumer**
// document — one that neither defines nor extends any family class.  The
// consumer leg of the edit collector visits it; the gate must too, or the
// gate's guarantee is hollow: the declaration moves while `$who speak` keeps
// naming a member that no longer exists.
//
// Oracle, tclsh 9.0.4 and 8.6.16 identically:
//   before                        -> `direct   -> woof`, `indirect -> woof`,
//                                    rc 0
//   after renaming `speak` -> `bark` in the definer and at the tracked call
//   site, with the consumer's `[$who speak]` left alone
//                                 -> `direct   -> woof` then `unknown method
//                                    "speak": must be bark or destroy` at
//                                    `"$who speak"`, rc 1
#[test]
fn fp_rename_refuses_a_hazard_that_lives_only_in_a_consumer_document() {
    let mut lsp = Lsp::tcl();
    let definer = unique_uri("tcl");
    lsp.open_ready(
        &definer,
        "oo::class create Dog {\n\
         \x20   method speak {} { return \"woof\" }\n\
         \x20   export speak\n\
         }\n",
    );
    // Pure consumer: constructs a `Dog` (so the index lists it as a consumer
    // document) and *also* dispatches on a receiver nothing binds to a class.
    let consumer = unique_uri("tcl");
    lsp.open_ready(
        &consumer,
        "proc bark {who} {\n\
         \x20   return [$who speak]\n\
         }\n\
         set d [Dog new]\n\
         puts [$d speak]\n\
         puts [bark $d]\n",
    );

    // Cursor on the `speak` of `method speak`, in the definer.
    let err = lsp.rename_error(&definer, 1, 11, "bark");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("not tracked"),
        "a hazard in a consumer document must refuse the whole rename, got {err}"
    );
}

// FN guard (same finding): consumer documents whose dispatches are all
// tracked and literal must still rename.  The fan-out widened to reach them;
// it must not start refusing on their account.
//
// Oracle (9.0.4 / 8.6.16): renaming `speak` -> `bark` throughout keeps
// `direct -> woof` / `via   -> woof`, rc 0.
#[test]
fn fn_guard_rename_still_applies_across_tracked_consumer_documents() {
    let mut lsp = Lsp::tcl();
    let definer = unique_uri("tcl");
    lsp.open_ready(
        &definer,
        "oo::class create Dog {\n\
         \x20   method speak {} { return \"woof\" }\n\
         \x20   export speak\n\
         }\n",
    );
    let consumer = unique_uri("tcl");
    lsp.open_ready(
        &consumer,
        "set d [Dog new]\n\
         puts [$d speak]\n",
    );

    let result = lsp.rename(&definer, 1, 11, "bark");
    let edits = rename_edits(&result);
    assert!(
        edits.contains_key(&definer),
        "the definer must be edited: {edits:?}"
    );
    assert!(
        edits.contains_key(&consumer),
        "the tracked consumer call site must be edited too: {edits:?}"
    );
    let texts = all_texts(&result);
    assert!(
        texts.iter().filter(|t| *t == "bark").count() >= 3,
        "declaration, export, and the consumer call all rename: {texts:?}"
    );
}

// FP guard: the consumer **never constructs** the class — it is
// handed the instance through a global another file filled in — so it invokes
// no family constructor and sits in no index table.  The edit collector
// and the gate must cover every indexed document, not just ones that
// construct the class, or the declaration moves while `$::handle speak`
// keeps naming a member that no longer exists.
//
// tclsh-proof (8.6.14, the interpreter available in this container), sourcing
// all three files in order:
//   before                       -> woof, rc 0
//   after renaming `speak` -> `bark` in the definer only
//                                -> unknown method "speak": must be bark or
//                                   destroy, at `"$::handle speak"`, rc 1
#[test]
fn fp_rename_refuses_a_consumer_that_never_constructs_the_class() {
    let mut lsp = Lsp::tcl();
    let definer = unique_uri("tcl");
    lsp.open_ready(
        &definer,
        "oo::class create Dog {\n\
         \x20   method speak {} { return \"woof\" }\n\
         \x20   export speak\n\
         }\n",
    );
    // The only constructor call in the workspace lives here.
    let factory = unique_uri("tcl");
    lsp.open_ready(&factory, "set ::handle [Dog new]\n");
    // …and this document only *uses* the handle.  No constructor, no class
    // name, nothing for `documents_invoking_classes` to match.
    let consumer = unique_uri("tcl");
    lsp.open_ready(&consumer, "puts [$::handle speak]\n");

    let err = lsp.rename_error(&definer, 1, 11, "bark");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("not tracked"),
        "the refusal must name the untracked receiver, got {err}",
    );
}

// TP (finding 2): a document whose only stake in the cell is an alias written
// from **another namespace** is visited and rewritten.  A global `proc p {} {
// namespace upvar ::ns v local; … }` declares nothing in `::ns` and writes no
// qualified occurrence, so it is reached only through the index's alias
// table.
//
// Oracle, tclsh 9.0.4 and 8.6.16 identically:
//   before                        -> `p    -> 1`, `cell -> 1`, rc 0
//   declaration renamed, alias left as `namespace upvar ::ns v local`
//                                 -> `can't read "local": no such variable`
//                                    at `"return $local"`, rc 1
//   declaration renamed and the alias's target word rewritten to
//   `namespace upvar ::ns total local`
//                                 -> `p    -> 1`, `cell -> 1`, rc 0
#[test]
fn tp_namespace_variable_rename_reaches_an_alias_in_another_namespace() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(&decl, "namespace eval mypkg {\n    variable version 1\n}\n");
    let aliaser = unique_uri("tcl");
    lsp.open_ready(
        &aliaser,
        "proc show {} {\n\
         \x20   namespace upvar ::mypkg version local\n\
         \x20   return $local\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let result = lsp.rename(&user, 0, 20, "release");
    let edits = rename_edits(&result);
    assert!(
        edits.contains_key(&aliaser),
        "the out-of-namespace aliasing document must be edited: {edits:?}"
    );
    let aliaser_texts: Vec<String> = edits
        .get(&aliaser)
        .into_iter()
        .flatten()
        .map(|e| {
            e.get("newText")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        })
        .collect();
    assert_eq!(
        aliaser_texts,
        vec!["release".to_string()],
        "exactly one edit there — the word naming the cell, not the local \
         alias `local` nor its read: {aliaser_texts:?}"
    );
    let line: i64 = edits
        .get(&aliaser)
        .and_then(|e| e.first())
        .and_then(|e| e.get("range"))
        .and_then(|r| r.get("start"))
        .and_then(|s| s.get("line"))
        .and_then(Value::as_i64)
        .unwrap_or(-1);
    assert_eq!(line, 1, "the edit is on the `namespace upvar` line");
}

// FP guard (finding 2, completeness half): an alias whose *cell* is computed
// (`namespace upvar $ns version local`) names no fixed variable, so no
// candidate scan can find it and no edit can keep it consistent.  The rename
// must refuse rather than move the declaration out from under it.
//
// Oracle, tclsh 9.0.4 and 8.6.16 identically:
//   before                        -> `show -> 1`, `cell -> 1`, rc 0
//   `variable version` renamed to `variable release`, the computed alias
//   necessarily left as written
//                                 -> `can't read "local": no such variable`
//                                    at `"return $local"`, rc 1
#[test]
fn fp_namespace_variable_rename_refuses_beside_a_computed_alias_cell() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(&decl, "namespace eval mypkg {\n    variable version 1\n}\n");
    let aliaser = unique_uri("tcl");
    lsp.open_ready(
        &aliaser,
        "proc show {ns} {\n\
         \x20   namespace upvar $ns version local\n\
         \x20   return $local\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let err = lsp.rename_error(&user, 0, 20, "release");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("computed at run time"),
        "the refusal must say why, got {err}"
    );
}

// FN guard (same): a computed alias cell that provably is *not* this cell —
// its literal tail names a different variable — must not block the rename.
// Refusing on the mere presence of a `namespace upvar $ns … …` anywhere in
// the workspace would make the tier unusable.
#[test]
fn fn_guard_namespace_variable_rename_ignores_a_computed_alias_of_another_cell() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(&decl, "namespace eval mypkg {\n    variable version 1\n}\n");
    let aliaser = unique_uri("tcl");
    lsp.open_ready(
        &aliaser,
        "proc show {ns} {\n\
         \x20   namespace upvar $ns counter local\n\
         \x20   return $local\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts $::mypkg::version\n");

    let result = lsp.rename(&user, 0, 20, "release");
    let edits = rename_edits(&result);
    assert!(
        edits.contains_key(&decl),
        "a computed alias of `counter` says nothing about `version`: {edits:?}"
    );
    assert!(
        !edits.contains_key(&aliaser),
        "and it must not be edited: {edits:?}"
    );
}

// The namespace rename tier.
//
// Renaming a namespace rewrites every *written* spelling of it — the
// `namespace eval` blocks that open it, the qualified names beneath it, the
// `NamespaceName`-role arguments, the import patterns — across every
// document, or refuses with the reason.  Only the namespace's final segment
// moves, which is what makes rooted and relative spellings work out of one
// rule.
//
// tclsh-proof (8.6.14, the interpreter available in this container): the
// before and after programs behave identically.
//   namespace eval ::old {variable v 1; proc p {} {return P}}
//   puts $::old::v ; puts [::old::p]                       -> 1 / P
//   …the same script with `old` spelled `new` throughout   -> 1 / P

// TP — the rename spans documents: the declaring file and the consumer file
// both move.
#[test]
fn tp_namespace_rename_spans_documents() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(
        &decl,
        "namespace eval ::old {\n\
         \x20   variable v 1\n\
         \x20   proc p {} { return P }\n\
         }\n",
    );
    let user = unique_uri("tcl");
    lsp.open_ready(
        &user,
        "namespace children ::old\nputs $::old::v\nputs [::old::p]\n",
    );

    // The cursor is on the `NamespaceName`-role word, which is what makes the
    // request a *namespace* rename rather than a proc one.
    let result = lsp.rename(&user, 0, 21, "new");
    let edits = rename_edits(&result);
    assert!(
        edits.contains_key(&decl) && edits.contains_key(&user),
        "both documents must move: {edits:?}",
    );
    assert_eq!(
        edits.get(&user).map(Vec::len),
        Some(3),
        "the namespace word, the qualified variable, and the call all move: {edits:?}",
    );
    for (uri, es) in &edits {
        for e in es {
            assert_eq!(
                e.get("newText").and_then(Value::as_str),
                Some("new"),
                "only the namespace's own segment is rewritten ({uri}): {e:?}",
            );
        }
    }
}

// TN — a sibling namespace that merely shares the tail is untouched.
#[test]
fn tn_namespace_rename_leaves_a_same_tailed_sibling_alone() {
    let mut lsp = Lsp::tcl();
    let a = unique_uri("tcl");
    lsp.open_ready(&a, "namespace eval ::a::old { proc p {} { return A } }\n");
    let b = unique_uri("tcl");
    lsp.open_ready(&b, "namespace eval ::b::old { proc p {} { return B } }\n");
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "puts [::a::old::p]\n");

    let result = lsp.rename(&user, 0, 12, "new");
    let edits = rename_edits(&result);
    assert!(edits.contains_key(&a), "`::a::old` must move: {edits:?}");
    assert!(
        !edits.contains_key(&b),
        "`::b::old` is a different namespace: {edits:?}",
    );
}

// FP guard — a document holding a rooted name beneath the namespace in a data
// word attributes nothing, so the whole rename refuses rather than leaving
// that word naming a namespace that no longer exists.
#[test]
fn fp_namespace_rename_refuses_an_unattributed_embedded_name() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(&decl, "namespace eval ::old { proc tick {} {} }\n");
    let holder = unique_uri("tcl");
    lsp.open_ready(&holder, "set handlers [list ::old::tick]\n");
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "namespace children ::old\n");

    let err = lsp.rename_error(&user, 0, 21, "new");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("cannot attribute"),
        "the refusal must say why, got {err}",
    );
}

// FP guard — renaming onto a namespace that already exists would merge two
// namespaces into one.
#[test]
fn fp_namespace_rename_refuses_a_collision_with_an_existing_namespace() {
    let mut lsp = Lsp::tcl();
    let decl = unique_uri("tcl");
    lsp.open_ready(&decl, "namespace eval ::old { proc p {} {} }\n");
    let other = unique_uri("tcl");
    lsp.open_ready(&other, "namespace eval ::taken { proc q {} {} }\n");
    let user = unique_uri("tcl");
    lsp.open_ready(&user, "namespace children ::old\n");

    let err = lsp.rename_error(&user, 0, 21, "taken");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("already exists"),
        "the refusal must name the collision, got {err}",
    );
}

// The gate must hold from EVERY trigger position.
//
// The declaration is the one position a real editor's "rename symbol"
// gesture is *least* likely to be used from. Triggering the identical
// rename from the untracked call site the gate exists for, or from the
// `export` bareword, must refuse too — not return a live WorkspaceEdit
// rewriting only the declaration and the export word.
//
// Applying that edit and running the file (tclsh 9.0.4 and 8.6.16, byte
// identical, rc=1):
//
//   unknown method "X": must be Get, GetX, Y, Z or destroy
//       while executing
//   "$args X"
//
// at the copy-constructor's own dispatch.  Every position that names the same
// member must reach the same verdict.

/// The idx-79 hazard shape, shared by the trigger-position tests.
///
/// Line/column map (0-based):
///   5  col 27 — the `X` inside `[$other X]`   (untracked call site)
///   10 col 11 — the `X` of `method X`          (declaration)
///   12 col 11 — the `X` in `export X Get`      (export bareword)
const IDX79_HAZARD: &str = "oo::class create Vector3d {\n\
     \x20   variable _x _y\n\
     \x20   constructor {args} {\n\
     \x20       if {[llength $args] == 1} {\n\
     \x20           set other [lindex $args 0]\n\
     \x20           set _x [$other X]\n\
     \x20       } else {\n\
     \x20           lassign $args _x _y\n\
     \x20       }\n\
     \x20   }\n\
     \x20   method X {} { return $_x }\n\
     \x20   method Get {} { return \"$_x $_y\" }\n\
     \x20   export X Get\n\
     }\n";

#[test]
fn fp_rename_refuses_the_untracked_receiver_from_the_call_site_trigger() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, IDX79_HAZARD);
    // Cursor on the `X` of `[$other X]` — the dispatch itself.
    let err = lsp.rename_error(&uri, 5, 27, "GetX");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("not tracked"),
        "renaming from the untracked call site must refuse with the reason, got {err}"
    );
}

#[test]
fn fp_rename_refuses_the_untracked_receiver_from_the_export_bareword_trigger() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, IDX79_HAZARD);
    // Cursor on the `X` of `export X Get`.
    let err = lsp.rename_error(&uri, 12, 11, "GetX");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("not tracked"),
        "renaming from the export bareword must refuse with the reason, got {err}"
    );
}

#[test]
fn fp_rename_refuses_the_untracked_receiver_from_the_declaration_trigger() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, IDX79_HAZARD);
    let err = lsp.rename_error(&uri, 10, 11, "GetX");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("not tracked"),
        "renaming from the declaration must refuse with the reason, got {err}"
    );
}

/// The invariant itself, stated once: for one hazardous member, no trigger
/// position may answer with edits.  A gate reachable from only some of the
/// symbol's occurrences is not a gate — this is the test that fails if a
/// future tier is added that bypasses it.
#[test]
fn fp_rename_verdict_is_the_same_from_every_occurrence_of_a_hazardous_member() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, IDX79_HAZARD);
    for (line, ch, what) in [
        (5u32, 27u32, "the untracked `[$other X]` call site"),
        (10, 11, "the `method X` declaration"),
        (12, 11, "the `export X Get` bareword"),
    ] {
        // `rename_error` is the only way to read this: a refusal travels as a
        // JSON-RPC *error*, and the plain `rename` helper panics on one.  That
        // asymmetry is the point — a refusal must never be mistakable for an
        // ordinary empty answer.
        let err = lsp.rename_error(&uri, line, ch, "GetX");
        assert!(
            !err.is_null(),
            "{what} must answer a refusal, not an edit set"
        );
        assert_eq!(
            err.get("code").and_then(Value::as_i64),
            Some(-32600),
            "{what}: the refusal must be an invalid-request error: {err}"
        );
    }
}

/// TN control, the other half of the invariant: with every receiver tracked
/// the rename succeeds from all four trigger shapes, and each answer rewrites
/// the declaration, the `my` dispatch, the `$obj` dispatch and the export
/// word together.
///
/// Oracle (9.0.4 / 8.6.16, before and after applying the complete edit):
/// `1` — the renamed class still runs.
#[test]
fn fn_guard_a_fully_tracked_member_renames_from_every_trigger_position() {
    let source = "oo::class create Vector3d {\n\
         \x20   method X {} { return 1 }\n\
         \x20   method Get {} { return [my X] }\n\
         \x20   export X Get\n\
         }\n\
         set v [Vector3d new]\n\
         puts [$v X]\n";
    for (line, ch, what) in [
        (1u32, 11u32, "the `method X` declaration"),
        (2, 31, "the `[my X]` dispatch"),
        (3, 11, "the `export X Get` bareword"),
        (6, 9, "the tracked `[$v X]` call site"),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, source);
        let result = lsp.rename(&uri, line, ch, "GetX");
        let texts = all_texts(&result);
        assert!(
            texts.iter().filter(|t| *t == "GetX").count() >= 4,
            "{what}: declaration + `my` + `$obj` + export must all rename, got {texts:?}"
        );
    }
}

// -- the collision gate must not fire when there is nothing to collide with --

/// Reported from `CLion` against exactly this buffer: renaming `a` to `b` was
/// refused with "`::b` is already declared in this workspace", in a workspace
/// whose only Tcl file is the three lines below and which contains no `b` at
/// all.
///
/// The gate is right to refuse a rename that would merge two live namespace
/// cells. It is wrong whenever the target cell does not exist, and a global
/// `set` is the most ordinary shape there is, so this is the case that has to
/// hold before any of the subtler ones mean anything.
#[test]
fn a_global_variable_renames_when_the_target_cell_is_free() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set a 1\nincr a\nputs \"$a\"\n");
    let result = lsp.rename(&uri, 0, 4, "b");
    assert!(
        !result.is_null(),
        "renaming `a` to `b` should produce edits, got null",
    );
    let texts = all_texts(&result);
    assert_eq!(
        texts,
        vec!["b".to_owned(), "b".to_owned(), "$b".to_owned()],
        "the two commands and the substitution should all be rewritten",
    );
}

/// The same rename, after the buffer has already held `b` once.
///
/// This is the shape the `CLion` report is most likely to be: rename `a` to `b`,
/// undo it, rename again. If the workspace index still carries the `::b` it
/// saw between the two edits, the collision gate refuses a rename whose target
/// cell is not live in any current document.
#[test]
fn a_variable_renames_again_after_the_first_rename_was_undone() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set a 1\nincr a\nputs \"$a\"\n");
    // The editor applies the rename...
    lsp.replace_document(&uri, 2, "set b 1\nincr b\nputs \"$b\"\n");
    lsp.await_diagnostics(&uri);
    // ...and the user undoes it.
    lsp.replace_document(&uri, 3, "set a 1\nincr a\nputs \"$a\"\n");
    lsp.await_diagnostics(&uri);
    let result = lsp.rename(&uri, 0, 4, "b");
    assert!(
        !result.is_null(),
        "`::b` is not declared in any live document, so the rename must proceed",
    );
}

/// And when the gate does fire, the refusal says *where*.
///
/// "`::b` is already declared in this workspace" is a claim the editor cannot
/// check. The workspace the gate reads spans every scanned folder, not the
/// files the user has in mind, so a refusal that names no document leaves
/// disbelief as the only available response.
#[test]
fn a_refused_rename_names_the_document_it_collided_with() {
    let mut lsp = Lsp::tcl();
    let mine = unique_uri("tcl");
    let theirs = unique_uri("tcl");
    lsp.open_ready(&mine, "set a 1\nputs \"$a\"\n");
    lsp.open_ready(&theirs, "set b 1\nputs \"$b\"\n");

    let error = lsp.rename_error(&mine, 0, 4, "b");
    let message = error["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("is already declared in"),
        "the collision gate must fire — `::b` is live in the sibling: {error}",
    );
    assert!(
        message.contains(theirs.as_str()),
        "and must name the document holding it, so the claim can be checked: {message}",
    );
    assert!(
        !message.contains("in this workspace,"),
        "the unfalsifiable phrasing must be gone: {message}",
    );
}

// #2611: an export-derived ensemble reaches `work` only through the
// `namespace export` patterns in force at the call. A glob names no proc, so
// rename leaves it alone; the new name must still match one of them.
//
// Oracle (8.6.18 / 9.0.5 / 9.1.0): after `work` -> `job` under `wo*`,
// `tool job` fails with `unknown subcommand "job": namespace ::tool does not
// export any commands`; `work` -> `worker` and the literal `export work`
// rewritten to `export job` both still print 1.

const EXPORT_GLOB_SRC: &str = "namespace eval tool {\n    proc work {args} { return 1 }\n    namespace export wo*\n    namespace ensemble create\n}\nputs [tool work]\n";

fn edit_starts(result: &Value, uri: &str) -> std::collections::BTreeSet<(i64, i64)> {
    rename_edits(result)
        .get(uri)
        .into_iter()
        .flatten()
        .map(|e| {
            (
                e["range"]["start"]["line"].as_i64().unwrap(),
                e["range"]["start"]["character"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn fp_rename_refuses_a_name_the_ensemble_export_glob_no_longer_admits_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, EXPORT_GLOB_SRC);
    let err = lsp.rename_error(&uri, 1, 9, "job");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("namespace export wo*") && message.contains("`job`"),
        "the refusal must name the pattern and the new name, got {err}"
    );
}

#[test]
fn tp_rename_keeps_a_name_the_ensemble_export_glob_still_admits_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, EXPORT_GLOB_SRC);
    let result = lsp.rename(&uri, 1, 9, "worker");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (5, 11)]),
        "{result:?}"
    );
}

#[test]
fn tp_rename_rewrites_a_literal_ensemble_export_with_the_proc_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &EXPORT_GLOB_SRC.replace("wo*", "work"));
    let result = lsp.rename(&uri, 1, 9, "job");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (2, 21), (5, 11)]),
        "{result:?}"
    );
}

// The patterns in force at a call follow load order, not byte offset: the
// whole file loads before `main` runs, so a top-level `-clear` written below
// `main` has already revoked the literal `namespace export work` when the
// call runs. A top-level call written above the `-clear` still sees it.
//
// Oracle (8.6.18 / 9.0.5 / 9.1.0): every program prints `w`. After `work` ->
// `job` (literal export and call renamed too) the body call fails with
// `unknown subcommand "job": namespace ::tool does not export any commands`,
// while `work` -> `worker` and the top-level call still print `w`.

const EXPORT_CLEARED_LATER_SRC: &str = "namespace eval tool {\n    proc work {} { return w }\n    namespace export work\n    namespace ensemble create\n}\nproc main {} { tool work }\nnamespace eval tool { namespace export -clear; namespace export wo* }\nputs [main]\n";

const EXPORT_CLEARED_AFTER_CALL_SRC: &str = "namespace eval tool {\n    proc work {} { return w }\n    namespace export work\n    namespace ensemble create\n}\nputs [tool work]\nnamespace eval tool { namespace export -clear; namespace export wo* }\n";

#[test]
fn fp_rename_refuses_after_a_later_clear_leaves_only_the_glob_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, EXPORT_CLEARED_LATER_SRC);
    let err = lsp.rename_error(&uri, 1, 9, "job");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("namespace export wo*") && message.contains("`job`"),
        "the refusal must name the pattern and the new name, got {err}"
    );
}

#[test]
fn tp_rename_the_glob_admits_after_a_later_clear_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, EXPORT_CLEARED_LATER_SRC);
    let result = lsp.rename(&uri, 1, 9, "worker");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (2, 21), (5, 20)]),
        "{result:?}"
    );
}

#[test]
fn tn_a_call_that_runs_before_the_clear_still_renames_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, EXPORT_CLEARED_AFTER_CALL_SRC);
    let result = lsp.rename(&uri, 1, 9, "job");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (2, 21), (5, 11)]),
        "{result:?}"
    );
}

// The `-clear wo*` at load level runs before `main`'s body, so the body's
// `namespace export *` is still in force at `tool work`. tclsh 8.5.19,
// 8.6.18, 9.0.5 and 9.1.0 print `1` before and after `work` -> `job`; without
// the body's export the renamed call fails with `unknown subcommand "job"`.
const BODY_EXPORT_AFTER_CLEAR_SRC: &str = "namespace eval tool {\n    proc work {} { return 1 }\n    namespace export wo*\n    namespace ensemble create\n}\nproc main {} { namespace eval tool { namespace export * }; tool work }\nnamespace eval tool { namespace export -clear wo* }\nputs [main]\n";

const NO_BODY_EXPORT_AFTER_CLEAR_SRC: &str = "namespace eval tool {\n    proc work {} { return 1 }\n    namespace export wo*\n    namespace ensemble create\n}\nproc main {} { tool work }\nnamespace eval tool { namespace export -clear wo* }\nputs [main]\n";

#[test]
fn tn_a_body_export_outlives_a_later_top_level_clear_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, BODY_EXPORT_AFTER_CLEAR_SRC);
    let result = lsp.rename(&uri, 1, 9, "job");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (5, 64)]),
        "{result:?}"
    );
}

#[test]
fn fp_rename_refuses_without_the_body_export_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, NO_BODY_EXPORT_AFTER_CLEAR_SRC);
    let err = lsp.rename_error(&uri, 1, 9, "job");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("namespace export wo*") && message.contains("`job`"),
        "the refusal must name the pattern and the new name, got {err}"
    );
}

const UNCALLED_WIDEN_SRC: &str = "namespace eval tool {\n    proc work {} { return 1 }\n    namespace export wo*\n    namespace ensemble create\n}\nproc widen {} { namespace eval tool { namespace export * } }\nputs [tool work]\n";

const UNCALLED_BODY_CLEAR_SRC: &str = "namespace eval tool {\n    proc work {} { return 1 }\n    namespace export *\n    namespace ensemble create\n}\nproc unused {} { namespace eval tool { namespace export -clear wo* } }\nputs [tool work]\n";

fn assert_refuses_naming_wo(lsp: &mut Lsp, uri: &str) {
    let err = lsp.rename_error(uri, 1, 9, "job");
    let message = err
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(
        message.contains("namespace export wo*") && message.contains("`job`"),
        "the refusal must name the pattern and the new name, got {err}"
    );
}

/// An export in a proc that is never called proves nothing: tclsh 8.5.19 to
/// 9.1.0 print `1`, then fail the renamed `tool job` with `unknown subcommand
/// "job"`, since only `wo*` ran.  `worker` still matches `wo*`.
#[test]
fn fp_rename_refuses_when_only_an_uncalled_body_widens_the_exports_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, UNCALLED_WIDEN_SRC);
    assert_refuses_naming_wo(&mut lsp, &uri);
    let result = lsp.rename(&uri, 1, 9, "worker");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (6, 11)]),
        "{result:?}"
    );
}

/// Under a top-level `*`, a `-clear wo*` in a proc that is never called may
/// still run before the call: once it does, tclsh 8.5.19 to 9.1.0 fail the
/// renamed `tool job` with `unknown subcommand "job"`, so `job` stays
/// refused.  `worker` survives either way.
#[test]
fn fp_rename_refuses_while_an_uncalled_body_may_clear_the_exports_2611() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, UNCALLED_BODY_CLEAR_SRC);
    assert_refuses_naming_wo(&mut lsp, &uri);
    let result = lsp.rename(&uri, 1, 9, "worker");
    assert_eq!(
        edit_starts(&result, &uri),
        std::collections::BTreeSet::from([(1, 9), (6, 11)]),
        "{result:?}"
    );
}

/// The files of `docs` (`uri`, `source`) after `result`'s edits.
fn renamed_files(result: &Value, docs: &[(&str, &str)]) -> Vec<String> {
    let edits = rename_edits(result);
    docs.iter()
        .map(|(uri, source)| {
            let mut edits = edits.get(*uri).cloned().unwrap_or_default();
            edits.sort_by_key(|edit| {
                let start = &edit["range"]["start"];
                std::cmp::Reverse((start["line"].as_u64(), start["character"].as_u64()))
            });
            edits.iter().fold((*source).to_owned(), |text, edit| {
                apply_edit(
                    &text,
                    &edit["range"],
                    edit["newText"].as_str().expect("text"),
                )
            })
        })
        .collect()
}

// One declaration defines a command in each namespace its file is sourced
// into. tclsh 8.6 and 9.1 print `1` twice before and after the rename.
#[test]
fn rename_from_any_caller_of_a_file_sourced_twice_3264() {
    let root = std::env::temp_dir().join(format!("tcl-lsp-rename-3264-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("workspace");
    let lib_text = "proc helper {} {return 1}\nproc other {} {helper}\n";
    let main_text = "namespace eval ::x {source lib.tcl}\nnamespace eval ::y {source lib.tcl}\nputs [::x::helper]\nputs [::y::helper]\n";
    let lib = root.join("lib.tcl");
    let main = root.join("main.tcl");
    std::fs::write(&lib, lib_text).expect("library");
    std::fs::write(&main, main_text).expect("main file");
    let lib = format!("file://{}", lib.display());
    let main = format!("file://{}", main.display());

    let mut lsp = Lsp::at_workspace_root(&root);
    lsp.open_ready(&lib, lib_text);
    lsp.open_ready(&main, main_text);
    let docs = [(lib.as_str(), lib_text), (main.as_str(), main_text)];
    let expected = docs.map(|(_, text)| text.replace("helper", "fresh"));
    for (uri, line, character) in [(&lib, 0, 6), (&main, 2, 12), (&main, 3, 12)] {
        let result = lsp.rename(uri, line, character, "fresh");
        assert_eq!(
            renamed_files(&result, &docs),
            expected,
            "{uri}:{line}: {result}"
        );
    }

    // `::y` has the new name already, so the declaration cannot take it.
    let other = unique_uri("tcl");
    lsp.open_ready(&other, "proc ::y::taken {} {return 2}\n");
    let refusal = lsp.rename_error(&lib, 0, 6, "taken").to_string();
    assert!(refusal.contains("`::y::taken` already exists"), "{refusal}");
    std::fs::remove_dir_all(&root).ok();
}

// A pack says which word of its command is a script, whether the file is open
// or on disk, and at the top level as in a procedure.
#[test]
fn rename_and_references_enter_a_pack_commands_body_3263() {
    let declaring_text = "namespace eval ::pkg { variable version 1; proc helper {} {} }\n";
    let calling_text = "custom {puts $::pkg::version; ::pkg::helper}\nproc p {} {custom {puts $::pkg::version; ::pkg::helper}}\n";
    for open in [true, false] {
        let root =
            std::env::temp_dir().join(format!("tcl-lsp-rename-3263-{}-{open}", std::process::id()));
        std::fs::create_dir_all(root.join(".tcl-lsp")).expect("workspace");
        std::fs::write(
            root.join(".tcl-lsp/mylib.tclspec"),
            "speclib mylib 1.0 {\n    command custom {\n        arity 1\n        arg 0 -role Body\n    }\n}\n",
        )
        .expect("pack");
        let declaring = root.join("a.tcl");
        let calling = root.join("b.tcl");
        std::fs::write(&declaring, declaring_text).expect("declaring file");
        std::fs::write(&calling, calling_text).expect("calling file");
        let declaring = format!("file://{}", declaring.display());
        let calling = format!("file://{}", calling.display());

        let mut lsp = Lsp::at_workspace_root(&root);
        lsp.open_ready(&declaring, declaring_text);
        if open {
            lsp.open_ready(&calling, calling_text);
        }
        let docs = [
            (declaring.as_str(), declaring_text),
            (calling.as_str(), calling_text),
        ];
        // The first rename comes while the pack may still be loading.
        for (name, character) in [("version", 34), ("helper", 49)] {
            let result = lsp.rename(&declaring, 0, character, "fresh");
            assert_eq!(
                renamed_files(&result, &docs),
                docs.map(|(_, text)| text.replace(name, "fresh")),
                "open {open}, {name}: {result}"
            );
        }
        let deadline =
            std::time::Instant::now() + scaled_timeout(std::time::Duration::from_secs(30));
        for character in [34, 49] {
            loop {
                let found = lsp.references(&declaring, 0, character, true);
                let in_calling = found
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|location| location["uri"] == calling.as_str())
                    .count();
                if in_calling == 2 {
                    break;
                }
                assert!(std::time::Instant::now() < deadline, "open {open}: {found}");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        std::fs::remove_dir_all(&root).ok();
    }
}

// Each rename comes right after an edit of the other file that moves its
// sites, before the shared index holds them. tclsh 8.6 and 9.1 print `11`
// before and after the rename.
#[test]
fn rename_through_an_ensemble_right_after_an_edit_elsewhere() {
    let lib_text = "namespace eval e {\n    namespace export helper w\n    namespace ensemble create\n    proc helper {} {return 1}\n    proc w {} {e helper}\n}\n";
    let main_text = "puts [e helper][e w]\n";
    let mut lsp = Lsp::tcl();
    for (renamed, line, column) in [("lib", 3, 10), ("lib", 4, 18), ("main", 0, 9)] {
        let lib = unique_uri("tcl");
        let main = unique_uri("tcl");
        lsp.open_ready(&lib, lib_text);
        lsp.open_ready(&main, main_text);
        for version in 2..12_u8 {
            let moved = "# moved\n".repeat(version.into());
            let (mut lib_now, mut main_now) = (lib_text.to_owned(), main_text.to_owned());
            let cursor = if renamed == "lib" {
                main_now.insert_str(0, &moved);
                lsp.change_document(&main, version.into(), json!([{ "text": main_now }]));
                &lib
            } else {
                lib_now.insert_str(0, &moved);
                lsp.change_document(&lib, version.into(), json!([{ "text": lib_now }]));
                &main
            };
            let result = lsp.rename(cursor, line, column, "fresh");
            let docs = [(lib.as_str(), &*lib_now), (main.as_str(), &*main_now)];
            assert_eq!(
                renamed_files(&result, &docs),
                docs.map(|(_, text)| text.replace("helper", "fresh")),
                "{renamed} {line}:{column}, edit {version}: {result}"
            );
        }
        lsp.close_document(&lib);
        lsp.close_document(&main);
    }
}

// The declaration says `$n`, so the list word is what names the command. From
// another file the rename is refused, since a call alone cannot change.
#[test]
fn a_command_a_loop_names_renames_with_its_list_word() {
    let lib_text = "foreach n {p1 p2} {proc $n {} {return hit}}\nputs [p1][p2]\n";
    let main_text = "puts [p1][p2]\n";
    let mut lsp = Lsp::tcl();
    let (lib, main) = (unique_uri("tcl"), unique_uri("tcl"));
    lsp.open_ready(&lib, lib_text);
    lsp.open_ready(&main, main_text);
    let docs = [(lib.as_str(), lib_text), (main.as_str(), main_text)];
    let result = lsp.rename(&lib, 1, 7, "fresh");
    assert_eq!(
        renamed_files(&result, &docs),
        docs.map(|(_, text)| text.replace("p1", "fresh")),
        "{result}"
    );
    let refusal = lsp.rename_error(&main, 0, 7, "fresh").to_string();
    assert!(refusal.contains("computed name"), "{refusal}");
}

/// One definition in a loop over namespaces makes a command in each, so a
/// rename would leave the calls of the others with the old name.
#[test]
fn a_loop_over_namespaces_refuses_the_rename_3539() {
    let mut lsp = Lsp::tcl();
    let source = "foreach n {a b} {namespace eval $n {proc work {} {return hit}; proc go {} {work}}}\nputs [a::work][b::work][a::go]\n";
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, source);
    for (line, ch) in [(0, 42), (1, 9)] {
        let refusal = lsp.rename_error(&uri, line, ch, "fresh").to_string();
        assert!(refusal.contains("each of them"), "{refusal}");
    }
    let caller = unique_uri("tcl");
    lsp.open_ready(&caller, "puts [a::work]\n");
    let refusal = lsp.rename_error(&caller, 0, 9, "fresh").to_string();
    assert!(refusal.contains("each of them"), "{refusal}");
    lsp.close_document(&caller);
    lsp.close_document(&uri);

    let calls = "namespace eval a {proc work {} {}}\nnamespace eval b {proc work {} {}}\nforeach n {a b} {if 1 {namespace eval $n {work}}}\n";
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, calls);
    let refusal = lsp.rename_error(&uri, 0, 24, "fresh").to_string();
    assert!(refusal.contains("each of them"), "{refusal}");
    lsp.close_document(&uri);

    let once = "foreach n {a} {namespace eval $n {proc work {} {return hit}}}\nputs [a::work]\n";
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, once);
    let edits = rename_edits(&lsp.rename(&uri, 1, 9, "fresh"));
    assert_eq!(edits.values().map(Vec::len).sum::<usize>(), 2, "{edits:?}");
}

// `$n` is the whole name, so each list word keeps a command of its own even
// where the names end alike. `${n}::work` gives all of them one last name.
#[test]
fn commands_a_loop_names_in_several_namespaces_rename_apart() {
    let spaces = "namespace eval a {}\nnamespace eval b {}\n";
    let mut lsp = Lsp::tcl();
    for (var, word) in [
        ("n", "$n"),
        ("::n", "$::n"),
        ("::a::n", "${::a::n}"),
        ("n", "::$n"),
    ] {
        let listed = format!(
            "{spaces}foreach {var} {{a::work b::work}} {{proc {word} {{}} {{return hit}}}}\nputs [a::work][b::work]\n"
        );
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &listed);
        let result = lsp.rename(&uri, 3, 10, "fresh");
        assert_eq!(
            renamed_files(&result, &[(uri.as_str(), listed.as_str())]),
            [listed.replace("a::work", "a::fresh")],
            "{var}: {result}"
        );
        lsp.close_document(&uri);
    }

    let prefixed = format!(
        "{spaces}foreach n {{a b}} {{proc ${{n}}::work {{}} {{return hit}}}}\nputs [a::work][b::work]\n"
    );
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, &prefixed);
    let refusal = lsp.rename_error(&uri, 3, 10, "fresh").to_string();
    assert!(refusal.contains("would not give the new name"), "{refusal}");
}
