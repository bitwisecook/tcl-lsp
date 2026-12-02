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

#[tokio::test]
async fn dynamic_oo_define_targets_never_corrupt_the_document_symbol_tree_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against clay.tcl's
    // `current_class`-based Ensemble DSL: two lexically unrelated procs each
    // write `oo::define $class method ...` with a same-named local `class`,
    // each adding their own method. Before the fix, both calls computed the
    // identical raw-text key `$class`, so the second `oo::define` merged its
    // method into the first's `ClassDef` (and vice versa via the
    // dual-registration into the scope tree) — producing a document symbol
    // whose child method range sat outside its own parent's, a
    // self-contradictory structure checkable from the response alone.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///dynclass.tcl",
        "proc addFoo {} {\n    set class ::A\n    oo::define $class method foo {} { return foo }\n}\n\
         proc addBar {} {\n    set class ::B\n    oo::define $class method bar {} { return bar }\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///dynclass.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    let sym_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///dynclass.tcl"}}}"#;
    writer.write_all(frame(sym_req).as_bytes()).await.unwrap();
    let sym_resp = read_until_id(&mut reader, &mut writer, "\"id\":12")
        .await
        .expect("documentSymbol response");
    let parsed: serde_json::Value =
        serde_json::from_str(&sym_resp).expect("valid JSON documentSymbol response");
    let symbols = parsed["result"].as_array().cloned().unwrap_or_default();
    assert_symbol_ranges_well_nested(&symbols, "");

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn dynamic_namespace_eval_targets_never_cross_resolve_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against irc.tcl's
    // per-connection `namespace eval $name { … }` idiom: two lexically
    // unrelated procs each open a dynamic namespace with a same-named local
    // `name`, each defining their own `helper`. Before the fix both blocks'
    // scope shared the literal text `$name`, so a call inside one script
    // could resolve to the *other* proc's unrelated `helper`.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///dynns.tcl",
        "proc setupA {} {\n    set name connA\n    namespace eval $name {\n        proc helper {} { return A }\n    }\n}\n\
         proc setupB {} {\n    set name connB\n    namespace eval $name {\n        proc helper {} { return B }\n        helper\n    }\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///dynns.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // The `helper` call on line 10 (`        helper`), inside setupB's own
    // dynamic namespace body.
    let def_req = r#"{"jsonrpc":"2.0","id":13,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///dynns.tcl"},"position":{"line":10,"character":10}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":13")
        .await
        .expect("definition response");
    // setupB's own `helper` is declared on line 9, not setupA's on line 3.
    assert!(
        def_resp.contains(r#""line":9"#),
        "the call inside setupB's dynamic namespace must resolve to its \
         own helper on line 9, not setupA's on line 3: {def_resp}",
    );
    assert!(
        !def_resp.contains(r#""line":3"#),
        "must never cross-resolve into the other dynamic namespace's helper: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn interp_handle_eval_isolates_from_a_sibling_interpreter_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against
    // docstrip_util.tcl: `NAME eval { … }` (the interpreter's own object
    // command, `interp create sandbox` binds `sandbox` itself as a callable
    // command) is the far more common real-world spelling of `interp eval
    // NAME { … }`, but was only ever recognised in the literal `interp eval`
    // form — the handle form's body was neither isolated nor walked, so a
    // call inside it fell back to a scope-blind, file-wide "any proc
    // anywhere with this bare name" match. With two separate interpreters
    // each defining their own `helper` — one via literal `interp eval`, one
    // via the handle form — a call inside the handle-form script must
    // resolve to *its own* interpreter's helper, never the other's.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///twointerp.tcl",
        "interp create sandboxA\ninterp create sandboxB\n\
         interp eval sandboxA { proc helper {} { return A } }\n\
         sandboxB eval {\n    proc helper {} { return B }\n    helper\n}\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///twointerp.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // The `helper` call on line 5 (`    helper`), inside sandboxB's own
    // script.
    let def_req = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///twointerp.tcl"},"position":{"line":5,"character":5}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":11")
        .await
        .expect("definition response");
    // sandboxB's own `helper` is declared on line 4, not sandboxA's on
    // line 2.
    assert!(
        def_resp.contains(r#""line":4"#),
        "the call inside sandboxB's script must resolve to sandboxB's own \
         helper on line 4, not sandboxA's on line 2: {def_resp}",
    );
    assert!(
        !def_resp.contains(r#""line":2"#),
        "must never cross-resolve into the other interpreter's helper: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn qualified_namespace_var_definition_resolves_from_anywhere_in_the_file_e2e() {
    crate::install();
    // Regression for a bug found by differential audit against tcllib's
    // defer.tcl (`$::defer::idVar`) / uri.tcl: a fully `::`-qualified
    // variable reference never resolved at all — `lookup_var_in_scope_chain`
    // only special-cased bare names; a qualified name fell through to a
    // literal scope-chain key match that could never hit, since `VarDef`
    // entries are keyed by their bare name inside the namespace's own scope,
    // not by the fully qualified string. Both hover and go-to-definition
    // share that one resolver, so both must pick up the fix.
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///qualvar.tcl",
        "namespace eval ::simple {\n    variable v \"hello\"\n}\nputs $::simple::v\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///qualvar.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );

    // Cursor on `v` inside `$::simple::v` (line 3, char 16).
    let def_req = r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///qualvar.tcl"},"position":{"line":3,"character":16}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":9")
        .await
        .expect("definition response");
    // `v` is declared on line 1 (`    variable v "hello"`), character 13.
    assert!(
        def_resp.contains(r#""line":1"#) && def_resp.contains(r#""character":13"#),
        "a fully-qualified $::simple::v must resolve to the namespace's \
         `variable v` declaration on line 1: {def_resp}",
    );

    let hover_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///qualvar.tcl"},"position":{"line":3,"character":16}}}"#;
    writer.write_all(frame(hover_req).as_bytes()).await.unwrap();
    let hover_resp = read_until_id(&mut reader, &mut writer, "\"id\":10")
        .await
        .expect("hover response");
    assert!(
        hover_resp.contains("Variable"),
        "hover must also resolve the qualified variable, sharing the same \
         resolver as go-to-definition: {hover_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

#[tokio::test]
async fn apply_lambda_param_definition_resolves_to_name_for_second_param_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    // `apply {{a b} {...}} args...` — an inline lambda; the 3rd
    // `param_name_spans` call site the same bug affected. Must be a
    // top-level statement: `apply` is only specially recognised as the head
    // of its own command, not nested inside another command substitution
    // (e.g. `puts [apply ...]` walks `{a b}` as an ordinary nested command
    // instead, per the existing `apply {dir {...}}`-style tests).
    did_open(
        &mut writer,
        "file:///apply.tcl",
        "apply {{a b} {return $b}} 1 2\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///apply.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    // `$b` usage is at line 0, character 22 (after `$`, inside the lambda body).
    let req = r#"{"jsonrpc":"2.0","id":6,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///apply.tcl"},"position":{"line":0,"character":22}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":6")
        .await
        .expect("definition response");
    // `b` is declared at character 10 (`apply {{a b} ...`, 0-based).
    assert!(
        resp.contains(r#""character":10"#),
        "lambda's 2nd param 'b' must resolve to its own name (char 10): {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: `rename OLD NEW` must not treat either argument as unconditionally
/// dynamic (no binding recorded) just because it contains `$`/`[`, when the
/// value is a compile-time constant. `set old ::foo_impl; rename $old
/// ::foo` is the simplest such case; go-to-definition on the resulting
/// `::foo` call must not return an empty result.
#[tokio::test]
async fn dynamic_but_resolvable_rename_definition_follows_the_move_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///rename.tcl",
        "proc ::foo_impl {} { return \"impl body\" }\nset old ::foo_impl\nrename $old ::foo\nputs [::foo]\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///rename.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    // `::foo` in `puts [::foo]` (line 3, char 7) — reached only through a
    // dynamic-but-constant-foldable `rename $old ::foo`.
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///rename.tcl"},"position":{"line":3,"character":7}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    assert!(
        !resp.contains(r#""result":[]"#) && !resp.contains(r#""result":null"#),
        "definition through a resolvable dynamic rename must not be empty: {resp}",
    );
    assert!(
        resp.contains(r#""line":0"#),
        "must resolve to ::foo_impl's declaration on line 0: {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TN: a rename argument that is
/// dynamic and genuinely unresolvable (piped through `gets`, never a
/// tracked compile-time constant) must still abstain — no false
/// go-to-definition claim.
#[tokio::test]
async fn genuinely_dynamic_rename_still_abstains_from_definition_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///rename_dynamic.tcl",
        "proc ::foo_impl {} { return \"impl body\" }\nset old [gets stdin]\nrename $old ::foo\nputs [::foo]\n",
    )
    .await;
    assert!(
        await_analysed(&mut reader, &mut writer, &["file:///rename_dynamic.tcl"]).await,
        "server never published diagnostics for the opened document(s)",
    );
    let req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///rename_dynamic.tcl"},"position":{"line":3,"character":7}}}"#;
    writer.write_all(frame(req).as_bytes()).await.unwrap();
    let resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    assert!(
        resp.contains(r#""result":[]"#) || resp.contains(r#""result":null"#),
        "definition through a genuinely-dynamic rename must abstain, not guess: {resp}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// FP: `namespace eval $ns [list namespace unknown
/// $handler]` (the tcllib `namespacex::hook::Set` idiom) installs a
/// per-namespace unknown-command handler, but the `[...]` body is a
/// `Cmd`-kind token — the analyser's body walk must not skip it just
/// because it isn't a literal `{...}`, or a call the handler chain
/// resolves at runtime draws a false W123.
#[tokio::test]
async fn list_wrapped_namespace_unknown_installer_suppresses_w123_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///nsunknown.tcl",
        "proc handler {args} { puts $args }\nnamespace eval ::target [list namespace unknown handler]\nmystery_cmd 1\n",
    )
    .await;
    let diags = current_published_codes(
        &mut reader,
        &mut writer,
        "file:///nsunknown.tcl",
        1,
        &source,
    )
    .await
    .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W123"),
        "a resolvable list-wrapped namespace-unknown installer must suppress W123: {diags}",
    );
    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// FP/TP: a bareword call to a sibling `TclOO`
/// method/classmethod/property inside another method's body only
/// actually dispatches when `oo::Helpers::link` exposed it that way;
/// `lookup_class_member`/`class_member_hover_text` must not match
/// unconditionally. `link foo` (constructor) makes `foo` genuinely
/// bareword-callable; without it, the call errors "invalid command
/// name" in real tclsh and go-to-definition/hover must abstain, not
/// guess.
// `rename::method_target_with_access`'s class-body fallback must apply the
// same gate `definition::lookup_class_member` does: the cursor must be on
// the member's own declaration name, or on a bareword `link` really made
// callable. Without that gate the fallback fires on any member-name-shaped
// word inside a class body span — receiver-less, link-gate-less — handing
// an un-linked bareword like `foo` to `cross_file_method_definition`,
// whose answer then depends on hash iteration order (non-deterministic).
#[tokio::test]
async fn class_member_bareword_call_requires_link_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    did_open(
        &mut writer,
        "file:///link.tcl",
        "# tcl-dialect: tcl9.0\noo::class create Widget {\n    method foo {x} { return \"foo-called:$x\" }\n    method bar {} { return [foo 42] }\n}\n",
    )
    .await;
    // tclsh 8.6.18 has no `link` (oo::Helpers::link is 9.0+), so both
    // documents are pinned to tcl9.0. `foo` inside `bar`'s body —
    // line 3, char 28 lands on the `f` of `foo`.
    let def_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///link.tcl"},"position":{"line":3,"character":28}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":2")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""result":[]"#) || def_resp.contains(r#""result":null"#),
        "un-linked bareword sibling call must abstain from definition: {def_resp}",
    );
    let hover_req = r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///link.tcl"},"position":{"line":3,"character":28}}}"#;
    writer.write_all(frame(hover_req).as_bytes()).await.unwrap();
    let hover_resp = read_until_id(&mut reader, &mut writer, "\"id\":3")
        .await
        .expect("hover response");
    assert!(
        hover_resp.contains(r#""result":null"#),
        "un-linked bareword sibling call must abstain from hover: {hover_resp}",
    );

    did_open(
        &mut writer,
        "file:///link2.tcl",
        "# tcl-dialect: tcl9.0\noo::class create Widget {\n    constructor {} { link foo }\n    method foo {x} { return \"foo-called:$x\" }\n    method bar {} { return [foo 42] }\n}\n",
    )
    .await;
    // `foo` inside `bar`'s body — now line 4, char 28 (constructor line
    // shifted everything down by one; same column as above, the body
    // text itself is unchanged).
    let def_req2 = r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///link2.tcl"},"position":{"line":4,"character":28}}}"#;
    writer.write_all(frame(def_req2).as_bytes()).await.unwrap();
    let def_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":4")
        .await
        .expect("definition response");
    assert!(
        def_resp2.contains(r#""line":3"#),
        "linked bareword sibling call must resolve to foo's declaration on line 3: {def_resp2}",
    );
    let hover_req2 = r#"{"jsonrpc":"2.0","id":5,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///link2.tcl"},"position":{"line":4,"character":28}}}"#;
    writer
        .write_all(frame(hover_req2).as_bytes())
        .await
        .unwrap();
    let hover_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":5")
        .await
        .expect("hover response");
    assert!(
        hover_resp2.contains("**method**") && hover_resp2.contains("Widget::foo"),
        "linked bareword sibling call must resolve hover to foo's declaration: {hover_resp2}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: `set VAR [interp create ...]` must bind `VAR` to
/// the interpreter it created, so a later dynamic `interp alias $VAR name {}
/// target` / `interp eval $VAR { ... }` pair is not treated as unresolvable —
/// tclsh 9.0 confirms this idiom (a `-safe` sandbox alias-and-eval, the
/// shape tcllib's doctools.tcl uses) actually runs and prints 42, so a
/// spurious "unknown command" must not suppress the definition location for
/// the aliased call.
#[tokio::test]
async fn dynamic_interp_handle_alias_definition_follows_the_tracked_binding_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///dyninterp.tcl",
        "namespace eval ::app {}\nproc ::app::Helper {} { return 42 }\nset s [interp create -safe]\ninterp alias $s greet {} ::app::Helper\ninterp eval $s { greet }\n",
    )
    .await;

    let diags = current_published_codes(
        &mut reader,
        &mut writer,
        "file:///dyninterp.tcl",
        1,
        &source,
    )
    .await
    .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W123") && !diags.contains("W140"),
        "tracked binding must not leave a spurious unknown-command or \
         never-created-interpreter warning: {diags}",
    );

    // `greet` inside `interp eval $s { greet }` (line 4, character 17).
    let def_req = r#"{"jsonrpc":"2.0","id":7,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///dyninterp.tcl"},"position":{"line":4,"character":17}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":7")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "greet must resolve through the tracked $s binding to ::app::Helper \
         on line 1, following the cross-domain alias: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: a class's own bound command name
/// (`ActiveRecord find ...` calling its own `classmethod`, and the same
/// call inherited by a non-overriding subclass's own command,
/// `Table find ...`) must resolve — `receiver_instance_class` must
/// recognise a bare word naming a class directly, not only a
/// `$var`/created-instance-command receiver. tclsh 9.0 confirms: both
/// calls print `::ActiveRecord called with arguments: foo bar`.
#[tokio::test]
async fn classmethod_dispatch_on_class_and_inheriting_subclass_resolves_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///activerecord.tcl",
        "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\nActiveRecord find foo bar\n",
    )
    .await;

    let diags = current_published_codes(
        &mut reader,
        &mut writer,
        "file:///activerecord.tcl",
        1,
        &source,
    )
    .await
    .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        !diags.contains("W123"),
        "unexpected unknown-command: {diags}"
    );

    // `find` in `Table find foo bar` (line 6, character 6) — inherited via
    // ooutil-style classmethod propagation through the superclass MRO.
    let def_req = r#"{"jsonrpc":"2.0","id":8,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///activerecord.tcl"},"position":{"line":6,"character":6}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":8")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "Table find must resolve to ActiveRecord's classmethod find on line 1: {def_resp}",
    );

    // `find` in `ActiveRecord find foo bar` (line 7, character 13) — the
    // declaring class's own call.
    let def_req2 = r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///activerecord.tcl"},"position":{"line":7,"character":13}}}"#;
    writer.write_all(frame(def_req2).as_bytes()).await.unwrap();
    let def_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":9")
        .await
        .expect("definition response");
    assert!(
        def_resp2.contains(r#""line":1"#),
        "ActiveRecord find must resolve to its own classmethod find on line 1: {def_resp2}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP, the `self method` half: stock
/// `TclOO`'s own spelling of a class-level method (`self method NAME ARGS
/// BODY`) lands in `class_methods` because its row's receiver is the type
/// object, and its body is walked. It is NOT inherited by a subclass with no
/// override the way `ooutil`'s `classmethod` is (tclsh 9.0 confirms:
/// `Gadget make` raises `unknown method "make"`).
#[tokio::test]
async fn self_method_dispatch_resolves_but_is_not_inherited_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///widget.tcl",
        "oo::class create Widget {\n    self method make {n} {\n        string length a b c d\n        return \"made $n\"\n    }\n}\noo::class create Gadget {\n    superclass Widget\n}\nWidget make gadget\nGadget make gadget\n",
    )
    .await;

    let diags = current_published_codes(&mut reader, &mut writer, "file:///widget.tcl", 1, &source)
        .await
        .expect("server must publish complete current diagnostics before the analysis backstop");
    assert!(
        diags.contains("E003"),
        "the wrong-arity call inside the self-method body must now be walked: {diags}",
    );

    // `make` in `Widget make gadget` (line 9, character 7) resolves to the
    // declaration.
    let def_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///widget.tcl"},"position":{"line":9,"character":7}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":10")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "Widget make must resolve to its own self-method declaration on line 1: {def_resp}",
    );

    // `make` in `Gadget make gadget` (line 10, character 7) must NOT
    // resolve — a plain `self method` is not inherited.
    let def_req2 = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///widget.tcl"},"position":{"line":10,"character":7}}}"#;
    writer.write_all(frame(def_req2).as_bytes()).await.unwrap();
    let def_resp2 = read_until_id(&mut reader, &mut writer, "\"id\":11")
        .await
        .expect("definition response");
    assert!(
        def_resp2.contains(r#""result":[]"#) || def_resp2.contains(r#""result":null"#),
        "Gadget make must NOT resolve — self method is not inherited: {def_resp2}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}

/// TP: `apply {{params} body ns}` runs `body` in
/// `ns`, not the namespace the `apply` call is lexically written inside.
/// tclsh 9.0/8.6 confirm: `real::cleanup` runs, printing "real done". The
/// bareword `cleanup` inside the apply body must resolve there too, not to
/// whichever same-named proc happens to be lexically nearest
/// (`lexical::cleanup`) — the `Scope` subtree `handle_apply_command` builds
/// for `::real` must be reachable by the span-containment walk.
#[tokio::test]
async fn apply_namespace_override_resolves_bareword_to_the_lambdas_own_namespace_e2e() {
    crate::install();
    let (mut reader, mut writer, server) = start_session().await;
    let source = did_open(
        &mut writer,
        "file:///apply_ns.tcl",
        "namespace eval real {\n    proc cleanup {tag} { puts \"real $tag\" }\n}\nnamespace eval lexical {\n    proc cleanup {tag} { puts \"lexical $tag\" }\n}\napply {{} {cleanup done} ::real}\n",
    )
    .await;

    let diags =
        current_published_codes(&mut reader, &mut writer, "file:///apply_ns.tcl", 1, &source)
            .await
            .expect(
                "server must publish complete current diagnostics before the analysis backstop",
            );
    assert!(
        !diags.contains("W123"),
        "unexpected unknown-command: {diags}"
    );

    // `cleanup` inside the apply body (line 6, character 11).
    let def_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///apply_ns.tcl"},"position":{"line":6,"character":11}}}"#;
    writer.write_all(frame(def_req).as_bytes()).await.unwrap();
    let def_resp = read_until_id(&mut reader, &mut writer, "\"id\":12")
        .await
        .expect("definition response");
    assert!(
        def_resp.contains(r#""line":1"#),
        "cleanup must resolve to real::cleanup on line 1, not lexical::cleanup on line 4: {def_resp}",
    );

    writer
        .write_all(frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#).as_bytes())
        .await
        .unwrap();
    drop(writer);
    server.abort();
}
