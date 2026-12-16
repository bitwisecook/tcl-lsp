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

//! Tcl 9.1 dialect support, end-to-end over LSP. Oracle: C Tcl 9.1b0 source. The
//! dialect is pinned with a `# tcl-dialect: tcl9.1` directive (server-side source
//! detection), and behaviour is observed through completion + diagnostics.

use crate::common::helpers::*;
use crate::common::{Lsp, unique_uri};

use serde_json::Value;

use std::collections::BTreeSet;

/// The set of completion labels from a completion result.
fn labels(result: &Value) -> BTreeSet<String> {
    completion_labels(result).into_iter().collect()
}

/// The set of `code` strings carried by `diags`.
fn codes(diags: &[Value]) -> BTreeSet<String> {
    diags
        .iter()
        .map(|d| match d.get("code") {
            Some(Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => "None".to_owned(),
        })
        .collect()
}

/// Open a buffer pinned to `dialect` and complete a command-position word.
fn complete_cmd(lsp: &mut Lsp, dialect: &str, partial: &str) -> BTreeSet<String> {
    let uri = unique_uri("tcl");
    let src = format!("# tcl-dialect: {dialect}\n{partial}\n");
    lsp.open_ready(&uri, &src);
    labels(&lsp.completion(&uri, 1, u32::try_from(partial.len()).unwrap()))
}

#[test]
fn unicode_and_timer_offered_in_91() {
    // doc/unicode.n, doc/timer.n — both are new commands in 9.1.
    let mut lsp = Lsp::tcl();
    assert!(complete_cmd(&mut lsp, "tcl9.1", "unic").contains("unicode"));
    assert!(complete_cmd(&mut lsp, "tcl9.1", "time").contains("timer"));
}

#[test]
fn unicode_and_timer_absent_in_90() {
    let mut lsp = Lsp::tcl();
    assert!(!complete_cmd(&mut lsp, "tcl9.0", "unic").contains("unicode"));
    assert!(!complete_cmd(&mut lsp, "tcl9.0", "time").contains("timer"));
}

#[test]
fn math_and_lfilter_offered_in_91() {
    // doc/divmod.n, doc/lfilter.n — new commands in 9.1 (C tclBasic.c).
    let mut lsp = Lsp::tcl();
    assert!(complete_cmd(&mut lsp, "tcl9.1", "divm").contains("divmod"));
    assert!(complete_cmd(&mut lsp, "tcl9.1", "lfil").contains("lfilter"));
}

#[test]
fn math_absent_in_90() {
    let mut lsp = Lsp::tcl();
    assert!(!complete_cmd(&mut lsp, "tcl9.0", "divm").contains("divmod"));
    assert!(!complete_cmd(&mut lsp, "tcl9.0", "lfil").contains("lfilter"));
}

#[test]
fn commands_90_still_offered_in_91() {
    // A `.1` release is additive: `lseq` (9.0) persists in 9.1.
    let mut lsp = Lsp::tcl();
    assert!(complete_cmd(&mut lsp, "tcl9.1", "lseq").contains("lseq"));
}

// `oo::Helpers::link` version-gating: a genuine core TclOO builtin only
// since 9.0 (confirmed against
// tclsh 9.0.4 — no package needed); under 8.6/8.7 it exists only via the
// Tcllib `ooutil` package (confirmed against tclsh 8.6.14 — bare `link`
// with no `package require` is `invalid command name "link"`).

#[test]
fn link_is_unconditionally_available_in_90() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl9.0\noo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        link foo\n        return [foo 1]\n    }\n}\n",
    );
    assert!(
        !codes(&diags).contains("W120"),
        "core Tcl 9.0 link needs no package require oo::util: {:?}",
        codes(&diags)
    );
}

#[test]
fn link_requires_ooutil_package_require_in_86() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        link foo\n        return [foo 1]\n    }\n}\n",
    );
    assert!(
        codes(&diags).contains("W120"),
        "8.6/8.7 link is Tcllib ooutil-only, not core, with no package require anywhere: {:?}",
        codes(&diags)
    );
}

#[test]
fn link_stays_silent_in_86_once_ooutil_is_required() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "package require oo::util\noo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        link foo\n        return [foo 1]\n    }\n}\n",
    );
    assert!(
        !codes(&diags).contains("W120"),
        "a real `package require oo::util` makes 8.6/8.7 link known: {:?}",
        codes(&diags)
    );
}

// The whole `oo::Helpers` family is method-context-scoped.
//
// tclsh 9.0.4 at the top level answers `invalid command name` for every one
// of `link` / `my` / `next` / `nextto` / `self` / `classvariable`, and
// `info commands ::link` is empty — while inside a method body
// `namespace which -command link` answers `::oo::Helpers::link` (and
// `… my` answers `::oo::ObjN::my`, an object-namespace command rather than
// a helper). tclsh 8.6.14 agrees for the four members it ships.

/// The `# tcl-dialect: tcl9.0` document the repro below uses.
fn scoped_family_doc(body: &str) -> String {
    format!("# tcl-dialect: tcl9.0\n{body}")
}

