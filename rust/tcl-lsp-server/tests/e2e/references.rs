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

//! Find-references, end-to-end against the packaged server. The references
//! result is a list of `Location`s; `starts(&result)` gives the
//! `(line, character)` start set and `start_lines(&result)` the set of start
//! lines.

// Test column math indexes tiny in-memory sources; a `find`/`len` result
// always fits u32, so the pedantic truncation the lint warns of can't occur.
#![allow(clippy::cast_possible_truncation)]

use crate::common::helpers::*;
use crate::common::{Lsp, ScratchDir, unique_uri};
use std::time::Duration;

#[test]
fn find_proc_definition_and_calls() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {name} { puts \"Hello $name\" }\ngreet World\ngreet Everyone\n";
    lsp.open_ready(&uri, src);
    let result = lsp.references(&uri, 0, 6, true);
    assert!(starts(&result).len() >= 2);
}

#[test]
fn exclude_declaration() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {name} { puts \"Hello $name\" }\ngreet World\n";
    lsp.open_ready(&uri, src);
    let with_decl = starts(&lsp.references(&uri, 0, 6, true));
    let without = starts(&lsp.references(&uri, 0, 6, false));
    assert!(with_decl.len() >= without.len());
}

#[test]
fn find_indented_proc_call() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc greet {} { return }\n    greet\n");
    assert!(start_lines(&lsp.references(&uri, 0, 6, true)).contains(&1));
}

/// A cursor placed
/// directly on a variable's own bareword declaration/write token (a proc
/// parameter, or a `catch script name` result-var reusing an existing
/// variable) must return the full reference set, the same as the same
/// query from any `$name` read of the same variable.
#[test]
fn find_references_from_proc_param_bareword_declaration() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {name} { return $name }\ngreet hi\n";
    lsp.open_ready(&uri, src);
    // Cursor on `name` inside the parameter list, col 12-16.
    let lines = start_lines(&lsp.references(&uri, 0, 13, true));
    assert!(lines.contains(&0), "decl missing: {lines:?}");
}

#[test]
fn find_references_from_catch_resultvar_bareword_include_the_original_declaration() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc resolveSwitch {name def} {\n    catch {foo} name\n    return $name\n}\n";
    lsp.open_ready(&uri, src);
    // Cursor on the catch result-var `name`, line 1 col 16-20.
    let lines = start_lines(&lsp.references(&uri, 1, 17, true));
    assert!(lines.contains(&0), "original decl missing: {lines:?}");
    assert!(
        lines.contains(&2),
        "the later $name read missing: {lines:?}"
    );
}

/// Two more declaring tokens, beyond the proc parameter and `catch` result
/// variable above: a `set` left-hand side and a `foreach` loop variable.
/// The query anchored on the bare declaring word must return exactly what
/// the same query anchored on a `$name` read returns.
///
/// Oracle — tclsh 8.6.16 and 9.0.4: `set y 10; puts $y; puts $y` prints
/// `10` twice, so all three tokens name one cell.
#[test]
fn find_references_from_a_set_lhs_bareword_matches_the_read_anchored_query() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set y 10\nputs $y\nputs $y\n";
    lsp.open_ready(&uri, src);

    // Anchored on the bare `y` of `set y 10` (line 0, col 4).
    let from_decl = starts(&lsp.references(&uri, 0, 4, true));
    // Anchored on the `$y` read (line 1, col 6).
    let from_read = starts(&lsp.references(&uri, 1, 6, true));
    assert_eq!(
        from_decl, from_read,
        "the declaring token and a read of the same variable must answer \
         identically; decl: {from_decl:?} read: {from_read:?}",
    );
    let lines: std::collections::BTreeSet<i64> = from_decl.iter().map(|(l, _)| *l).collect();
    assert!(
        lines.contains(&0) && lines.contains(&1) && lines.contains(&2),
        "all three occurrences must be present: {from_decl:?}",
    );
}

/// The `foreach` loop-variable half, in the shape `etsb.tcl` writes:
/// the loop variable is declared bare and then read through `${cmd}` inside a
/// `subst`ed proc body and a trace's `[list …]` prefix.
///
/// Oracle — tclsh 8.6.16 and 9.0.4: prints `cmd is alpha` / `cmd is beta`.
#[test]
fn find_references_from_a_foreach_loop_variable_bareword_declaration() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set tracecmds {alpha beta}\nforeach cmd $tracecmds {\n    puts \"cmd is $cmd\"\n}\n";
    lsp.open_ready(&uri, src);

    // Anchored on the bare loop variable `cmd` (line 1, col 8).
    let from_decl = starts(&lsp.references(&uri, 1, 8, true));
    // Anchored on the `$cmd` read inside the body (line 2, col 19).
    let from_read = starts(&lsp.references(&uri, 2, 19, true));
    assert_eq!(
        from_decl, from_read,
        "decl: {from_decl:?} read: {from_read:?}",
    );
    let lines: std::collections::BTreeSet<i64> = from_decl.iter().map(|(l, _)| *l).collect();
    assert!(
        lines.contains(&1) && lines.contains(&2),
        "the declaration and the body read must both be present: {from_decl:?}",
    );
    // The `$tracecmds` list word is a different variable and must not be
    // dragged in.
    assert!(
        !from_decl.contains(&(1, 12)),
        "the list word is not a reference to the loop variable: {from_decl:?}",
    );
}

#[test]
fn find_qualified_proc_call_sites() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "namespace eval myns {\n    proc helper {} { return 1 }\n}\nmyns::helper\n::myns::helper\n";
    lsp.open_ready(&uri, src);
    let lines = start_lines(&lsp.references(&uri, 1, 10, true));
    assert!(lines.contains(&3), "{lines:?}");
    assert!(lines.contains(&4), "{lines:?}");
}

#[test]
fn find_proc_call_in_nested_braced_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc greet {} { return }\nif {1} {\n    greet\n}\n";
    lsp.open_ready(&uri, src);
    assert!(start_lines(&lsp.references(&uri, 0, 6, true)).contains(&2));
}

/// `if {$cond}
/// mymod::foo` — an unbraced (bareword) if-body — is a legitimate,
/// statically-known zero-arg call, exactly like a braced `{ mymod::foo }`
/// body. `dispatch_body_arguments` must recurse an unbraced body into
/// `command_invocations` too, or this call site is invisible to
/// `references` while `definition`/`hover` still resolve it fine (they
/// walk independently off the cursor token).
#[test]
fn find_unbraced_if_body_bareword_call_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc foo {} { return 1 }\nif {1} foo\n");
    let lines = start_lines(&lsp.references(&uri, 0, 6, true));
    assert!(lines.contains(&0), "decl missing: {lines:?}");
    assert!(
        lines.contains(&1),
        "unbraced if-body call site missing: {lines:?}"
    );
}

/// The same hazard: `uplevel 1
/// mymod::qux` (unbraced). `handle_uplevel_command` only special-cases a
/// braced body and otherwise falls through to the same generic
/// `ArgRole::Body` dispatch.
#[test]
fn find_unbraced_uplevel_body_bareword_call_site() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc qux {} { return 1 }\nproc caller {} { uplevel 1 qux }\n",
    );
    let lines = start_lines(&lsp.references(&uri, 0, 6, true));
    assert!(lines.contains(&0), "decl missing: {lines:?}");
    assert!(
        lines.contains(&1),
        "unbraced uplevel-body call site missing: {lines:?}"
    );
}

#[test]
fn qualified_calls_do_not_cross_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval a {\n    proc helper {} { return 1 }\n    helper\n}\nnamespace eval b {\n    proc helper {} { return 2 }\n    helper\n}\na::helper\nb::helper\n";
    lsp.open_ready(&uri, src);
    let lines = start_lines(&lsp.references(&uri, 1, 10, true));
    assert!(lines.contains(&2), "{lines:?}");
    assert!(lines.contains(&8), "{lines:?}");
    assert!(!lines.contains(&6), "{lines:?}");
    assert!(!lines.contains(&9), "{lines:?}");
}

// Fully-qualified / relative names in namespaces nested
// two or more levels deep, over the full JSON-RPC protocol (not just the
// tcl-lsp-core unit-test harness): a bareword call from inside a namespace
// nested 2+ levels deep must resolve to its own proc, not one at the top
// level.

#[test]
fn find_qualified_proc_call_in_two_level_nested_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval modelTestVerTool {\n    namespace eval gui {\n        proc specAddButtonPopUp {x y} { return \"$x $y\" }\n    }\n}\n::modelTestVerTool::gui::specAddButtonPopUp 1 2\n";
    lsp.open_ready(&uri, src);
    let lines = start_lines(&lsp.references(&uri, 2, 14, true));
    assert!(lines.contains(&2), "decl missing: {lines:?}");
    assert!(
        lines.contains(&5),
        "fully-qualified call missing: {lines:?}"
    );
}

#[test]
fn find_bare_proc_call_from_inside_two_level_nested_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval modelTestVerTool {\n    namespace eval gui {\n        proc specAddButtonPopUp {x y} { return \"$x $y\" }\n        proc caller {} { return [specAddButtonPopUp 1 2] }\n    }\n}\n";
    lsp.open_ready(&uri, src);
    let lines = start_lines(&lsp.references(&uri, 2, 14, true));
    assert!(lines.contains(&2), "decl missing: {lines:?}");
    assert!(
        lines.contains(&3),
        "bare call from the same 2-level-nested namespace missing: {lines:?}"
    );
}

#[test]
fn issue_923_bind_callback_qualified_and_bare_both_resolve() {
    // The exact shape from
    // https://github.com/bitwisecook/tcl-lsp/issues/923: a proc called from
    // a Tk `bind` callback script by its fully-qualified name (reported as
    // "0 references"), alongside a sibling called by bare name from the
    // same namespace.
    let src = concat!(
        "namespace eval modelTestVerTool {\n",
        "    namespace eval gui {\n",
        "        proc specAddButtonPopUp {x y} { return \"spec $x $y\" }\n",
        "        proc testAddButtonPopUp {x y} { return \"test $x $y\" }\n",
        "        bind $win.fra.tool.buT_specAddIconLarge <ButtonRelease-1> {::modelTestVerTool::gui::specAddButtonPopUp %X %Y}\n",
        "        bind $win.fra.tool.buT_testAddIconLarge <ButtonRelease-1> {testAddButtonPopUp %X %Y}\n",
        "    }\n",
        "}\n",
    );
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let spec_lines = start_lines(&lsp.references(&uri, 2, 14, true));
    assert!(spec_lines.contains(&2), "spec decl missing: {spec_lines:?}");
    assert!(
        spec_lines.contains(&4),
        "spec's fully-qualified bind call site missing: {spec_lines:?}"
    );
    let test_lines = start_lines(&lsp.references(&uri, 3, 14, true));
    assert!(test_lines.contains(&3), "test decl missing: {test_lines:?}");
    assert!(
        test_lines.contains(&5),
        "test's bare bind call site missing: {test_lines:?}"
    );
}

#[test]
fn qualified_calls_do_not_cross_two_level_nested_namespace() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval a {\n    namespace eval b {\n        proc helper {} { return 1 }\n    }\n}\nnamespace eval c {\n    namespace eval d {\n        proc helper {} { return 2 }\n        proc caller {} { return [helper] }\n    }\n}\n";
    lsp.open_ready(&uri, src);
    // ::a::b::helper has no callers.
    let lines_ab = start_lines(&lsp.references(&uri, 2, 14, true));
    assert_eq!(
        lines_ab,
        [2].into_iter().collect(),
        "::a::b::helper must not pick up ::c::d's call: {lines_ab:?}"
    );
    // ::c::d::helper is called once, by its own sibling.
    let lines_cd = start_lines(&lsp.references(&uri, 7, 14, true));
    assert!(lines_cd.contains(&7), "{lines_cd:?}");
    assert!(lines_cd.contains(&8), "{lines_cd:?}");
}

#[test]
fn find_var_refs() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 42\nputs $x\n");
    let s = starts(&lsp.references(&uri, 1, 7, true));
    let expected: std::collections::BTreeSet<(i64, i64)> = [(0, 4), (1, 5)].into_iter().collect();
    assert_eq!(s, expected);
}

#[test]
fn multiple_var_refs() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "set x 1\nset x 2\nputs $x\n");
    let s = starts(&lsp.references(&uri, 2, 6, true));
    let expected: std::collections::BTreeSet<(i64, i64)> =
        [(0, 4), (1, 4), (2, 5)].into_iter().collect();
    assert_eq!(s, expected);
}

#[test]
fn no_refs_for_unknown() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "puts hello\n");
    assert!(starts(&lsp.references(&uri, 0, 6, true)).is_empty());
}

#[test]
fn find_namespace_var_refs() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval myns {\n    variable nsVar 1\n    puts $nsVar\n}\n";
    lsp.open_ready(&uri, src);
    let lines = start_lines(&lsp.references(&uri, 2, 10, true));
    assert!(lines.contains(&1), "{lines:?}");
    assert!(lines.contains(&2), "{lines:?}");
}

#[test]
fn var_refs_respect_shadowing_global_target() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 1\nputs $x\nproc demo {} {\n    set x 2\n    puts $x\n}\ndemo\n";
    lsp.open_ready(&uri, src);
    let s = start_lines(&lsp.references(&uri, 1, 6, true));
    let expected: std::collections::BTreeSet<i64> = [0, 1].into_iter().collect();
    assert_eq!(s, expected);
}