#[test]
fn top_level_link_draws_w123() {
    // `link foo` at the top level under tcl9.0.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, &scoped_family_doc("link foo\n"));
    assert!(
        codes(&diags).contains("W123"),
        "top-level `link foo` is `invalid command name \"link\"` in real Tcl 9.0: {:?}",
        codes(&diags)
    );
}

#[test]
fn method_body_link_stays_clean() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        &scoped_family_doc(
            "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        link foo\n        return [foo 1]\n    }\n}\n",
        ),
    );
    assert!(
        !codes(&diags).contains("W123"),
        "`link` resolves inside a method body: {:?}",
        codes(&diags)
    );
}

#[test]
fn top_level_family_members_all_draw_w123() {
    let mut lsp = Lsp::tcl();
    for word in [
        "my",
        "next",
        "nextto",
        "self",
        "classvariable",
        "callback",
        "mymethod",
    ] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, &scoped_family_doc(&format!("{word} foo\n")));
        assert!(
            codes(&diags).contains("W123"),
            "top-level `{word}` is `invalid command name`: {:?}",
            codes(&diags)
        );
    }
}

#[test]
fn link_is_not_offered_in_top_level_completion() {
    // Completion follows the same scoping: offering `link` at the top level
    // would insert a call real Tcl rejects.
    let mut lsp = Lsp::tcl();
    assert!(
        !complete_cmd(&mut lsp, "tcl9.0", "lin").contains("link"),
        "no top-level completion of a method-context-only command",
    );
}

/// Byte-for-byte the VS Code fixture `editors/vscode/testFixture/
/// ooMethodContext.tcl`, so the extension test's cursor positions are
/// pinned here against the same server.
const OO_METHOD_CONTEXT_FIXTURE: &str = "# tcl-dialect: tcl9.0\nlin\noo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        lin\n    }\n}\n";

#[test]
fn link_is_offered_inside_a_method_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, OO_METHOD_CONTEXT_FIXTURE);
    // Line 1 is the top-level `lin`; line 5 is the `lin` inside `method bar`.
    let top = labels(&lsp.completion(&uri, 1, 3));
    assert!(!top.contains("link"), "top level offered `link`: {top:?}");
    let inner = labels(&lsp.completion(&uri, 5, 11));
    assert!(inner.contains("link"), "expected `link` among {inner:?}");
}

#[test]
fn top_level_link_has_no_hover_but_a_method_body_one_does() {
    let mut lsp = Lsp::tcl();
    let top = unique_uri("tcl");
    lsp.open_ready(&top, &scoped_family_doc("link foo\n"));
    assert!(
        hover_text(&lsp.hover(&top, 1, 1)).is_empty(),
        "an unresolvable top-level `link` must not hover as a builtin",
    );
    let inner = unique_uri("tcl");
    lsp.open_ready(
        &inner,
        &scoped_family_doc(
            "oo::class create Widget {\n    method foo {x} { return $x }\n    method bar {} {\n        link foo\n    }\n}\n",
        ),
    );
    assert!(
        hover_text(&lsp.hover(&inner, 4, 9)).contains("link"),
        "the same word hovers inside a method body",
    );
}

#[test]
fn the_qualified_oo_helpers_spelling_resolves_at_the_top_level() {
    // `info commands ::oo::Helpers::link` answers `::oo::Helpers::link`
    // under tclsh 9.0.4 — calling it outside a method is a *runtime* error
    // ("may only be called from inside a method"), not an unknown command.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, &scoped_family_doc("::oo::Helpers::link foo\n"));
    assert!(
        !codes(&diags).contains("W123"),
        "the qualified spelling is a real global command: {:?}",
        codes(&diags)
    );
}

// `callback` / `mymethod` version gating (the `ticklecharts` idiom): both
// are genuine core `::oo::Helpers` members from 9.0 onward and
// exist nowhere in 8.6 core, so a bare call inside a method body must be
// silent on 9.0 and reported on 8.6.
//
// tclsh 9.0.4: `info commands ::oo::Helpers::*` -> `… callback … mymethod …`,
// and inside a method `callback Foo 1 2` -> `::oo::Obj22::my Foo 1 2`.
// tclsh 8.6.14: the same list holds only `next nextto self`, and the same
// method body answers `invalid command name "callback"`.

/// The class layout `ticklecharts`'s `esnap.tcl` uses: a capitalised (hence
/// auto-private) handler method reached through a `callback`-built prefix.
fn callback_doc(dialect_directive: &str, word: &str) -> String {
    format!(
        "{dialect_directive}oo::class create Snap {{\n    method Start {{}} {{\n        return [{word} ReadBrowser]\n    }}\n    method ReadBrowser {{}} {{ return 1 }}\n}}\n"
    )
}

#[test]
fn callback_and_mymethod_resolve_inside_a_method_body_in_90() {
    // FP fix: before the registry entries the bare word drew
    // `Unknown command 'callback'` on every dialect.
    let mut lsp = Lsp::tcl();
    for word in ["callback", "mymethod"] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(&uri, &callback_doc("# tcl-dialect: tcl9.0\n", word));
        assert!(
            !codes(&diags).contains("W123"),
            "`{word}` is core Tcl 9.0 and resolves in a method body: {:?}",
            codes(&diags)
        );
    }
}