#[test]
fn var_refs_respect_shadowing_local_target() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "set x 1\nputs $x\nproc demo {} {\n    set x 2\n    puts $x\n}\ndemo\n";
    lsp.open_ready(&uri, src);
    let s = start_lines(&lsp.references(&uri, 4, 10, true));
    let expected: std::collections::BTreeSet<i64> = [3, 4].into_iter().collect();
    assert_eq!(s, expected);
}

#[test]
fn superclass_and_mixin_references() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "oo::class create Animal {\n    method speak {} {return noise}\n}\noo::class create Dog {\n    superclass Animal\n    method speak {} {return woof}\n}\noo::class create Cat; oo::define Cat {\n    mixin Animal\n}\n";
    lsp.open_ready(&uri, src);
    let s = starts(&lsp.references(&uri, 0, 17, true));
    assert!(s.contains(&(0, 17)), "definition: {s:?}");
    assert!(s.contains(&(4, 15)), "superclass: {s:?}");
    assert!(s.contains(&(8, 10)), "mixin: {s:?}");
}

/// End-to-end (real server): a `TclOO` instance variable's uses unify across
/// every method body — Find-References on `$n` in one method reaches its
/// declaration and the sibling method's use.
#[test]
fn references_object_variable_unify_across_methods() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // line 1: variable n; line 2: `$n` in get; line 3: `incr n` in bump
    let src = "oo::class create C {\n    variable n\n    method get {} { return $n }\n    method bump {} { incr n }\n}\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(2).unwrap().find("$n").unwrap() as u32 + 1;
    let lines = start_lines(&lsp.references(&uri, 2, col, true));
    assert!(lines.contains(&1), "declaration (line 1): {lines:?}");
    assert!(lines.contains(&2), "`$n` in get (line 2): {lines:?}");
    assert!(
        lines.contains(&3),
        "`incr n` in bump (line 3) must unify: {lines:?}"
    );
}

/// A `TclOO`
/// class body with TWO separate `variable` statements (the real corpus
/// shape — `georgtree_tclopt`'s `::tclopt::Mpfit` declares `variable funct
/// m ftol ...` then, separately, `variable Pars`) needs its per-statement
/// handler to accumulate names across statements rather than assign
/// `class_def.variables = sub_args.to_vec()` per statement — that would
/// let the second statement silently discard every name the first one
/// declared, leaving only the names in the LAST `variable` statement
/// resolvable, even though tclsh 9.0 proves both statements' names are
/// simultaneously live instance variables.
#[test]
fn references_reach_instance_variable_declared_in_a_non_last_variable_statement() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    // line 1: variable funct (from the first `variable` statement);
    // line 2: variable Pars (from the second `variable` statement);
    // line 3: `$funct`/`$Pars` both used in `run`.
    let src = "oo::class create Mpfit {\n    variable funct\n    variable Pars\n    method run {} { return [list $Pars $funct] }\n}\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(3).unwrap().find("$funct").unwrap() as u32 + 1;
    let lines = start_lines(&lsp.references(&uri, 3, col, true));
    assert!(
        lines.contains(&1),
        "funct's own declaration (line 1) must resolve: {lines:?}"
    );
    assert!(
        lines.contains(&3),
        "the `$funct` use itself must unify: {lines:?}"
    );
}

/// End-to-end (real server): a namespace variable's `variable` aliases across
/// procs and its namespace-level declaration unify into one reference set.
#[test]
fn references_namespace_variable_unify_across_procs() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "namespace eval ::app {\n    variable count 0\n    proc bump {} { variable count; incr count }\n    proc get {} { variable count; return $count }\n}\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(3).unwrap().find("$count").unwrap() as u32 + 1;
    let lines = start_lines(&lsp.references(&uri, 3, col, true));
    assert!(
        lines.contains(&1),
        "namespace-level decl (line 1): {lines:?}"
    );
    assert!(lines.contains(&2), "bump alias+use (line 2): {lines:?}");
    assert!(lines.contains(&3), "get alias+use (line 3): {lines:?}");
}

/// End-to-end (real server): an unrelated ordinary `proc pf` sharing an
/// `expr` math-function's bare tail name must not leak into either symbol's
/// references — the two live in entirely separate command tables in real
/// Tcl. Pins the same fix `definition.rs`'s
/// `no_definition_for_mathfunc_call_despite_unrelated_same_named_proc`
/// covers, at the find-references layer.
#[test]
fn references_do_not_cross_between_unrelated_proc_and_mathfunc_override() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = "proc pf {y} { return bogus }\n\
               namespace eval ::nsa::tcl::mathfunc {}\n\
               proc ::nsa::tcl::mathfunc::pf {x} { return 20 }\n\
               namespace eval ::nsa {\n    proc caller {} { return [expr {pf(1)}] }\n}\n";
    lsp.open_ready(&uri, src);

    // References on the mathfunc override's declaration (line 2) must reach
    // the expr call site (line 4), never the unrelated proc (line 0).
    let override_col = src.lines().nth(2).unwrap().rfind("pf").unwrap() as u32;
    let override_lines = start_lines(&lsp.references(&uri, 2, override_col, true));
    assert!(
        override_lines.contains(&4),
        "override references must reach the expr call site: {override_lines:?}"
    );
    assert!(
        !override_lines.contains(&0),
        "override references must not include the unrelated proc: {override_lines:?}"
    );

    // References on the unrelated proc's declaration (line 0) must not
    // include the expr call site, which never dispatches to it.
    let unrelated_col = src.lines().next().unwrap().find("pf").unwrap() as u32;
    let unrelated_lines = start_lines(&lsp.references(&uri, 0, unrelated_col, true));
    assert!(
        !unrelated_lines.contains(&4),
        "unrelated proc's references must not include the expr call site: {unrelated_lines:?}"
    );
}

/// Reduces the real `isEqual`/`tolComp` shape from nico-robert/pix's
/// `test/data_b64.test` — a proc aliases a top-level cell via `global`, and a
/// caller overrides it via a plain `set ::name` before invoking the proc.
/// tclsh proves `tolComp` (via `global`) and `::tolComp` (the caller's
/// `set`) are the identical storage cell, so Find-References from
/// either side must reach both halves — otherwise Rename (which shares the
/// same helper) would silently decouple the two, leaving the caller's
/// override unreachable and `isEqual` falling back to its hardcoded
/// default.
#[test]
fn references_unify_a_procs_global_alias_with_the_callers_canonical_set() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src =
        "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
    lsp.open_ready(&uri, src);
    let col = src.lines().nth(2).unwrap().find("$tolComp").unwrap() as u32 + 1;
    let lines = start_lines(&lsp.references(&uri, 2, col, true));
    assert!(
        lines.contains(&1),
        "the `global tolComp` decl (line 1): {lines:?}"
    );
    assert!(
        lines.contains(&2),
        "the in-proc $tolComp read (line 2): {lines:?}"
    );
    assert!(
        lines.contains(&4),
        "the caller's canonical `set ::tolComp` (line 4) must now be reached: {lines:?}"
    );
}

/// Reduces nico-robert/pix's `test_context.test` (`source [file join [file
/// dirname [info script]] data_b64.test]`, then calls `isEqual` bare) to a
/// literal-`source` control shape — a trivial `source lib.tcl`, no
/// `[info script]`, reproduces the identical shape. `main.tcl` sources
/// `lib.tcl` (which declares `helper`) and calls `helper` itself;
/// `main.tcl` has no local declaration of `helper` to anchor
/// `cross_document_references`'s exclusion of the current document on, so
/// the call under the cursor — in the very document the query was issued
/// from — must not be dropped, returning only `lib.tcl`'s declaration.
#[test]
fn references_reach_the_current_documents_own_call_when_it_has_no_local_declaration() {
    let mut lsp = Lsp::tcl();
    let lib_uri = unique_uri("tcl");
    lsp.open_ready(&lib_uri, "proc helper {} {}\n");
    let main_uri = unique_uri("tcl");
    let main_src = "source lib.tcl\nhelper\n";
    lsp.open_ready(&main_uri, main_src);
    // Cursor on main.tcl's own `helper` call (line 1).
    let lines = start_lines(&lsp.references(&main_uri, 1, 0, true));
    assert!(
        lines.contains(&1),
        "main.tcl's own call site must be reached, not just lib.tcl's decl: {lines:?}"
    );
    assert!(lines.contains(&0), "lib.tcl's decl (line 0): {lines:?}");
    assert_eq!(lines.len(), 2, "{lines:?}");
}

/// `interp alias {} sayHi {}
/// greet` makes every `[sayHi]` a real call site of `greet` — tclsh 9.0.4
/// and 8.6.16 both execute `greet`'s body twice for the two calls below.
/// Find-references must consult the alias table, or a user asking whether
/// `greet` was safe to delete would be told it had no callers.
#[test]
fn references_include_call_sites_spelled_through_an_alias() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {} { return hi }\ninterp alias {} sayHi {} greet\nputs [sayHi]\nputs [sayHi]\n",
    );
    // Line 0: cursor on the `greet` declaration.
    let lines = start_lines(&lsp.references(&uri, 0, 6, true));
    assert!(lines.contains(&0), "decl missing: {lines:?}");
    assert!(
        lines.contains(&2) && lines.contains(&3),
        "both alias call sites must be reported: {lines:?}"
    );
}

/// The reverse direction of the same fact: a query from the alias's own call
/// site resolves through to the target and answers the identical unified set.
#[test]
fn references_from_an_alias_call_site_offer_the_targets_sites() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc greet {} { return hi }\ninterp alias {} sayHi {} greet\nputs [sayHi]\nputs [sayHi]\n",
    );
    // Line 2: cursor on the `sayHi` call.
    let lines = start_lines(&lsp.references(&uri, 2, 6, true));
    assert!(lines.contains(&0), "the target's decl missing: {lines:?}");
    assert!(
        lines.contains(&2) && lines.contains(&3),
        "both alias call sites must be reported: {lines:?}"
    );
}

/// The query direction from the SHADOWED original proc's own
/// declaration.
///
/// Oracle, byte-identical on tclsh 9.0.4 and 8.6.16: the script prints
/// `classic tk::spinbox: .sb`, so `::ttk::spinbox`'s own body never runs
/// from the alias onward and the call is not one of its references.
#[test]
fn references_from_a_shadowed_original_exclude_the_redirected_call() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, ALIAS_SHADOW_SRC);
    // Line 2: cursor on the shadowed `::ttk::spinbox` declaration.
    let lines = start_lines(&lsp.references(&uri, 2, 12, true));
    assert_eq!(
        lines,
        [2].into_iter().collect::<std::collections::BTreeSet<i64>>(),
        "only its own declaration — the alias took the name over: {lines:?}"
    );
}

/// The symmetric direction of the same document stays whole: the alias
/// target's reference set still contains the redirected call site.
#[test]
fn references_from_the_alias_target_still_reach_the_redirected_call() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, ALIAS_SHADOW_SRC);
    // Line 3: cursor on the `::tk::spinbox` declaration.
    let lines = start_lines(&lsp.references(&uri, 3, 12, true));
    assert!(lines.contains(&3), "decl missing: {lines:?}");
    assert!(lines.contains(&4), "alias target word missing: {lines:?}");
    assert!(lines.contains(&5), "redirected call missing: {lines:?}");
}

/// A punctuation-named alias — the corpus shape (`interp alias {} = {} expr`)
/// the identifier-named tests above never exercise.
///
/// tclsh 9.0.4 / 8.6.16: `interp alias {} @ {} tally` then `@` really runs
/// `tally`'s body.
#[test]
fn references_include_call_sites_spelled_through_a_punctuation_alias() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc tally {} { return 1 }\ninterp alias {} @ {} tally\nputs [@]\n",
    );
    let lines = start_lines(&lsp.references(&uri, 0, 6, true));
    assert!(lines.contains(&0), "decl missing: {lines:?}");
    assert!(
        lines.contains(&2),
        "the punctuation alias's call site must be reported: {lines:?}"
    );
}

/// The document shared by the tests above.  Line 2 declares the proc
/// the alias on line 4 displaces; line 5 is the call that really runs
/// `::tk::spinbox`.
const ALIAS_SHADOW_SRC: &str = concat!(
    "namespace eval ::ttk {}\n",
    "namespace eval ::tk {}\n",
    "proc ::ttk::spinbox {w args} { puts \"themed ttk::spinbox: $w $args\" }\n",
    "proc ::tk::spinbox {w args} { puts \"classic tk::spinbox: $w $args\" }\n",
    "interp alias {} ::ttk::spinbox {} ::tk::spinbox\n",
    "::ttk::spinbox .sb -from 0 -to 100\n",
);

/// The `[namespace code [list
/// ProcName]]` callback wrapper Tk's own `library/fontchooser.tcl` uses ten
/// times. tclsh 9.0.4 and 8.6.16 both report the installed trace as
/// `{write {::namespace inscope ::demo Tracer}}` and really dispatch
/// `::demo::Tracer` on a write, so the wrapped word is a genuine call site.
#[test]
fn references_reach_a_namespace_code_list_wrapped_callback() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "namespace eval ::demo {\n    variable S\n    proc Tracer {a b op} { }\n    proc Setup {} {\n        trace add variable S(size) write [namespace code [list Tracer]]\n    }\n}\n",
    );
    // Line 2: cursor on the `Tracer` declaration.
    let lines = start_lines(&lsp.references(&uri, 2, 10, true));
    assert!(lines.contains(&2), "decl missing: {lines:?}");
    assert!(
        lines.contains(&4),
        "the `[namespace code [list Tracer]]` callback site is missing: {lines:?}"
    );
}