#[test]
fn callback_is_unknown_in_86_core() {
    // TN, the version dimension: 8.6 core has no `callback` at all, and no
    // package supplies it either — `ticklecharts` hand-rolls a
    // `proc ::oo::Helpers::callback` behind a version guard precisely
    // because of that, and the workspace index resolves *that* proc on its
    // own. With no such proc in the document the word is genuinely unknown.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, &callback_doc("", "callback"));
    assert!(
        codes(&diags).contains("W123"),
        "8.6 core has no `callback`: {:?}",
        codes(&diags)
    );
}

#[test]
fn mymethod_in_86_asks_for_ooutil_rather_than_being_unknown() {
    // `mymethod` is the one of the pair Tcllib backfills: `ooutil` defines
    // `proc ::oo::Helpers::mymethod`. So under 8.6 it is a
    // needs-a-package-require report, not an unknown command — and a real
    // `package require oo::util` silences it.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, &callback_doc("", "mymethod"));
    let seen = codes(&diags);
    assert!(
        seen.contains("W120") && !seen.contains("W123"),
        "8.6 `mymethod` is ooutil-provided, not unknown: {seen:?}",
    );

    let required = unique_uri("tcl");
    let diags = lsp.open_ready(
        &required,
        &callback_doc("package require oo::util\n", "mymethod"),
    );
    let seen = codes(&diags);
    assert!(
        !seen.contains("W120") && !seen.contains("W123"),
        "a real `package require oo::util` makes 8.6 `mymethod` known: {seen:?}",
    );
}

#[test]
fn the_qualified_callback_spelling_resolves_at_the_top_level_in_90() {
    // Same rule the `link` twin pins: `info commands ::oo::Helpers::callback`
    // answers under tclsh 9.0.4, and calling it outside a method is the
    // *runtime* error "may only be called from inside a method".
    let mut lsp = Lsp::tcl();
    for word in ["callback", "mymethod"] {
        let uri = unique_uri("tcl");
        let diags = lsp.open_ready(
            &uri,
            &scoped_family_doc(&format!("::oo::Helpers::{word} Foo\n")),
        );
        assert!(
            !codes(&diags).contains("W123"),
            "`::oo::Helpers::{word}` is a real global command: {:?}",
            codes(&diags)
        );
    }
}

/// A constructor body that links a class-shared variable — mirrors
/// `callback_doc`'s shape for the same family of gaps.
fn classvariable_doc(prefix: &str) -> String {
    format!(
        "{prefix}oo::class create Counted {{\n    variable number\n    constructor {{}} {{\n        classvariable count\n        set number 1\n    }}\n}}\n"
    )
}

#[test]
fn classvariable_resolves_inside_a_method_body_in_90() {
    // FP fix: `classvariable` is a genuine core Tcl 9.0 `::oo::Helpers`
    // member and resolves with no `package require` at all.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, &classvariable_doc("# tcl-dialect: tcl9.0\n"));
    assert!(
        !codes(&diags).contains("W123"),
        "`classvariable` is core Tcl 9.0 and resolves in a method body: {:?}",
        codes(&diags)
    );
}

#[test]
fn classvariable_in_86_asks_for_ooutil_rather_than_being_unknown() {
    // `classvariable` gets the same 8.6/8.7 `ooutil` route as `link` and
    // `mymethod`: Tcllib's `ooutil` defines `proc ::oo::Helpers::classvariable`
    // (tcllib-2-0 `modules/ooutil/ooutil.tcl:27`), so under 8.6 it is a
    // needs-a-package-require report, not an unknown command — and a real
    // `package require oo::util` silences it.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, &classvariable_doc(""));
    let seen = codes(&diags);
    assert!(
        seen.contains("W120") && !seen.contains("W123"),
        "8.6 `classvariable` is ooutil-provided, not unknown: {seen:?}",
    );

    let required = unique_uri("tcl");
    let diags = lsp.open_ready(&required, &classvariable_doc("package require oo::util\n"));
    let seen = codes(&diags);
    assert!(
        !seen.contains("W120") && !seen.contains("W123"),
        "a real `package require oo::util` makes 8.6 `classvariable` known: {seen:?}",
    );
}

// doc/expr.n — the `lt`/`le`/`gt`/`ge` string operators (TIP 461) are 9.0+.

#[test]
fn lt_operator_no_w003_in_91() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl9.1\nexpr {$a lt $b}\n");
    assert!(!codes(&diags).contains("W003"));
}

#[test]
fn lt_operator_flags_w003_in_86() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.6\nexpr {$a lt $b}\n");
    assert!(codes(&diags).contains("W003"));
}

#[test]
fn ge_operator_no_w003_in_91() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl9.1\nexpr {$a ge $b}\n");
    assert!(!codes(&diags).contains("W003"));
}

#[test]
fn ge_operator_flags_w003_in_86() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(&uri, "# tcl-dialect: tcl8.6\nexpr {$a ge $b}\n");
    assert!(codes(&diags).contains("W003"));
}