/// The same wrapper in a *script* slot — `after` and `fileevent` evaluate
/// their argument as a script, which runs `::namespace inscope ::demo
/// Tracer` (tclsh 8.6.18 / 9.0.4 both dispatch `::demo::Tracer`) (#2610).
#[test]
fn references_reach_a_namespace_code_callback_in_a_script_slot_2610() {
    for slot in ["after 10", "fileevent stdin readable"] {
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(
            &uri,
            &format!(
                "namespace eval ::demo {{\n    proc Tracer {{args}} {{ }}\n    proc Setup {{}} {{\n        {slot} [namespace code [list Tracer]]\n        {slot} [namespace code Tracer]\n    }}\n}}\n"
            ),
        );
        let lines: Vec<i64> = start_lines(&lsp.references(&uri, 1, 10, true))
            .into_iter()
            .collect();
        assert_eq!(lines, vec![1, 3, 4], "{slot}");
    }
}

/// A `my
/// methodName` call written inside a `switch` arm body is a genuine,
/// statically-known call site (tclsh 9.0/8.6-verified) — the real corpus
/// shape (`ticklecharts::chart`'s `Add` dispatcher: `switch ... {
/// barSeries { my AddBarSeries {*}$args } ... }`). `scan_my_method_region`'s
/// `[...]`-substitution recursion must reach a switch arm's braced body too
/// (it isn't a command substitution), or this is invisible to
/// find-references even though go-to-definition (an independent
/// cursor-token walk) already resolves it.
#[test]
fn references_reach_a_my_dispatch_call_inside_a_switch_arm() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "oo::class create widget {\n    method bar {} { return \"bar-value\" }\n    method dispatch {args} {\n        switch -exact -- [lindex $args 0] {\n            bar { my bar {*}[lrange $args 1 end] }\n        }\n    }\n}\n",
    );
    // Line 1: `    method bar {} { return "bar-value" }` — cursor on the
    // `bar` declaration (column 11).
    let lines = start_lines(&lsp.references(&uri, 1, 11, true));
    assert!(lines.contains(&1), "decl missing: {lines:?}");
    assert!(
        lines.contains(&4),
        "the my bar call site inside the switch arm is missing: {lines:?}"
    );
}

/// A registry `VarRead`-role name word is a use site.  A variable
/// is read by more than `$name` — tclsh 9.0.4 / 8.6.16 both print `1` for
/// `proc f {} {set m 1; puts [set m]; puts [info exists m]}; f`, so both bare
/// `m` words really do read the cell.  Find References must report both.
#[test]
fn references_reach_a_var_read_role_name_word() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc f {} {\n    set m 1\n    puts [set m]\n    puts [info exists m]\n}\n",
    );
    // Cursor on the `m` of `set m 1`.
    let lines = start_lines(&lsp.references(&uri, 1, 8, true));
    assert!(lines.contains(&1), "decl missing: {lines:?}");
    assert!(lines.contains(&2), "`[set m]` read missing: {lines:?}");
    assert!(
        lines.contains(&3),
        "`[info exists m]` read missing: {lines:?}"
    );
    // And the same set answers from a cursor on either read word.
    for (line, col) in [(2u32, 14u32), (3, 22)] {
        let from_read = start_lines(&lsp.references(&uri, line, col, true));
        assert!(
            from_read.contains(&1) && from_read.contains(&2) && from_read.contains(&3),
            "the cursor on the read word at ({line},{col}) must answer the whole \
             set: {from_read:?}"
        );
    }
}

/// `::tk::SourceLibFile`'s `$file` read lives inside a
/// `[list …]`-built `namespace eval` body.  The `[…]` is evaluated in the
/// proc's own frame before `namespace eval` enters `::`, so the read is an
/// ordinary use of the parameter, even though the namespace scope claims
/// those bytes — find-references must not answer nothing.
#[test]
fn references_reach_a_parameter_read_inside_a_list_built_namespace_body() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "namespace eval ::tk {}; proc ::tk::SourceLibFile {file} {\n    namespace eval :: [list source [file join $::tk_library $file.tcl]]\n}\n",
    );
    // Cursor on the `file` of `$file` (line 1, columns 61-64).
    let lines = start_lines(&lsp.references(&uri, 1, 62, true));
    assert!(
        lines.contains(&0),
        "the parameter decl is missing: {lines:?}"
    );
    assert!(
        lines.contains(&1),
        "the `$file` read inside the built body is missing: {lines:?}"
    );
}

/// `set ns [namespace qualifiers ::tc::X]` folds through the
/// analyser's constant lattice (the registry `const_fold` engine), so the
/// `${ns}::setdef` head resolves and find-references reaches the indirect
/// call site — the ticklecharts navigation chain's `set`-RHS hop.
#[test]
fn references_reach_a_call_through_a_folded_cmd_subst_constant() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "namespace eval tc { proc setdef {a b} { return 1 } }\nproc user {} {\n    set ns [namespace qualifiers ::tc::X]\n    ${ns}::setdef x y\n}\n",
    );
    // Line 0: `namespace eval tc { proc setdef {a b} … }` — cursor on the
    // `setdef` declaration (column 25).
    let lines = start_lines(&lsp.references(&uri, 0, 25, true));
    assert!(lines.contains(&0), "decl missing: {lines:?}");
    assert!(
        lines.contains(&3),
        "the ${{ns}}::setdef call site is missing: {lines:?}"
    );
}

/// FP guard for the fold above: a whole-module `rename` of the folding
/// head withdraws the constant, so the indirect site must NOT be reported
/// as a reference (soundness: never a manufactured navigation edge).
#[test]
fn references_do_not_reach_the_indirect_site_when_the_head_is_renamed() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "namespace eval tc { proc setdef {a b} { return 1 } }\nproc user {} {\n    set ns [namespace qualifiers ::tc::X]\n    ${ns}::setdef x y\n}\nproc sabotage {} { rename namespace nsx }\n",
    );
    let lines = start_lines(&lsp.references(&uri, 0, 25, true));
    assert!(
        !lines.contains(&3),
        "a renamed fold head must not manufacture a reference: {lines:?}"
    );
}