// Multiple registry specs under one command name, disambiguated by dialect.

/// Whether any completion item labelled `label` is a **built-in** — i.e. came
/// from the registry rather than from a user `proc` of the same name.
///
/// The label alone cannot answer that. A workspace may legitimately define
/// `proc link {arr} {…}` (the VS Code fixture folder does, in
/// `nameVsValuePositions.tcl`), and such a proc is a real global command that
/// completion must offer everywhere — so a label-only assertion about `link`
/// says nothing about the `oo::Helpers` scoping rule. A registry item carries
/// the spec's hover summary as `documentation`; a user proc carries none and
/// its `detail` is the parameter list.
fn has_builtin(result: &Value, label: &str) -> bool {
    completion_items(result).iter().any(|item| {
        item.get("label").and_then(Value::as_str) == Some(label)
            && item
                .get("documentation")
                .and_then(Value::as_str)
                .is_some_and(|d| !d.is_empty())
    })
}

/// Whether any completion item labelled `label` is a **user proc**.
fn has_user_proc(result: &Value, label: &str) -> bool {
    completion_items(result).iter().any(|item| {
        item.get("label").and_then(Value::as_str) == Some(label)
            && item.get("documentation").is_none()
    })
}

/// A workspace `proc link` must not mask the scoping rule — the regression
/// CI's `test-ext` caught, where the extension harness opens the whole
/// `testFixture` folder (which defines `proc link {arr}`) and my label-only
/// assertion read that proc as the builtin.
///
/// Both facts hold at once and neither is about the other: the user proc is a
/// real global command offered in **both** positions, while the built-in
/// `link` is offered only in the method body. Real Tcl agrees on both halves
/// — `proc link {arr} {…}` then `link foo` runs at the top level, and bare
/// `link` there is otherwise `invalid command name "link"`.
#[test]
fn a_user_proc_named_link_does_not_mask_the_builtin_scoping() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl9.0\nproc link {arr} { return $arr }\noo::class create W {\n    method m {} {\n        lin\n    }\n}\nlin\n",
    );
    let top = lsp.completion(&uri, 7, 3);
    let inner = lsp.completion(&uri, 4, 11);
    assert!(
        has_user_proc(&top, "link"),
        "a real global `proc link` is callable at the top level and must be offered",
    );
    assert!(
        !has_builtin(&top, "link"),
        "the *built-in* `link` must stay gated at the top level",
    );
    assert!(
        has_user_proc(&inner, "link"),
        "the user proc is in scope inside a method body too",
    );
    assert!(
        has_builtin(&inner, "link"),
        "the built-in `link` is offered inside a method body",
    );
}

/// A Tcl 9 class-level `initialise` body **resolves** the family but cannot
/// **call** it, and the two facts drive different features.
///
/// tclsh 9.0.4, inside `oo::class create ::P { initialize { … } }`:
///
/// ```text
/// ns=::oo::Obj20  path=::oo::Helpers ::oo
/// link:  which='::oo::Helpers::link'  call -> link may only be called from inside a method
/// self:  which='::oo::Helpers::self'  call -> self may only be called from inside a method
/// my:    which='::oo::Obj20::my'      call -> OK  (`my new` returns ::oo::Obj22)
/// ```
///
/// So W123 stays silent (the command is not unknown), completion offers only
/// `my`, and hover describes only `my`.
#[test]
fn class_init_body_resolves_the_family_but_only_my_is_callable() {
    let mut lsp = Lsp::tcl();
    // A *complete* call, to observe W123: the command is not unknown here.
    let resolved = unique_uri("tcl");
    let diags = lsp.open_ready(
        &resolved,
        "# tcl-dialect: tcl9.0\noo::class create C {\n    initialize { link m }\n    method m {} { return 1 }\n}\n",
    );
    assert!(
        !codes(&diags).contains("W123"),
        "the family resolves in an `initialize` body: {:?}",
        codes(&diags)
    );
    // A *partial* word, to observe completion. Line 2 is the init-body
    // probe, line 4 the method-body one.
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl9.0\noo::class create C {\n    initialize { lin }\n    method m {} {\n        lin\n    }\n}\n",
    );
    let init = lsp.completion(&uri, 2, 20);
    assert!(
        !has_builtin(&init, "link"),
        "`link` raises `may only be called from inside a method` in an init body",
    );
    let method = lsp.completion(&uri, 4, 11);
    assert!(
        has_builtin(&method, "link"),
        "a real method body still offers it",
    );
}

#[test]
fn class_init_body_still_offers_and_hovers_my() {
    // `my` is not an `::oo::Helpers` member — it is `::oo::ObjN::my`, the
    // object's own dispatch command, and a class *is* an object, so `my new`
    // in an `initialize` body genuinely makes an instance (tclsh 9.0.4).
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "# tcl-dialect: tcl9.0\noo::class create C {\n    initialize { m }\n    method m {} { return 1 }\n}\n";
    lsp.open_ready(&uri, src);
    let init = lsp.completion(&uri, 2, 18);
    assert!(
        has_builtin(&init, "my"),
        "`my` is callable in a class-level init body",
    );
    let hovered = unique_uri("tcl");
    lsp.open_ready(
        &hovered,
        "# tcl-dialect: tcl9.0\noo::class create C {\n    initialize { my new }\n    method m {} { return 1 }\n}\n",
    );
    assert!(
        !hover_text(&lsp.hover(&hovered, 2, 18)).is_empty(),
        "`my` hovers in a class-level init body",
    );
}

#[test]
fn class_init_body_does_not_hover_a_method_only_helper() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl9.0\noo::class create C {\n    initialize { self }\n    method m {} { return 1 }\n}\n",
    );
    assert!(
        hover_text(&lsp.hover(&uri, 2, 18)).is_empty(),
        "`self` raises `may only be called from inside a method` in an init body",
    );
}

/// Tcllib's `ooutil` installs a real `::oo::Helpers::link` under 8.6/8.7, so
/// the **qualified** spelling needs the same package gating its bare twin
/// has. Without the second spec the fully qualified call would be unknown
/// on exactly the dialect where a user must reach for it.
#[test]
fn qualified_link_resolves_in_86_once_ooutil_is_required() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.6\npackage require oo::util\noo::class create W {\n    method foo {} { return 1 }\n    method m {} { ::oo::Helpers::link foo }\n}\n",
    );
    let seen = codes(&diags);
    assert!(
        !seen.contains("W123") && !seen.contains("W120"),
        "8.6 + ooutil provides ::oo::Helpers::link: {seen:?}",
    );
    assert!(
        !hover_text(&lsp.hover(&uri, 4, 22)).is_empty(),
        "the qualified spelling hovers once the package is required",
    );
}

#[test]
fn qualified_link_needs_the_ooutil_require_in_86() {
    // Same convention as the bare twin (`link_requires_ooutil_package_require_in_86`):
    // 8.6 core has no `::oo::Helpers::link` at all.
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diags = lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl8.6\noo::class create W {\n    method foo {} { return 1 }\n    method m {} { ::oo::Helpers::link foo }\n}\n",
    );
    assert!(
        codes(&diags).contains("W120"),
        "8.6 without `package require oo::util` has no ::oo::Helpers::link: {:?}",
        codes(&diags)
    );
}

/// A Tcl 9 buffer must describe the **core** `link`, not the Tcllib one.
///
/// `link` has two specs under one name; the completion item must not take
/// its `detail` / `documentation` from whichever the by-name lookup returns
/// first, or a `tcl9.0` document would show `tcllib (ooutil)` for a core
/// command.
#[test]
fn a_tcl90_buffer_describes_the_core_link_not_the_tcllib_one() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "# tcl-dialect: tcl9.0\noo::class create W {\n    method m {} {\n        lin\n    }\n}\n",
    );
    let detail = completion_items(&lsp.completion(&uri, 3, 11))
        .iter()
        .find(|item| {
            item.get("label").and_then(Value::as_str) == Some("link")
                && item.get("documentation").is_some()
        })
        .and_then(|item| item.get("detail").and_then(Value::as_str))
        .map(str::to_owned)
        .expect("the built-in `link` is offered in a method body");
    assert!(
        !detail.contains("ooutil"),
        "a tcl9.0 buffer must not describe core `link` as tcllib: {detail:?}",
    );
}

const TK_ATTRIBUTE_TABLE: &str = "# tcl-dialect: tcl9.1\n\
    package require Tk 9.1\n\
    tk attribtable attrs\n\
    attrs pathnames\n\
    attrs pathn\n\
    ttk::toggleswitch .choose\n\
    .choose state\n\
    .choose sta\n";

#[test]
fn tk_attribute_table_method_has_hover() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, TK_ATTRIBUTE_TABLE);
    assert!(hover_text(&lsp.hover(&uri, 6, 11)).contains("state"));
    let hover = hover_text(&lsp.hover(&uri, 3, 13));
    assert!(
        hover.contains("pathnames"),
        "expected the attribute table method hover, got {hover:?}"
    );
}

#[test]
fn tk_attribute_table_methods_are_offered_in_completion() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, TK_ATTRIBUTE_TABLE);
    assert!(labels(&lsp.completion(&uri, 7, 11)).contains("state"));
    let partial = labels(&lsp.completion(&uri, 4, 11));
    assert!(
        partial.contains("pathnames"),
        "expected the attribute table method completion, got {partial:?}"
    );
    let methods = labels(&lsp.completion(&uri, 3, 6));
    for method in [
        "set",
        "get",
        "unset",
        "clear",
        "exists",
        "names",
        "pathnames",
    ] {
        assert!(
            methods.contains(method),
            "missing {method} from {methods:?}"
        );
    }
}