// Find-references over the two-file `-force` shadow.
//
// The importing document is byte-identical in both tests; only the presence of
// `namespace eval ::src {namespace export helper}` in a sibling file differs,
// and with it which proc the bare `helper` call is a reference *to* (oracle
// tclsh 8.6.14 / 9.0.4 — the transcript is on the matching definition tests).
//
//  line 0  namespace eval src {
//  line 1      proc helper {a b} { return SRC }
//  line 2      proc other {} { return O }
//  line 3      namespace export other
//  line 4  }
//  line 5  namespace eval app {
//  line 6      proc helper {} { return LOCAL }
//  line 7  }
//  line 8  namespace eval app {
//  line 9      namespace import -force ::src::*
//  line 10 }
//  line 11 namespace eval app {
//  line 12     helper
//  line 13 }
const FORCED_SHADOW_MAIN: &str = "namespace eval src {\n    proc helper {a b} { return SRC }\n    proc other {} { return O }\n    namespace export other\n}\nnamespace eval app {\n    proc helper {} { return LOCAL }\n}\nnamespace eval app {\n    namespace import -force ::src::*\n}\nnamespace eval app {\n    helper\n}\n";

#[test]
fn the_shadowed_call_references_the_import_source_when_another_file_exports_it() {
    // TP — with the covering export in a sibling file the call on line 12 is a
    // reference to `::src::helper` (line 1) and **not** to the local
    // `::app::helper` (line 6), which the `-force` import deleted.
    let mut lsp = Lsp::tcl();
    let exports_uri = unique_uri("tcl");
    lsp.open_ready(
        &exports_uri,
        "namespace eval src {\n    namespace export helper\n}\n",
    );
    let main_uri = unique_uri("tcl");
    lsp.open_ready(&main_uri, FORCED_SHADOW_MAIN);
    // From the source declaration: the shadowed call is one of its references.
    let from_src = start_lines(&lsp.references(&main_uri, 1, 9, false));
    assert!(
        from_src.contains(&12),
        "the `-force`d call must reference the import source: {from_src:?}"
    );
    // From the deleted local declaration: it must not claim the call.
    let from_local = start_lines(&lsp.references(&main_uri, 6, 9, false));
    assert!(
        !from_local.contains(&12),
        "a command the import deleted has no call sites: {from_local:?}"
    );
}

#[test]
fn the_unshadowed_call_references_the_local_proc_when_nothing_exports_it() {
    // TN, byte-identical `main.tcl` — nothing exports `helper`, the import
    // binds only `other`, and the call on line 12 belongs to the local
    // `::app::helper` on line 6.
    let mut lsp = Lsp::tcl();
    let unrelated_uri = unique_uri("tcl");
    lsp.open_ready(
        &unrelated_uri,
        "namespace eval other {\n    proc q {} { return Q }\n}\n",
    );
    let main_uri = unique_uri("tcl");
    lsp.open_ready(&main_uri, FORCED_SHADOW_MAIN);
    let from_local = start_lines(&lsp.references(&main_uri, 6, 9, false));
    assert!(
        from_local.contains(&12),
        "the surviving local definition owns the call: {from_local:?}"
    );
    let from_src = start_lines(&lsp.references(&main_uri, 1, 9, false));
    assert!(
        !from_src.contains(&12),
        "an import that bound nothing creates no reference: {from_src:?}"
    );
}

/// `namespace ensemble create -map` inside a proc declared with a
/// fully-qualified name at top level, with no enclosing `namespace eval`, so
/// the ensemble homes to `::app::widget`.
///
/// tclsh 8.6.16 and 9.0.4 agree: the script prints `shown` then
/// `configured:-x 1`, so `::app::widget show` really does dispatch to
/// `::app::widget::Show`, statically determinable from the `-map` literal.
///
/// Go-to-definition and hover resolve on demand against the finished
/// analysis. Find-references enumerates *recorded* invocations, and the
/// live server (which always analyses incrementally, deferring proc
/// bodies) must record one for the dispatch site, or both reference
/// directions silently under-report. This pins that the two directions
/// agree.
#[test]
fn ensemble_dispatch_call_sites_are_found_from_both_directions_923_idx85() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    let src = concat!(
        "namespace eval ::app::widget {\n",                            // 0
        "    variable state 0\n",                                      // 1
        "}\n",                                                         // 2
        "proc ::app::widget::Setup {} {\n",                            // 3
        "    namespace ensemble create -map {\n",                      // 4
        "        show      ::app::widget::Show\n",                     // 5
        "        configure ::app::widget::Configure\n",                // 6
        "    }\n",                                                     // 7
        "}\n",                                                         // 8
        "proc ::app::widget::Show {} { puts \"shown\" }\n",            // 9
        "proc ::app::widget::Configure {args} { puts \"c:$args\" }\n", // 10
        "::app::widget::Setup\n",                                      // 11
        "puts [::app::widget show]\n",                                 // 12
        "::app::widget configure -x 1\n",                              // 13
    );
    lsp.open_ready(&uri, src);

    // Sanity: go-to-definition on the dispatch site already worked, and is the
    // answer references must agree with.
    let def = start_lines(&lsp.definition(&uri, 12, 21));
    assert!(
        def.contains(&9),
        "baseline: `show` must resolve to `proc ::app::widget::Show`: {def:?}",
    );

    // Direction 1 — from the mapped target's own declaration (line 9, `Show`
    // starts at column 20).
    let from_decl = start_lines(&lsp.references(&uri, 9, 21, true));
    assert!(
        from_decl.contains(&12),
        "the `[::app::widget show]` dispatch is missing from the declaration's \
         reference set: {from_decl:?}",
    );
    assert!(
        from_decl.contains(&9) && from_decl.contains(&5),
        "the declaration and the -map target text must both be present: {from_decl:?}",
    );

    // Direction 2 — from the dispatch call site itself (line 12, `show`
    // starts at column 20).
    let from_call = start_lines(&lsp.references(&uri, 12, 21, true));
    assert_eq!(
        from_call, from_decl,
        "both query directions must return the same reference set",
    );

    // And the sibling subcommand written as a plain top-level command (not
    // nested in a `[…]` substitution) resolves the same way.
    let configure_refs = start_lines(&lsp.references(&uri, 10, 21, true));
    assert!(
        configure_refs.contains(&13),
        "the top-level `::app::widget configure` dispatch is missing: \
         {configure_refs:?}",
    );
}

/// TN for the above — a `-map` built with `[list …]` is not a literal
/// mapping, so no `subcommand -> target` fact exists and the dispatch site
/// must stay unattributed. A deliberate abstention, not an oversight: the
/// mapping is genuinely dynamic and guessing would manufacture a navigation
/// edge (and, through rename, an edit) that may not exist at run time.
#[test]
fn a_dynamically_mapped_ensemble_dispatch_is_not_attributed_923_idx85() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        concat!(
            "proc ::app::widget::Setup {} {\n",
            "    namespace ensemble create -map [list show ::app::widget::Show]\n",
            "}\n",
            "proc ::app::widget::Show {} {}\n",
            "::app::widget::Setup\n",
            "::app::widget show\n",
        ),
    );
    let refs = start_lines(&lsp.references(&uri, 3, 21, true));
    assert!(
        !refs.contains(&5),
        "a dynamic -map must not manufacture a navigation edge: {refs:?}",
    );
}