#[test]
fn tk_attribute_table_method_binding_follows_the_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
proc attrs {args} { return outside }
namespace eval ::app {
    tk attribtable attrs
    attrs pathnames
}
attrs pathnames
::app::attrs pathnames
",
    );

    let local = hover_text(&lsp.hover(&uri, 5, 12));
    assert!(
        local.contains("pathnames"),
        "expected the namespace-local attribute table hover, got {local:?}"
    );
    let qualified = hover_text(&lsp.hover(&uri, 8, 15));
    assert!(
        qualified.contains("pathnames"),
        "expected the qualified attribute table hover, got {qualified:?}"
    );
    let ordinary = hover_text(&lsp.hover(&uri, 7, 9));
    assert!(
        !ordinary.contains("pathnames"),
        "the global procedure does not dispatch attribute table methods: {ordinary:?}"
    );
}

#[test]
fn tk_attribute_table_factory_respects_a_shadowing_command() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
proc tk {args} { return swallowed }
tk attribtable attrs
attrs pathnames
attrs pathn
",
    );
    let hover = hover_text(&lsp.hover(&uri, 4, 9));
    assert!(
        !hover.contains("pathnames"),
        "the shadowed factory must not provide method hover, got {hover:?}"
    );
    let methods = labels(&lsp.completion(&uri, 5, 11));
    assert!(
        !methods.contains("pathnames"),
        "the shadowed factory must not offer its methods, got {methods:?}"
    );
}

#[test]
fn tk_attribute_table_factory_respects_qualified_procedure_declarations() {
    let mut lsp = Lsp::tcl();
    let mut hovers = Vec::new();
    for (declaration, head) in [("::tk", "::tk"), ("::app::tk", "tk")] {
        let uri = unique_uri("tcl");
        lsp.open_ready(
            &uri,
            &format!(
                "# tcl-dialect: tcl9.1\n\
                 package require Tk 9.1\n\
                 namespace eval ::app {{}}\n\
                 proc {declaration} {{args}} {{ return swallowed }}\n\
                 namespace eval ::app {{\n\
                     {head} attribtable attrs\n\
                     attrs pathnames\n\
                 }}\n"
            ),
        );
        hovers.push((declaration, hover_text(&lsp.hover(&uri, 6, 9))));
    }
    assert!(
        hovers.iter().all(|(_, hover)| !hover.contains("pathnames")),
        "the qualified procedures must shadow the factory, got {hovers:?}"
    );
}

#[test]
fn tk_attribute_table_methods_are_visible_before_procedure_replaces_table() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
tk attribtable attrs
attrs pathnames
proc attrs {args} {return user}
attrs pathnames
",
    );

    let before = hover_text(&lsp.hover(&uri, 3, 10));
    assert!(
        before.contains("pathnames"),
        "expected the table method before the proc replacement, got {before:?}"
    );
    assert!(labels(&lsp.completion(&uri, 3, 9)).contains("pathnames"));

    let after = hover_text(&lsp.hover(&uri, 5, 10));
    assert!(!after.contains("pathnames"));
    assert!(!labels(&lsp.completion(&uri, 5, 9)).contains("pathnames"));
}

#[test]
fn tk_attribute_table_qualified_methods_are_hidden_after_procedure_replaces_table() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
tk attribtable attrs
::attrs pathnames
proc attrs {args} {return user}
::attrs pathnames
",
    );

    assert!(hover_text(&lsp.hover(&uri, 3, 12)).contains("pathnames"));
    assert!(labels(&lsp.completion(&uri, 3, 11)).contains("pathnames"));

    let after = hover_text(&lsp.hover(&uri, 5, 12));
    assert!(
        !after.contains("pathnames"),
        "expected the qualified call to reach the proc, got {after:?}"
    );
    assert!(!labels(&lsp.completion(&uri, 5, 11)).contains("pathnames"));
}

#[test]
fn tk_attribute_table_factory_replaces_existing_procedure() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
proc attrs {args} {return user}
attrs pathnames
::attrs pathnames
tk attribtable attrs
attrs pathnames
::attrs pathnames
",
    );

    for (line, column) in [(3, 10), (4, 12)] {
        assert!(!hover_text(&lsp.hover(&uri, line, column)).contains("pathnames"));
        assert!(!labels(&lsp.completion(&uri, line, column - 1)).contains("pathnames"));
    }

    let hovers: Vec<_> = [(6, 10), (7, 12)]
        .into_iter()
        .map(|(line, column)| hover_text(&lsp.hover(&uri, line, column)))
        .collect();
    assert!(
        hovers.iter().all(|hover| hover.contains("pathnames")),
        "expected table methods after the factory replaced the proc, got {hovers:?}"
    );
    for (line, column) in [(6, 9), (7, 11)] {
        assert!(labels(&lsp.completion(&uri, line, column)).contains("pathnames"));
    }
}

#[test]
fn tk_attribute_table_coexists_with_a_namespace_local_object() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
oo::class create C {method bark {} {return local}}
tk attribtable obj
namespace eval app {
    C create obj
    obj bark
}
::app::obj bark
obj pathnames
",
    );

    let hovers: Vec<_> = [(6, 10), (8, 12)]
        .into_iter()
        .map(|(line, column)| hover_text(&lsp.hover(&uri, line, column)))
        .collect();
    assert!(
        hovers.iter().all(|hover| hover.contains("bark")),
        "expected the namespace-local object methods, got {hovers:?}"
    );
    for (line, column) in [(6, 9), (8, 11)] {
        assert!(labels(&lsp.completion(&uri, line, column)).contains("bark"));
    }
    assert!(hover_text(&lsp.hover(&uri, 9, 5)).contains("pathnames"));
    assert!(labels(&lsp.completion(&uri, 9, 5)).contains("pathnames"));
    assert!(!codes(&diagnostics).contains("W308"), "{diagnostics:?}");
}

#[test]
fn tk_attribute_table_factory_observes_proc_declared_after_the_caller() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
proc make {} {
    tk attribtable attrs
    attrs pathnames
}
proc tk {args} {return swallowed}
make
",
    );

    let hover = hover_text(&lsp.hover(&uri, 4, 11));
    assert!(
        !hover.contains("pathnames"),
        "expected the later proc declaration to shadow the factory, got {hover:?}"
    );
    assert!(!labels(&lsp.completion(&uri, 4, 11)).contains("pathnames"));
}

#[test]
fn tk_attribute_table_factory_respects_positioned_namespace_paths() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
package require Tk 9.1
namespace eval shim {proc tk {args} {return swallowed}}
namespace eval app {
    namespace path ::shim
    tk attribtable phantom
    catch {
        phantom pathnames
    }
    ::tk attribtable explicit
    explicit pathnames
    namespace path {}
    tk attribtable attrs
    attrs pathnames
}
",
    );

    for (line, column) in [(10, 14), (13, 11)] {
        assert!(hover_text(&lsp.hover(&uri, line, column)).contains("pathnames"));
        assert!(labels(&lsp.completion(&uri, line, column)).contains("pathnames"));
    }
    let hover = hover_text(&lsp.hover(&uri, 7, 18));
    assert!(
        !hover.contains("pathnames"),
        "expected the namespace path to shadow the factory at this call, got {hover:?}"
    );
    assert!(!labels(&lsp.completion(&uri, 7, 17)).contains("pathnames"));
}

#[test]
fn tk_attribute_table_factory_respects_other_commands_on_the_namespace_path() {
    let mut lsp = Lsp::tcl();
    for (setup, creates_table) in [
        ("interp alias {} ::shim::tk {} ::tk", true),
        ("interp alias {} ::shim::tk {} list", false),
        (
            "proc replacement args {return swallowed}; rename replacement ::shim::tk",
            false,
        ),
        (
            "oo::class create ::shim::tk {self method attribtable args {return swallowed}}",
            false,
        ),
    ] {
        let uri = unique_uri("tcl");
        let source = format!(
            "# tcl-dialect: tcl9.1\npackage require Tk 9.1\nnamespace eval shim {{}}\n{setup}\n\
             namespace eval app {{\n    namespace path ::shim\n    tk attribtable attrs\n\
                 catch {{\n        attrs pathnames\n    }}\n}}\n"
        );
        lsp.open_ready(&uri, &source);
        let hover = hover_text(&lsp.hover(&uri, 8, 15));
        assert_eq!(
            hover.contains("tableName pathnames"),
            creates_table,
            "expected the namespace path to select the installed command after {setup}, got {hover:?}"
        );
        assert_eq!(
            labels(&lsp.completion(&uri, 8, 14)).contains("pathnames"),
            creates_table,
            "completion after {setup}"
        );
    }
}

#[test]
fn tk_attribute_table_factory_respects_shadowing_instances() {
    let mut lsp = Lsp::tcl();
    for (setup, scope_setup, factory, creates_table) in [
        ("", "C create tk", "tk", false),
        ("", "C create tk", "::tk", true),
        (
            "namespace eval shim {C create tk}",
            "namespace path ::shim",
            "tk",
            false,
        ),
    ] {
        let uri = unique_uri("tcl");
        let source = format!(
            "# tcl-dialect: tcl9.1\npackage require Tk 9.1\n\
             oo::class create C {{method attribtable args {{return swallowed}}}}\n\
             {setup}\nnamespace eval app {{\n    {scope_setup}\n\
             {factory} attribtable attrs\n    attrs pathnames\n}}\n"
        );
        lsp.open_ready(&uri, &source);
        let hover = hover_text(&lsp.hover(&uri, 7, 15));
        assert_eq!(
            hover.contains("tableName pathnames"),
            creates_table,
            "the factory follows the instance command after {scope_setup}, got {hover:?}"
        );
        assert_eq!(
            labels(&lsp.completion(&uri, 7, 14)).contains("pathnames"),
            creates_table,
            "completion after {scope_setup}"
        );
    }
}