/// A `.test` file that is
/// never opened in the editor and is reached only through a dynamic
/// `glob`+`source` loop the analyser correctly abstains on must still be
/// indexed: `.test` is part of the Tcl source-extension set, so the
/// background workspace scan indexes it and its call sites are visible.
///
/// tclsh 9.0.4: `source lib.tcl; cd test; source all_codeCoverage.tcl`
/// prints `hello from greet` — the `.test` file's bare `greet` call really
/// runs. Committed coverage stops at `collect_tcl_files` / `is_tcl_source`,
/// one layer below the references handler; this drives the whole pipeline.
#[test]
fn find_references_reaches_an_unopened_tcltest_file_923_idx27() {
    let root = crate::common::ScratchDir::at(std::env::temp_dir().join(format!(
        "tcl-lsp-e2e-idx27-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos(),
    )));
    std::fs::create_dir_all(root.join("test")).expect("create workspace root");
    let lib = root.join("lib.tcl");
    std::fs::write(&lib, "proc greet {} { puts \"hello from greet\" }\n").expect("write lib.tcl");
    // Mirrors SpiceGenTcl's all_codeCoverage.tcl: a glob + source loop with no
    // literal source edge into the `.test` file at all.
    std::fs::write(
        root.join("test").join("all_codeCoverage.tcl"),
        "set testFiles [glob -directory [file dirname [info script]] *.test]\n\
         foreach file $testFiles { source $file }\n",
    )
    .expect("write all_codeCoverage.tcl");
    std::fs::write(
        root.join("test").join("a.test"),
        "# never opened in the editor\ngreet\n",
    )
    .expect("write a.test");

    let mut lsp = Lsp::at_workspace_root(&root);
    let uri = tcl_lsp_server::canonical_file_uri(&lib)
        .expect("fixture path has a representable file URI")
        .to_string();
    lsp.open_ready(&uri, &std::fs::read_to_string(&lib).expect("read"));

    // The workspace index is built asynchronously; poll (via
    // `Lsp::await_query_settled`) until the `.test` call site appears, or the
    // budget runs out.
    let result = lsp.await_query_settled(
        Duration::from_secs(20),
        |lsp| lsp.references(&uri, 0, 6, true),
        |result| locations(result).iter().any(|l| l.uri.ends_with("a.test")),
    );
    let refs = locations(&result);
    assert!(
        refs.iter().any(|l| l.uri.ends_with("a.test")),
        "the bare `greet` call in the un-opened .test file must be a reference: \
         {refs:?}",
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// An editor cursor resting just past a word still names it.
#[test]
fn references_and_definition_answer_from_the_end_of_a_name() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, "proc work {} { return 1 }\nputs [work]\n");
    let middle = lsp.references(&uri, 1, 7, true);
    assert_eq!(locations(&middle).len(), 2, "{middle:?}");
    assert_eq!(lsp.references(&uri, 1, 10, true), middle);
    assert_eq!(lsp.references(&uri, 0, 9, true), middle);
    assert_eq!(lsp.definition(&uri, 1, 10), lsp.definition(&uri, 1, 7));
}

/// A call that cannot be followed ends proof, not the listing.
#[test]
fn calls_after_an_unknown_call_are_still_found_from_both_ends() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc work {} { return 1 }\n$callback go\nputs [work]\nwork\n",
    );
    let from_declaration = lsp.references(&uri, 0, 6, true);
    assert_eq!(
        starts(&from_declaration),
        [(0, 5), (2, 6), (3, 0)].into_iter().collect()
    );
    assert_eq!(
        starts(&lsp.references(&uri, 3, 1, true)),
        starts(&from_declaration)
    );
    assert_eq!(
        starts(&lsp.definition(&uri, 2, 7)),
        [(0, 5)].into_iter().collect()
    );
}

/// Asked straight after the declaring file opens, while the first workspace
/// scan still runs, the answer must hold calls in files nobody opened (#3459).
#[test]
fn references_wait_for_the_first_workspace_scan() {
    let root = ScratchDir::at(
        std::env::temp_dir().join(format!("tcl-lsp-e2e-refs-scan-{}", std::process::id())),
    );
    std::fs::create_dir_all(&root).expect("mk workspace root");
    let declaring = "namespace eval ::pkg { proc helper {} {} }\n";
    std::fs::write(root.join("a.tcl"), declaring).expect("write a.tcl");
    for n in 0..20 {
        std::fs::write(root.join(format!("b{n}.tcl")), "puts [::pkg::helper]\n")
            .expect("write a caller");
    }
    let mut lsp = Lsp::with_config_at_root(serde_json::json!({}), &root);
    let uri = tcl_lsp_server::canonical_file_uri(root.join("a.tcl"))
        .expect("a file URI")
        .to_string();
    lsp.open_document(&uri, declaring);
    let found = lsp.references(&uri, 0, 29, false);
    assert_eq!(locations(&found).len(), 20, "{found:?}");
}

/// A file sourced into two namespaces declares one `helper` that both
/// `::x::helper` and `::y::helper` name, so a rename from either caller is the
/// rename of the declaration (#3264).
#[test]
fn rename_from_a_caller_of_a_file_sourced_into_two_namespaces_3264() {
    let root = ScratchDir::at(
        std::env::temp_dir().join(format!("tcl-lsp-e2e-two-ns-{}", std::process::id())),
    );
    std::fs::create_dir_all(&root).expect("mk workspace root");
    let library = "proc helper {} {return 1}\n";
    let main = "namespace eval ::x {source lib.tcl}\nnamespace eval ::y {source lib.tcl}\n\
                puts [::x::helper]\nputs [::y::helper]\n";
    std::fs::write(root.join("lib.tcl"), library).expect("write lib.tcl");
    std::fs::write(root.join("main.tcl"), main).expect("write main.tcl");
    let mut lsp = Lsp::with_config_at_root(serde_json::json!({}), &root);
    let uri_of = |name: &str| {
        tcl_lsp_server::canonical_file_uri(root.join(name))
            .expect("a file URI")
            .to_string()
    };
    let (library_uri, main_uri) = (uri_of("lib.tcl"), uri_of("main.tcl"));
    lsp.open_document(&library_uri, library);
    lsp.open_document(&main_uri, main);
    let from_declaration = rename_edits(&lsp.rename(&library_uri, 0, 6, "aid"));
    assert_eq!(from_declaration[&library_uri].len(), 1);
    assert_eq!(from_declaration[&main_uri].len(), 2);
    for line in [2, 3] {
        assert_eq!(
            rename_edits(&lsp.rename(&main_uri, line, 13, "aid")),
            from_declaration
        );
    }
}