#[test]
fn tk_attribute_table_factory_checks_the_local_command_table_without_a_path() {
    let class = "oo::class create ::app::tk {self method attribtable args {return swallowed}}";
    for (setup, factory, after, creates_table) in [
        (class, "tk", "", false),
        (class, "::tk", "", true),
        ("", "tk", class, true),
        ("interp alias {} ::app::tk {} ::list", "tk", "", false),
        ("interp alias {} ::app::tk {} ::tk", "tk", "", true),
    ] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        let source = format!(
            "# tcl-dialect: tcl9.1\npackage require Tk 9.1\nnamespace eval app {{}}\n{setup}\n\
             namespace eval app {{\n    {factory} attribtable attrs\n    attrs pathnames\n}}\n{after}\n"
        );
        lsp.open_ready(&uri, &source);
        let hover = hover_text(&lsp.hover(&uri, 6, 15));
        assert_eq!(
            hover.contains("tableName pathnames"),
            creates_table,
            "factory {factory} after {setup}, got {hover:?}"
        );
        assert_eq!(
            labels(&lsp.completion(&uri, 6, 14)).contains("pathnames"),
            creates_table,
            "completion for factory {factory} after {setup}"
        );
    }
}

#[test]
fn named_instance_receivers_use_the_namespace_path_at_the_call() {
    let mut lsp = Lsp::tcl();
    let source = r"# tcl-dialect: tcl9.1
oo::class create A {method alpha {} {return alpha}}
oo::class create B {method beta {} {return beta}}
A create obj
namespace eval shim {}
B create ::shim::obj
namespace eval app {
    obj alpha
    namespace path ::shim
    obj beta
    ::obj alpha
}
";
    let reset =
        format!("{source}namespace eval app {{\n    namespace path {{}}\n    obj alpha\n}}\n");
    for (source, reset_path) in [(source, false), (reset.as_str(), true)] {
        let uri = unique_uri("tcl");
        let diagnostics = lsp.open_ready(&uri, source);
        let mut sites = vec![
            (7, 9, "A", "alpha"),
            (9, 9, "B", "beta"),
            (10, 11, "A", "alpha"),
        ];
        if reset_path {
            sites.push((14, 9, "A", "alpha"));
        }
        for (line, column, class, method) in sites {
            let hover = hover_text(&lsp.hover(&uri, line, column));
            assert!(
                hover.contains(&format!("::{class}::{method}")),
                "expected hover for {class}::{method} at line {line}, got {hover:?}"
            );
            assert!(labels(&lsp.completion(&uri, line, column)).contains(method));
        }
        assert!(!codes(&diagnostics).contains("W308"), "{diagnostics:?}");
    }
}

#[test]
fn named_instance_receivers_respect_namespace_local_alias_and_class_commands() {
    let mut lsp = Lsp::tcl();
    for (setup, expected_hover, expected_completion) in [
        (
            "interp alias {} ::app::obj {} ::obj",
            "tableName pathnames",
            true,
        ),
        ("interp alias {} ::app::obj {} list", "", false),
        (
            "oo::class create ::app::obj {self method pathnames {} {return local}}",
            "::app::obj::pathnames",
            true,
        ),
    ] {
        let uri = unique_uri("tcl");
        let source = format!(
            "# tcl-dialect: tcl9.1\npackage require Tk 9.1\ntk attribtable obj\n\
             namespace eval app {{}}\n{setup}\nnamespace eval app {{\n    obj pathnames\n\
                 ::obj pathnames\n}}\n"
        );
        let diagnostics = lsp.open_ready(&uri, &source);
        let rooted = hover_text(&lsp.hover(&uri, 7, 11));
        assert!(rooted.contains("tableName pathnames"), "{rooted:?}");
        assert!(labels(&lsp.completion(&uri, 7, 10)).contains("pathnames"));
        let local = hover_text(&lsp.hover(&uri, 6, 9));
        if expected_hover.is_empty() {
            assert!(
                !local.contains("tableName pathnames"),
                "the command installed by {setup} shadows the table, got {local:?}"
            );
        } else {
            assert!(
                local.contains(expected_hover),
                "hover for {setup} was {local:?}"
            );
        }
        assert_eq!(
            labels(&lsp.completion(&uri, 6, 8)).contains("pathnames"),
            expected_completion,
            "completion for {setup}"
        );
        assert!(!codes(&diagnostics).contains("W308"), "{diagnostics:?}");
    }

    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
oo::class create A {method alpha {} {return alpha}}
A create obj
namespace eval app {}
interp alias {} ::app::obj {} list
namespace eval app {
    obj pathnames
    ::obj alpha
}
",
    );
    let codes = codes(&diagnostics);
    assert!(
        !codes.contains("W307") && !codes.contains("W308"),
        "the local alias is a literal command, got {diagnostics:?}"
    );
    assert!(hover_text(&lsp.hover(&uri, 7, 11)).contains("::A::alpha"));
}

#[test]
fn named_instance_receivers_include_classes_created_by_a_metaclass() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let diagnostics = lsp.open_ready(
        &uri,
        r"# tcl-dialect: tcl9.1
oo::class create Meta {superclass oo::class; method extra {} {return extra}}
Meta create K {}
K extra
K extr
",
    );
    let hover = hover_text(&lsp.hover(&uri, 3, 3));
    assert!(hover.contains("::Meta::extra"), "{hover:?}");
    assert!(labels(&lsp.completion(&uri, 4, 5)).contains("extra"));
    assert!(codes(&diagnostics).contains("W308"), "{diagnostics:?}");
}