/// After a call on an object nothing proves which command a word runs, and
/// the calls inside later script arguments still count (#2600, #3263).
#[test]
fn references_reach_script_arguments_after_an_object_call_3263() {
    let src = "oo::class create Widget {method m {} {}}\nproc helper {} {}\n\
               set o [oo::object new]\noo::objdefine $o class Widget\nset p [Widget new]\n\
               if {1} { helper }\nforeach x {1} { helper }\nafter 10 { helper }\n\
               after 10 [list helper]\nputs [info class methods Widget]\n";
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(&uri, src);
    let lines: Vec<i64> = start_lines(&lsp.references(&uri, 1, 6, false))
        .into_iter()
        .collect();
    assert_eq!(lines, [5, 6, 7, 8]);
    let lines: Vec<i64> = start_lines(&lsp.references(&uri, 0, 18, false))
        .into_iter()
        .collect();
    assert_eq!(lines, [3, 4, 9]);
}

/// `rename` frees the name of the first `p` and a second `proc` takes it.
/// tclsh 8.6 and 9.0 run `app.tcl` with the second as `p` and the first as
/// `oldp`: they print `newold`.
#[test]
fn a_displaced_procedure_keeps_its_own_references_in_other_files_3569() {
    let mut lsp = Lsp::tcl();
    let lib = unique_uri("tcl");
    let app = unique_uri("tcl");
    let source =
        "proc p {} {return old}\nputs [p]\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n";
    lsp.open_ready(&lib, source);
    lsp.open_ready(&app, "puts [p][oldp]\n");
    let mut in_app = |line: u32| {
        starts(&serde_json::Value::Array(
            lsp.references(&lib, line, 5, true)
                .as_array()
                .into_iter()
                .flatten()
                .filter(|location| location["uri"] == app.as_str())
                .cloned()
                .collect(),
        ))
        .into_iter()
        .collect::<Vec<_>>()
    };
    assert_eq!(in_app(0), [(0, 9)], "the first procedure is `oldp`");
    assert_eq!(in_app(3), [(0, 6)], "the second procedure is `p`");
    assert_eq!(start_lines(&lsp.definition(&app, 0, 6)), [3].into(), "`p`");
    assert_eq!(
        start_lines(&lsp.definition(&app, 0, 9)),
        [0].into(),
        "`oldp`"
    );
}

/// The same two procedures, where the second file sources the first: the
/// example of the issue. tclsh prints `old`, `newold`, `newold`.
#[test]
fn a_sourcing_file_keeps_two_successive_procedures_apart_3569() {
    let mut lsp = Lsp::tcl();
    let lib = unique_uri("tcl");
    let app = unique_uri("tcl");
    lsp.open_ready(
        &lib,
        "proc p {} {return old}\nputs [p]\nrename p oldp\nproc p {} {return new}\nputs [p][oldp]\n",
    );
    let name = lib.rsplit('/').next().unwrap();
    lsp.open_ready(&app, &format!("source {name}\nputs [p][oldp]\n"));
    let mut listed = |uri: &str, line: u32, character: u32| {
        let locations = lsp.references(uri, line, character, true);
        let mut found: Vec<(bool, u64, u64)> = locations
            .as_array()
            .into_iter()
            .flatten()
            .map(|location| {
                let start = &location["range"]["start"];
                (
                    location["uri"] == app.as_str(),
                    start["line"].as_u64().unwrap(),
                    start["character"].as_u64().unwrap(),
                )
            })
            .collect();
        found.sort_unstable();
        found
    };
    let first = [
        (false, 0, 5),
        (false, 1, 6),
        (false, 2, 7),
        (false, 4, 9),
        (true, 1, 9),
    ];
    let second = [(false, 3, 5), (false, 4, 6), (true, 1, 6)];
    assert_eq!(listed(&lib, 0, 5), first, "the first `p`");
    assert_eq!(listed(&lib, 2, 9), first, "its new name in `rename`");
    assert_eq!(listed(&app, 1, 9), first, "`oldp` in the sourcing file");
    assert_eq!(listed(&lib, 3, 5), second, "the second `p`");
    assert_eq!(listed(&app, 1, 6), second, "`p` in the sourcing file");
    let mut declared = |character: u32| {
        let found = lsp.definition(&app, 1, character);
        assert_eq!(found[0]["uri"], lib.as_str(), "{found}");
        start_lines(&found)
    };
    assert_eq!(declared(9), [0].into(), "`oldp` is the first `p`");
    assert_eq!(declared(6), [3].into(), "`p` is the second one");
}

/// A bare `p` in a namespace with a `p` of its own is not the global one.
#[test]
fn a_displaced_procedure_leaves_another_namespaces_calls_alone_3569() {
    let mut lsp = Lsp::tcl();
    let uri = unique_uri("tcl");
    lsp.open_ready(
        &uri,
        "proc p {} {return old}\nnamespace eval other {\n    proc p {} {return own}\n    p\n}\n\
        rename p oldp\nproc p {} {return new}\nputs [p][oldp]\n",
    );
    let mut lines = |line: u32, character: u32| -> Vec<i64> {
        starts(&lsp.references(&uri, line, character, true))
            .into_iter()
            .map(|(line, _)| line)
            .collect()
    };
    assert_eq!(lines(0, 5), [0, 5, 7], "the displaced `::p`");
    assert_eq!(lines(2, 9), [2, 3], "`::other::p`");
    assert_eq!(lines(3, 4), [2, 3], "its own call");
}

/// Two files that displace their own `p` at the same offset.
#[test]
fn displaced_procedures_of_two_files_stay_apart_3569() {
    let mut lsp = Lsp::tcl();
    let app = unique_uri("tcl");
    let [first, second] = ["olda", "oldb"].map(|new| {
        let uri = unique_uri("tcl");
        lsp.open_ready(
            &uri,
            &format!("proc p {{}} {{return 1}}\nrename p {new}\nproc p {{}} {{return 2}}\n"),
        );
        uri
    });
    lsp.open_ready(&app, "olda\noldb\n");
    for (line, expected) in [(0, &first), (1, &second)] {
        let found = lsp.definition(&app, line, 1);
        assert_eq!(start_lines(&found), [0].into(), "{found}");
        assert_eq!(found.as_array().map(Vec::len), Some(1), "{found}");
        assert_eq!(found[0]["uri"], **expected, "{found}");
        let listed = lsp.references(expected, 0, 5, true);
        let in_app: Vec<_> = listed
            .as_array()
            .into_iter()
            .flatten()
            .filter(|location| location["uri"] == app.as_str())
            .map(|location| location["range"]["start"]["line"].as_u64())
            .collect();
        assert_eq!(in_app, [Some(u64::from(line))], "{listed}");
    }
}
