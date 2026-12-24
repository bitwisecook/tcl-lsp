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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_ide_model::positions::LspRange;
use tcl_ide_nav::references::{HighlightKind, document_highlights, references};

fn analyse(source: &str) -> AnalysisResult {
    let mut analyser = Analyser::new();
    analyser.analyse(source, "tcl8.6").clone()
}

#[test]
fn references_from_in_proc_global_alias_reach_the_callers_canonical_set() {
    super::install_surfaces();
    // Reduces the real `isEqual`/`tolComp` shape from
    // nico-robert/pix's test/data_b64.test — a proc aliases a top-level
    // cell via `global`, and the caller overrides it via a plain `set
    // ::name` before invoking the proc. tclsh proves `tolComp` (via
    // `global`) and `::tolComp` (the caller's `set`) are the identical
    // storage cell. Querying from the in-proc `$tolComp` read must reach
    // the caller's `set ::tolComp`: `collect_alias_spans` on its own finds
    // *other aliases* of the same target, never the target's own canonical
    // (non-aliased) declaration.
    let src =
        "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
    let analysis = analyse(src);
    // Cursor on the `$tolComp` read inside the proc (line 2, col 14).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        2,
        14,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&1),
        "the `global tolComp` decl itself must still be present: {refs:?}"
    );
    assert!(
        lines.contains(&2),
        "the in-proc $tolComp read must still be present: {refs:?}"
    );
    assert!(
        lines.contains(&4),
        "the caller's canonical `set ::tolComp 0.05` must now be reached: {refs:?}"
    );
}

#[test]
fn references_unify_global_alias_and_canonical_set_when_the_set_is_unqualified() {
    super::install_surfaces();
    // A second repro: an *unqualified* `set tolComp
    // 0.05` at global scope reproduces the identical split, ruling out
    // the `::`-prefix as the sole cause — `set`'s binding never
    // calls `set_var_link_target` regardless of how the name is spelled,
    // so the shape is the same either way.
    let src = "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset tolComp 0.05\nuse\n";
    let analysis = analyse(src);
    // Cursor on the unqualified `set tolComp` declaration (line 4, col 6).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&4), "the caller's own decl: {refs:?}");
    assert!(
        lines.contains(&1),
        "the in-proc `global tolComp` decl must be reached even from an unqualified set: {refs:?}"
    );
    assert!(
        lines.contains(&2),
        "the in-proc $tolComp read must be reached even from an unqualified set: {refs:?}"
    );
}

#[test]
fn references_from_the_callers_canonical_set_reach_the_in_proc_global_alias() {
    super::install_surfaces();
    // The reverse direction of the test above: querying from the caller's
    // own `set ::tolComp` must not return only its own 2 spans (decl + any
    // top-level reads) and miss every in-proc `global tolComp` occurrence,
    // which is what a plain `set` — with no `link_target` of its own to
    // search alias records by — would otherwise do.
    let src =
        "proc use {} {\n    global tolComp\n    return $tolComp\n}\nset ::tolComp 0.05\nuse\n";
    let analysis = analyse(src);
    // Cursor on the `set ::tolComp` declaration (line 4, col 8, inside
    // "tolComp" — `set ::tolComp 0.05` has "tolComp" starting at col 6).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        8,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&4),
        "the caller's own decl must still be present: {refs:?}"
    );
    assert!(
        lines.contains(&1),
        "the in-proc `global tolComp` decl must now be reached: {refs:?}"
    );
    assert!(
        lines.contains(&2),
        "the in-proc $tolComp read must now be reached: {refs:?}"
    );
}

#[test]
fn references_skip_a_same_named_untyped_variable_in_another_scope() {
    super::install_surfaces();
    // FP guard for the lattice half of the scan: the lattice types `b`
    // inside `::mk` only (`by_scope`); a same-named integer in `::other`
    // must not become a reference — the scope-keyed map is exactly what
    // stops the bare-name collision.
    let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                   oo::class create B { method greet {} { ::return \"hi\" } }\n\
                   proc mk {} { set a [A new]\n  set b [$a make]\n  $b greet }\n\
                   proc other {} { set b 7\n  $b greet }\n";
    let analysis = analyse(src);
    // Cursor on the `greet` declaration (line 1, col 29).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        29,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&4),
        "the lattice-typed site inside ::mk is missing: {refs:?}"
    );
    assert!(
        !lines.contains(&6),
        "::other's `b` is an untyped integer; its `$b greet` must not be \
             a reference: {refs:?}"
    );
}

#[test]
fn references_for_a_multi_list_foreach_second_varlist_now_reach_every_use() {
    super::install_surfaces();
    // Unless the first loop's own `name` (the second varList of `foreach
    // dirName {...} name {...} {...}`) is bound, `references()` from *any*
    // use inside the first loop's body falls through to whatever *other*
    // same-named `VarDef` exists anywhere in the flat top-level scope
    // — here, a second, later, textually unrelated `foreach name
    // {...}` — returning only that second loop's own 2 spans and
    // omitting every actual first-loop span, including the query site
    // itself. `foreach` (like `if`/`set`) introduces no new analyser
    // scope (correctly modelling Tcl's lack of block scoping), so at
    // the top level these two loops' `name` genuinely share one global
    // storage cell — same as any two sequential top-level `set name
    // ...` statements — so the correct reference set spans
    // *both* loops, not just the first: the bug was under-reporting
    // (missing the first loop's spans entirely), not over-reporting.
    let src = "foreach dirName {src src {src core}} name {alpha beta gamma} {\n    puts \"$dirName $name\"\n    if {$name eq \"pixutils\"} { puts skip }\n}\nforeach name {examples color changes} {\n    puts $name.ruff\n}\n";
    let analysis = analyse(src);
    // Cursor on the first loop's own `$name` read (line 1, col 21) —
    // the exact query shape the finding's own repro used.
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        21,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&0),
        "the first loop's own `name` decl (line 0) must no longer be missing: {refs:?}"
    );
    assert!(
        lines.contains(&1),
        "the query site itself (line 1): {refs:?}"
    );
    assert!(
        lines.contains(&2),
        "the first loop's other in-body use (line 2): {refs:?}"
    );
    assert!(
        lines.contains(&4) && lines.contains(&5),
        "the second loop shares the same global cell (no block scoping) so its spans stay unified too: {refs:?}"
    );
}

#[test]
fn references_do_not_conflate_unrelated_same_named_cells_in_different_namespaces() {
    super::install_surfaces();
    // FP guard: the canonical-cell fold-in must
    // still be exact-qualified-name matched — two unrelated top-level
    // `tolComp` cells living in different namespaces, neither aliasing
    // the other, must never be unioned together just because they share
    // a bare name.
    let src = "namespace eval A {\n    variable tolComp 1\n}\nnamespace eval B {\n    variable tolComp 2\n}\n";
    let analysis = analyse(src);
    // Cursor on `A::tolComp`'s declaration (line 1, col 13).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        13,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert_eq!(
        lines,
        vec![1],
        "an unrelated same-named cell in a different namespace must not be pulled in: {refs:?}"
    );
}

#[test]
fn references_to_var_includes_definition_and_uses() {
    super::install_surfaces();
    let src = "set x 1\nputs $x\nputs $x\n";
    let analysis = analyse(src);
    // Cursor on `$x` first reference.
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        7,
        &analysis,
        true,
    );
    // The analyser may or may not record the literal `$x`
    // as a reference depending on lowering; at minimum the
    // declaration should land in the result list.
    assert!(!refs.is_empty(), "{refs:?}");
    assert!(refs.iter().any(|r| r.start_line == 0));
}

#[test]
fn references_from_catch_resultvar_bareword_include_the_original_declaration() {
    super::install_surfaces();
    // TP — the finding's other confirmed shape: a `catch script name`
    // result-var reuses an existing variable; a cursor placed on its
    // own bareword token must still surface the full reference set,
    // including the original declaration.
    let src = "proc resolveSwitch {name def} {\n    catch {error boom} name\n    return $name\n}\n";
    let analysis = analyse(src);
    // Cursor on the catch result-var `name` (line 1, col 23-27).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        24,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "original decl missing: {refs:?}");
    assert!(
        lines.contains(&2),
        "the later `$name` read missing: {refs:?}"
    );
}

#[test]
fn references_from_proc_param_bareword_declaration_include_every_use() {
    super::install_surfaces();
    // TP — a cursor on a proc parameter's own bareword name (not a
    // `$`-prefixed read) must return the same reference set a query from
    // any `$name` read resolves.
    let src = "proc greet {name} { return $name }\ngreet hi\n";
    let analysis = analyse(src);
    // Cursor on `name` inside the parameter list (col 12-16).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        13,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(
        lines.contains(&0) && refs.len() >= 2,
        "read missing: {refs:?}"
    );
}

#[test]
fn caller_frame_reference_is_reported_by_the_public_provider() {
    super::install_surfaces();
    let source = "proc setdef {d} {upvar 1 $d dst; set dst SET}\nproc caller {} {setdef shared; puts $shared}\n";
    let analysis = analyse(source);
    let offset = u32::try_from(source.find("$shared").expect("caller read") + 1).unwrap();
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    let refs = references(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        position.line,
        position.character.get(),
        &analysis,
        true,
    );
    assert!(!refs.is_empty(), "caller variable references: {refs:?}");
    assert!(refs.iter().any(|range| range.start_line == 1), "{refs:?}");
}

#[test]
fn references_exclude_decl_when_flag_false() {
    super::install_surfaces();
    let source = "proc greet {} {}\ngreet\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let with_decl = references(source, profile, 1, 2, &analysis, true);
    let without_decl = references(source, profile, 1, 2, &analysis, false);
    assert!(with_decl.len() > without_decl.len());
}

#[test]
fn references_to_unknown_word_empty() {
    super::install_surfaces();
    let source = "puts hello\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    assert_eq!(
        references(source, profile, 0, 6, &analysis, true),
        [] as [tcl_ide_model::positions::LspRange; 0]
    );
}

#[test]
fn resolved_qualified_name_matches_call_site_from_namespace() {
    super::install_surfaces();
    let source = "proc ::greet {} {}\nnamespace eval ::myns {\n    greet\n}\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = references(source, profile, 0, 8, &analysis, true);
    assert!(
        refs.len() >= 2,
        "expected procedure declaration and namespace call site: {refs:?}"
    );
}

#[test]
fn references_from_opt_proc_declaration_reach_the_call_site() {
    super::install_surfaces();
    let source = "package require opt\n::tcl::OptProc greet {child -use -display} { return $child }\ngreet foo\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = references(source, profile, 1, 15, &analysis, true);
    let lines: Vec<u32> = refs.iter().map(|range| range.start_line).collect();
    assert!(lines.contains(&1), "declaration missing: {refs:?}");
    assert!(lines.contains(&2), "call site missing: {refs:?}");
}

#[test]
fn references_drop_a_call_after_a_namespace_forget() {
    super::install_surfaces();
    // TN, the `namespace forget` behaviour — the alias the import installed is
    // gone by the time the second `p` runs (oracle: `invalid command
    // name "p"`), so that call is not a reference to `::src::p`. The
    // call *before* the forget still is.
    let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n    p\n    namespace forget ::src::p\n    p\n}\n";
    let analysis = analyse(src);
    // Cursor on the `p` declaration (line 1, col 9).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(
        lines.contains(&6),
        "the call before the forget is still a reference: {refs:?}"
    );
    assert!(
        !lines.contains(&8),
        "the call after the forget reaches no command: {refs:?}"
    );
}

#[test]
fn references_reach_a_call_whose_head_folds_braced_and_interpolated_names() {
    super::install_surfaces();
    let src = "proc WRONG:RIGHT:SCALAR {} {return hit1}\nset n WRONG; set {$n} RIGHT; set {scalar(open} SCALAR; ${n}:${$n}:${scalar(open}\n";
    let analysis = Analyser::new().analyse(src, "tcl").clone();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = references(src, profile, 0, 6, &analysis, true);
    let call = u32::try_from(src.rfind("${n}:").unwrap() - src.find('\n').unwrap() - 1).unwrap();
    assert!(
        refs.iter()
            .any(|r| r.start_line == 1 && r.start_character == call),
        "the folded command word is a call of the procedure: {refs:?}"
    );
    let stale = src.replace("RIGHT", "OTHER");
    assert!(
        references(&stale, profile, 0, 6, &analysis, true)
            .iter()
            .all(|r| r.start_line != 1),
        "a changed source withdraws the folded call"
    );
}

#[test]
fn references_reach_the_call_site_from_the_stale_original_in_a_foreach_rename_reinstall_idiom() {
    super::install_surfaces();
    // TN — mirroring the same-file precedent set by
    // `references_reach_the_call_site_from_a_shadowed_duplicate_proc_decl_same_document`:
    // the `tk/library/accessibility.tcl` rename-and-reinstall idiom moves
    // the original `button` to `::tk::accessible::orig_button` and installs
    // a wrapper under the old name, so the later `button .b1` runs the
    // wrapper (tclsh 8.6/9.0 return `wrapped`). The stale original is not
    // what that call reaches, and its references must not claim it.
    let src = "proc button {args} {return orig_button}\n\
                   proc entry {args} {return orig_entry}\n\
                   namespace eval ::tk::accessible {\n    \
                   foreach wtype {button entry} {\n        \
                   rename ::$wtype ::tk::accessible::orig_$wtype\n        \
                   proc ::$wtype {args} {return wrapped}\n    \
                   }\n\
                   }\n\
                   set r1 [button .b1]\n\
                   set r2 [entry .e1]\n";
    let analysis = analyse(src);
    // Cursor on the STALE original `proc button` declaration (line 0).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "the declaration itself: {refs:?}");
    assert!(
        !lines.contains(&5) && !lines.contains(&8),
        "neither the wrapper nor its call reaches the original: {refs:?}"
    );
}

#[test]
fn references_include_unbraced_if_body_bareword_call() {
    super::install_surfaces();
    // TP — `if {$cond} mymod::foo` (an unbraced if-then body — a single,
    // statically-known bareword, valid Tcl and used ~50 times in the
    // nico-robert_ticklecharts corpus this way) is invisible to
    // `command_invocations` whenever `analyse_body` recurses only a braced
    // (`Str`-kind) body, and `references` from the
    // declaration then misses it — go-to-definition and hover
    // still found it (they resolve independently off the cursor
    // token), producing a dangerous asymmetry: a `rename` built on
    // this same list would silently miss rewriting the call site.
    let src = "proc foo {} { return 1 }\nif {1} foo\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(
        lines.contains(&1),
        "unbraced if-body call site missing: {refs:?}"
    );
}

#[test]
fn references_keep_a_wildcard_imported_call_after_a_later_export_clear() {
    super::install_surfaces();
    // TP, direction A — the import bound `p` while `::src`
    // still exported it; the later `namespace export -clear` does not
    // revoke that alias (oracle tclsh 8.6.14/9.0.4: `::dst::p` still
    // runs, `info commands ::dst::*` still lists it). Without the
    // per-import-site snapshot the export gate reads the *final* export
    // set — which the `-clear` has emptied — and find-references silently
    // drops this real call site.
    let src = "namespace eval src {\n    proc p {} { return P }\n    namespace export p\n}\nnamespace eval dst {\n    namespace import ::src::*\n    p\n}\nnamespace eval src {\n    namespace export -clear\n}\n";
    let analysis = analyse(src);
    // Cursor on the `p` declaration (line 1, col 9).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(
        lines.contains(&6),
        "the imported call site must survive a later `-clear`: {refs:?}"
    );
}

#[test]
fn references_drop_a_conflicting_unforced_imports_call_site() {
    super::install_surfaces();
    // FP guard (CRITICAL), the import-conflict behaviour — `::dst` already has
    // its own `p`, so the non-`-force` import errors and installs
    // nothing (oracle: `can't import command "p": already exists`, and
    // `namespace origin ::dst::p` → `::dst::p`). The bare `p` inside
    // `::dst` runs the *local* proc and is not a reference to `::src::p`.
    let src = "namespace eval src {\n    proc p {} { return SRC }\n    namespace export p\n}\nnamespace eval dst {\n    proc p {} { return LOCAL }\n    namespace import ::src::*\n    p\n}\n";
    let analysis = analyse(src);
    // Cursor on `::src::p`'s declaration (line 1, col 9).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(
        !lines.contains(&7),
        "a failed import makes no call site of the source: {refs:?}"
    );
}

#[test]
fn references_include_bare_call_to_a_proc_installed_into_oo_helpers() {
    super::install_surfaces();
    // A proc
    // installed directly into `::oo::Helpers` (the documented "TclOO
    // Tricks" idiom — nico-robert/ticklecharts installs `classvar` /
    // `callback` this way) becomes bare-callable from every TclOO
    // method body in the program via TclOO's own fixed runtime
    // namespace path. tclsh9.0/8.6 both prove the bare `classvar hits`
    // call genuinely dispatches to `::oo::Helpers::classvar` —
    // find-references must reach it, not just the declaration.
    let src = "proc ::oo::Helpers::classvar {name} {\n    set ns [uplevel 1 {my getONSClass}]\n    tailcall namespace upvar $ns $name $name\n}\noo::class create Counter {\n    variable _label\n    constructor {label} { set _label $label }\n    method getONSClass {} { return [self class] }\n    method bump {} {\n        classvar hits\n        incr hits\n        return \"$_label:$hits\"\n    }\n}\n";
    let analysis = analyse(src);
    // Cursor on the `classvar` declaration (line 0, col 20).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        20,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(
        lines.contains(&9),
        "the bare classvar call site inside the method body is missing: {refs:?}"
    );
}

#[test]
fn references_exclude_a_wildcard_imported_call_the_import_predates_the_export_of() {
    super::install_surfaces();
    // FP guard (CRITICAL), direction B — `::src` exports `p`
    // only *after* `::dst` imported `::src::*`, so real Tcl never binds
    // `::dst::p` at all (oracle: `invalid command name "::dst::p"`) and
    // the bare `p` inside `::dst` is not a call to `::src::p`. Reading
    // the final export set would report it as one.
    let src = "namespace eval src {\n    proc p {} { return P }\n}\nnamespace eval dst {\n    namespace import ::src::*\n    p\n}\nnamespace eval src {\n    namespace export p\n}\n";
    let analysis = analyse(src);
    // Cursor on the `p` declaration (line 1, col 9).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(
        !lines.contains(&5),
        "an export written after the import must not make the bare call a \
             reference: {refs:?}"
    );
}

#[test]
fn references_include_a_call_through_an_import_chain() {
    super::install_surfaces();
    // TP, the import-chain behaviour — `::A` imports `::B::*`, `::B`
    // imported `::C::*` and re-exported; the bare `p` in `::A` runs
    // `::C::p` (oracle: `namespace origin ::A::p` → `::C::p`), so it is
    // a reference to it. The middle hop is in no `all_procs`, so a
    // single-hop walk finds nothing.
    let src = "namespace eval C {\n    proc p {} { return CP }\n    namespace export p\n}\nnamespace eval B {\n    namespace import ::C::*\n    namespace export p\n}\nnamespace eval A {\n    namespace import ::B::*\n    p\n}\n";
    let analysis = analyse(src);
    // Cursor on `::C::p`'s declaration (line 1, col 9).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(
        lines.contains(&10),
        "the chained bare call is a reference to ::C::p: {refs:?}"
    );
}

#[test]
fn references_do_not_include_the_renames_new_word() {
    super::install_surfaces();
    // FP guard — `rename OLD NEW`'s `NEW` word is not itself a
    // reference to `OLD`'s proc; only `OLD` is. A bare later call to
    // `NEW` reaches the target through the rename *link* (a
    // cross-document concern — see `workspace_index.rs`'s
    // `rename_new_name_call_site_references_the_old_command`), not
    // through this same-document text-reference scan.
    let src = "proc helperFunc {x} { return [expr {$x * 2}] }\nrename helperFunc renamedFunc\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert_eq!(lines, vec![0, 1], "{refs:?}");
}

#[test]
fn references_do_not_include_unexported_sibling_wildcard_call_same_document() {
    super::install_surfaces();
    // FP guard — the unexported sibling must not surface as a reference
    // through the wildcard import either.
    let src = "namespace eval Foo {\n    proc bar {} { return 1 }\n    proc other {} { return 2 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nother\n";
    let analysis = analyse(src);
    // Cursor on the `other` declaration (line 2, col 9).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        2,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert_eq!(lines, vec![2], "only the declaration itself: {refs:?}");
}

#[test]
fn references_include_unbraced_uplevel_body_bareword_call() {
    super::install_surfaces();
    // TP — `uplevel 1 qux` (unbraced) runs in the caller's frame and
    // namespace: called from the global level it reaches `::qux`
    // (tclsh 8.4–9.1 print `1`); from `::ns` with its own `qux` the same
    // body prints `NS`, so an uncalled `caller` proves no target.
    let src = "proc qux {} { return 1 }\nproc caller {} { uplevel 1 qux }\ncaller\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(
        lines.contains(&1),
        "unbraced uplevel-body call site missing: {refs:?}"
    );
}

#[test]
fn references_reach_a_proc_dispatched_through_an_eval_of_a_list_computed_var() {
    super::install_surfaces();
    // `eval $cmdD`, where `$cmdD` is built via `[list greetD World]`, is a
    // real call site: without the constant-value dispatch it is invisible
    // and only the declaration comes back.
    let src = "proc greetD {n} {puts \"D $n\"}\nset cmdD [list greetD World]\neval $cmdD\n";
    let analysis = analyse(src);
    // Line 0 — cursor on `greetD`'s declaration name (col 6).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(
        lines.contains(&1),
        "the `greetD` word inside `[list greetD World]` must be reachable too: {refs:?}"
    );
}

#[test]
fn references_reach_a_call_whose_head_folds_a_nested_list() {
    super::install_surfaces();
    let src = "proc {WRONG RIGHT} {} {return hit2}\nset n WRONG; set {$n} RIGHT; set result [list $n [list ${$n}]]; $result\n";
    let analysis = Analyser::new().analyse(src, "tcl").clone();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = references(src, profile, 0, 6, &analysis, true);
    let call = u32::try_from(src.rfind("$result").unwrap() - src.find('\n').unwrap() - 1).unwrap();
    assert!(
        refs.iter()
            .any(|r| r.start_line == 1 && r.start_character == call),
        "the folded command word is a call of the procedure: {refs:?}"
    );
}

#[test]
fn references_reach_the_call_site_from_a_shadowed_duplicate_proc_decl_same_document() {
    super::install_surfaces();
    // TN-shaped guard: the second `proc` replaces the first before any
    // call, so the call reaches only the winner (tclsh 8.4-9.1 print
    // `TWO`). The superseded declaration keeps its own span and gains
    // neither the winner nor the call. Pinned so the cross-document tier
    // cannot change this same-document answer.
    let src = "proc List2array {lst} { return ONE }\nproc List2array {lst} { return TWO }\nList2array x\n";
    let analysis = analyse(src);
    // Cursor on the SHADOWED (first) declaration (line 0, col 6).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert_eq!(lines, vec![0], "only the superseded declaration: {refs:?}");
}

#[test]
fn references_include_a_forced_imports_call_site() {
    super::install_surfaces();
    // TP, the other half of the row above — with `-force` the import
    // replaces the local `p`, so the bare call *is* a reference to
    // `::src::p` (oracle: `namespace origin ::dst::p` → `::src::p`).
    let src = "namespace eval src {\n    proc p {} { return SRC }\n    namespace export p\n}\nnamespace eval dst {\n    proc p {} { return LOCAL }\n    namespace import -force ::src::*\n    p\n}\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        9,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&7),
        "a `-force` import makes the bare call a reference to the source: {refs:?}"
    );
}

#[test]
fn references_to_proc_include_decl_and_calls() {
    super::install_surfaces();
    let src = "proc greet {} {}\ngreet\ngreet\n";
    let analysis = analyse(src);
    // Cursor on the first `greet` reference (line 1).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        2,
        &analysis,
        true,
    );
    assert!(refs.len() >= 2, "expected decl + call sites: {refs:?}");
    // First entry is the declaration on line 0.
    assert_eq!(refs[0].start_line, 0);
}

#[test]
fn references_include_the_renames_own_old_word() {
    super::install_surfaces();
    // TP — `rename OLD NEW`'s own
    // `OLD` word is a genuine reference to the proc it names
    // (tclsh9.0/8.6-verified: `rename` requires `OLD` to exist,
    // "can't rename ...: command doesn't exist" otherwise) — the real
    // corpus shape is a tcltest `-setup`/`-body`/`-cleanup` idiom
    // (georgtree_tclopt test/arbitaryTest.tcl:46/113's `proc gaussfunc`
    // / `rename gaussfunc ""`). Go-to-definition/hover resolve this token
    // through their own cursor-token walk; if `references` missed it, a
    // rename built on the same list would leave the occurrence pointing at
    // a now-nonexistent command — a passing tcltest then crashes with
    // "can't delete ...: command doesn't exist" purely from applying the
    // LSP's own rename edit.
    let src =
        "proc helperFunc {x} { return [expr {$x * 2}] }\nhelperFunc 21\nrename helperFunc \"\"\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(lines.contains(&1), "call site missing: {refs:?}");
    assert!(
        lines.contains(&2),
        "rename's own OLD word missing: {refs:?}"
    );
}

#[test]
fn references_resolve_a_constant_var_body_through_its_real_value_not_its_literal_text() {
    super::install_surfaces();
    // Was an FP guard against treating `$cb` as a static call to a
    // command literally *named* `$cb` — that concern still holds (this
    // test's own name reflects it), but real tclsh9.0/8.6-verified
    // behaviour is that `if {1} $cb` (a bare-`$var` `if`-body, evaluated
    // as a script exactly like `eval`/`uplevel`'s bodies) genuinely
    // calls `foo` when `$cb` holds that constant value — printing
    // "CALLED" for a `proc foo {} { puts CALLED }`. The analyser wires up
    // exactly this dispatch (`dispatch_one_body_argument`'s
    // `TokenType::Var` branch, generic across every `ArgRole::Body`
    // argument, not just `eval`/`uplevel`'s), so `foo`'s own reference
    // set correctly grows to include this call site — the failure mode
    // this test now guards is a *literal* `$cb`-named command
    // reference ever appearing, which never happens (there is no such
    // command in `all_procs` to resolve to).
    let src = "proc foo {} { return 1 }\nset cb foo\nif {1} $cb\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&0), "decl missing: {refs:?}");
    assert!(
        lines.contains(&2),
        "`if {{1}} $cb` really does dispatch to `foo` (tclsh9.0/8.6-verified) \
             and must be found: {refs:?}"
    );
}

#[test]
fn references_exclude_a_top_level_bare_call_with_the_same_name_as_an_oo_helpers_proc() {
    super::install_surfaces();
    // FP guard: a bare call outside any TclOO
    // method body must not be treated as reaching a proc installed in
    // `::oo::Helpers` — real tclsh raises "invalid command name" there
    // (`::oo::Helpers` is on a *method body's* runtime namespace path
    // only, never the global one) — only a call genuinely inside a
    // method body's own runtime namespace path does.
    let src = "proc ::oo::Helpers::classvar {name} {}\nclassvar hits\n";
    let analysis = analyse(src);
    // Cursor on the `::oo::Helpers::classvar` declaration (line 0, col 20).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        20,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert_eq!(
        lines,
        vec![0],
        "a top-level bare call outside any method body must not be linked: {refs:?}"
    );
}

#[test]
fn document_highlights_proc_decl_is_text() {
    super::install_surfaces();
    let src = "proc greet {} {}\ngreet\n";
    let analysis = analyse(src);
    let highlights = document_highlights(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        6,
        &analysis,
    );
    // Declaration on line 0 should be Text — procs carry no Write/Read
    // distinction (only variables do).
    let line0 = highlights
        .iter()
        .find(|(r, k)| r.start_line == 0 && *k == HighlightKind::Text);
    assert!(
        line0.is_some(),
        "expected Text on line 0 (declaration); got {highlights:?}",
    );
    // Call site on line 1 should be Text (no read/write
    // semantics on command-invocation heads).
    assert!(
        highlights
            .iter()
            .any(|(r, k)| r.start_line == 1 && *k == HighlightKind::Text),
        "expected Text on line 1 (call site); got {highlights:?}",
    );
}

#[test]
fn document_highlights_for_method_marks_decl_and_calls_text() {
    super::install_surfaces();
    let src = "oo::class create C {\n    method greet {} {}\n    method twice {} { my greet ; my greet }\n}\n";
    let analysis = analyse(src);
    let h = document_highlights(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        &analysis,
    );
    // Methods carry no Write/Read distinction — declaration + both call
    // sites are all Text (only variables are Write/Read).
    let writes = h.iter().filter(|(_, k)| *k == HighlightKind::Write).count();
    let texts = h.iter().filter(|(_, k)| *k == HighlightKind::Text).count();
    assert_eq!(writes, 0, "{h:?}");
    assert_eq!(texts, 3, "{h:?}");
}

#[test]
fn document_highlights_empty_for_unknown_symbol() {
    super::install_surfaces();
    let src = "puts hello\n";
    let analysis = analyse(src);
    assert_eq!(
        document_highlights(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
            0,
            6,
            &analysis
        ),
        [] as [(
            tcl_ide_model::positions::LspRange,
            tcl_ide_nav::references::HighlightKind
        ); 0]
    );
}

#[test]
fn document_highlights_surfaces_var_reads_from_arg_positions() {
    super::install_surfaces();
    // With `record_arg_var_reads`, `$x`
    // reads in command arguments populate
    // `VarDef.references` and surface as `Read` spans in
    // the document-highlight provider.
    let src = "set x 1\nputs $x\nputs $x\n";
    let analysis = analyse(src);
    let highlights = document_highlights(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        6,
        &analysis,
    );
    let reads: Vec<_> = highlights
        .iter()
        .filter(|(_, k)| *k == HighlightKind::Read)
        .collect();
    assert!(
        reads.len() >= 2,
        "expected >= 2 Read entries (for two `$x` sites); got {highlights:?}",
    );
    // The defining `set x` span is Write.
    assert!(
        highlights
            .iter()
            .any(|(r, k)| r.start_line == 0 && *k == HighlightKind::Write),
        "expected Write on line 0; got {highlights:?}",
    );
}

#[test]
fn document_highlights_distinguishes_variable_reads_and_writes() {
    super::install_surfaces();
    let src = "set x 1\nputs $x\n";
    let analysis = analyse(src);
    // Cursor inside `$x`.
    let highlights = document_highlights(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        6,
        &analysis,
    );
    assert!(
        highlights
            .iter()
            .any(|(range, kind)| range.start_line == 0 && *kind == HighlightKind::Write),
        "expected Write on line 0; got {highlights:?}",
    );
    assert!(
        highlights
            .iter()
            .any(|(range, kind)| range.start_line == 1 && *kind == HighlightKind::Read),
        "expected Read on line 1; got {highlights:?}",
    );
}

#[test]
fn references_include_wildcard_imported_bareword_call_same_document() {
    super::install_surfaces();
    let source = "namespace eval Foo {\n    proc bar {} { return 1 }\n    namespace export bar\n}\nnamespace import ::Foo::*\nbar\n";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let refs = references(source, profile, 1, 9, &analysis, true);
    let lines: Vec<u32> = refs.iter().map(|range| range.start_line).collect();
    assert!(lines.contains(&1), "declaration missing: {refs:?}");
    assert!(lines.contains(&5), "imported call site missing: {refs:?}");
}

#[test]
fn colon_procedure_references_are_separate_from_the_empty_name() {
    super::install_surfaces();
    let source = "proc {} {} {return EMPTY}; proc : {} {return COLON}; :";
    let analysis = analyse(source);
    let profile = tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile();
    let cursor = u32::try_from(source.rfind(':').expect("call site")).unwrap();
    let refs = references(source, profile, 0, cursor, &analysis, true);
    assert!(
        refs.len() >= 2,
        "colon procedure declaration and call: {refs:?}"
    );
    let declaration = u32::try_from(source.find("proc :").unwrap() + "proc ".len()).unwrap();
    let starts: Vec<_> = refs.iter().map(|range| range.start_character).collect();
    assert!(
        starts.contains(&declaration),
        "declaration missing: {refs:?}"
    );
    assert!(starts.contains(&cursor), "call site missing: {refs:?}");
}

#[test]
fn prefixless_ensemble_abbreviation_is_not_a_reference() {
    super::install_surfaces();
    let src = "namespace eval ::g {\n    namespace ensemble create -map {\n        foo ::g::Foo\n    } -prefixes 0\n}\nproc ::g::Foo {args} { return G }\nproc caller {} {\n    return [g fo bar]\n}\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        5,
        11,
        &analysis,
        true,
    );
    assert!(
        !refs.iter().any(|r| r.start_line == 7),
        "a -prefixes 0 ensemble must not resolve the abbreviation: {refs:?}",
    );
}

#[test]
fn ensemble_subcommand_references_include_decl_and_both_call_sites() {
    super::install_surfaces();
    // TP — references on an ensemble subcommand call
    // site must return the target proc's declaration plus every call
    // site — proves the automatic pickup via
    // `proc_reference_spans`/`invocation_references_named`'s
    // `resolved_qualified_name` matching, not just a single hardcoded
    // case.
    let src = "namespace eval ::e {\n    namespace ensemble create -map {\n        foo ::e::Foo\n    }\n}\nproc ::e::Foo {args} { return \"foo: $args\" }\n\nputs [e foo bar]\nputs [e foo baz]\n";
    let analysis = analyse(src);
    // Cursor on "foo" in the first call site (0-based line 7, col 8).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        7,
        8,
        &analysis,
        true,
    );
    // decl + the `-map`'s own target-text reference (line 2, pre-existing
    // — needed so renaming the proc also updates the map entry) + both
    // nested-`[...]` call sites.
    assert_eq!(
        refs.len(),
        4,
        "expected decl + map entry + 2 call sites: {refs:?}"
    );
    // References come back in source order, so the `-map` entry precedes
    // the declaration.
    assert!(
        refs.iter().any(|r| r.start_line == 5),
        "declaration: {refs:?}"
    );
    assert!(
        refs.iter().any(|r| r.start_line == 2),
        "expected the -map target-text reference: {refs:?}",
    );
    assert!(
        refs.iter().any(|r| r.start_line == 7) && refs.iter().any(|r| r.start_line == 8),
        "expected both call sites: {refs:?}",
    );
}

#[test]
fn ensemble_abbreviated_dispatch_is_a_reference_to_the_target() {
    super::install_surfaces();
    let src = "namespace eval ::e {\n    namespace ensemble create -map {\n        foo ::e::Foo\n    }\n}\nproc ::e::Foo {args} { return \"foo: $args\" }\nproc caller {} {\n    return [e fo bar]\n}\n";
    let analysis = analyse(src);
    // Cursor on the declaration of ::e::Foo (0-based line 5).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        5,
        11,
        &analysis,
        true,
    );
    assert!(
        refs.iter().any(|r| r.start_line == 7),
        "expected the abbreviated call site inside the proc body: {refs:?}",
    );
}

#[test]
fn ensemble_subcommand_references_reach_the_call_site_through_a_qualified_proc_923_idx85() {
    super::install_surfaces();
    let src = "namespace eval ::app::widget {\n    variable state 0\n}\n\
                   proc ::app::widget::Setup {} {\n    \
                   namespace ensemble create -map {\n        \
                   show      ::app::widget::Show\n    }\n}\n\
                   proc ::app::widget::Show {} { puts \"shown\" }\n\
                   ::app::widget::Setup\n\
                   puts [::app::widget show]\n";
    let analysis = analyse(src);
    // Line 8 is `proc ::app::widget::Show …`; `Show` starts at column 20.
    let from_decl = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        8,
        21,
        &analysis,
        true,
    );
    // Line 10 is `puts [::app::widget show]`; `show` starts at column 20.
    let from_call = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        10,
        21,
        &analysis,
        true,
    );
    let lines = |refs: &[LspRange]| -> Vec<u32> {
        let mut l: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
        l.sort_unstable();
        l
    };
    assert!(
        lines(&from_decl).contains(&10),
        "the `::app::widget show` dispatch is missing from the declaration's \
             reference set: {from_decl:?}",
    );
    assert!(
        lines(&from_decl).contains(&8),
        "the declaration itself is missing: {from_decl:?}",
    );
    assert_eq!(
        lines(&from_call),
        lines(&from_decl),
        "both query directions must agree: {from_call:?} vs {from_decl:?}",
    );
}

#[test]
fn a_dynamic_ensemble_map_yields_no_call_site_reference_923_idx85() {
    super::install_surfaces();
    let src = "proc ::app::widget::Setup {} {\n    \
                   namespace ensemble create -map [list show ::app::widget::Show]\n}\n\
                   proc ::app::widget::Show {} {}\n\
                   ::app::widget::Setup\n\
                   ::app::widget show\n";
    let analysis = analyse(src);
    // Cursor on `Show` in its declaration (line 3, column 20).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        3,
        21,
        &analysis,
        true,
    );
    assert!(
        !refs.iter().any(|r| r.start_line == 5),
        "a dynamic -map must not manufacture a navigation edge: {refs:?}",
    );
}

#[test]
fn references_include_bare_created_instance_command_site() {
    super::install_surfaces();
    // Full peek: cursor on the `method bark` decl surfaces the bare
    // `rex bark` dispatch as a reference.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(lines.contains(&4), "bare `rex bark` site missing: {refs:?}");
}

#[test]
fn references_from_external_obj_method_site() {
    super::install_surfaces();
    // Declaration + 2 external call sites (`$d bark`,
    // `[$d bark]`).
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\nputs [$d bark]\n";
    let analysis = analyse(src);
    // Cursor on `bark` in `$d bark` (line 4, col 3).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        3,
        &analysis,
        true,
    );
    // Declaration (line 1) + two external sites (lines 4, 5).
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(lines.contains(&4), "line-4 call missing: {refs:?}");
    assert!(lines.contains(&5), "line-5 call missing: {refs:?}");
}

#[test]
fn references_from_inside_class_includes_external_sites() {
    super::install_surfaces();
    // Cursor on the declaration; refs include the external
    // `$d bark` site as well as the declaration.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset d [Dog new]\n$d bark\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(lines.contains(&4), "external call missing: {refs:?}");
}

#[test]
fn references_from_cursor_on_bare_obj_command_call_site() {
    super::install_surfaces();
    // Symmetry: invoking Find All References with the cursor
    // ON the `bark` token of a bare `rex bark` dispatch must resolve — not
    // only the declaration-based peek.  `rex` is at col 0, `bark` at col 4.
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nDog create rex\nrex bark\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        4,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(lines.contains(&4), "call site missing: {refs:?}");
}

#[test]
fn references_reach_a_method_return_captured_dispatch_site() {
    super::install_surfaces();
    // `b` is typed only by the object-type lattice (`set b [$a make]`, the
    // method-return edge) — the analyser's `instance_classes` never binds
    // it, so only the lattice reading lets Find References reach the `$b
    // greet` site that semantic tokens and hover resolve.
    let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                   oo::class create B { method greet {} { ::return \"hi\" } }\n\
                   set a [A new]\n\
                   set b [$a make]\n\
                   $b greet\n";
    let analysis = analyse(src);
    // Cursor on the `greet` declaration (line 1, col 29).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        29,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&4),
        "the lattice-typed `$b greet` call site is missing: {refs:?}"
    );
    // …and from the call site itself, the declaration answers back.
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        4,
        4,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(
        lines.contains(&1),
        "references from the call site must reach the declaration: {refs:?}"
    );
}

#[test]
fn references_from_cursor_on_class_command_call_site() {
    super::install_surfaces();
    // Symmetry with `references_from_cursor_on_bare_obj_command_call_site`:
    // invoking Find All References with the cursor ON the class-command
    // call site (not the declaration) must resolve identically.
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\nActiveRecord find foo bar\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    // Cursor on `find` in `ActiveRecord find foo bar` (line 3, col 13).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile(),
        3,
        13,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(lines.contains(&3), "call site missing: {refs:?}");
}

#[test]
fn references_do_not_resolve_an_unclosed_braced_instance_head() {
    super::install_surfaces();
    let src = "oo::class create Dog {\n    method bark {} {}\n}\nset x [Dog new]\n${x bark\n";
    let analysis = analyse(src);
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        11,
        &analysis,
        true,
    );
    assert_eq!(
        refs.len(),
        1,
        "only the declaration may resolve; malformed `${{x` is not `x`: {refs:?}"
    );
    assert_eq!(refs[0].start_line, 1);
}

#[test]
fn references_enumerates_class_command_declaration_and_both_call_sites() {
    super::install_surfaces();
    // TP — the full end-to-end peek from the finding's own repro:
    // declaration, the inherited-subclass call, and the
    // declaring-class's own call — three references, no duplicates,
    // none missed (requires Part 3 in addition to Part 2: Part 2 alone
    // only fixes single-cursor lookups, not this whole-document scan).
    let src = "oo::class create ActiveRecord {\n    classmethod find {args} { return \"found $args\" }\n}\noo::class create Table {\n    superclass ActiveRecord\n}\nTable find foo bar\nActiveRecord find foo bar\n";
    let analysis = Analyser::new().analyse(src, "tcl9.1").clone();
    // Cursor on the declaration (line 1, `find` at col 16).
    let refs = references(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl9.1").analyser_profile(),
        1,
        16,
        &analysis,
        true,
    );
    let lines: Vec<u32> = refs.iter().map(|r| r.start_line).collect();
    assert_eq!(refs.len(), 3, "{refs:?}");
    assert!(lines.contains(&1), "decl missing: {refs:?}");
    assert!(lines.contains(&6), "Table find call missing: {refs:?}");
    assert!(
        lines.contains(&7),
        "ActiveRecord find call missing: {refs:?}"
    );
}

#[path = "references/configured_callback_variable_tests.rs"]
mod configured_callback_variable_tests;

#[path = "references/original_highlight_selection_tests.rs"]
mod original_highlight_selection_tests;

#[path = "references/next_dispatch.rs"]
mod next_dispatch;

#[path = "references/callback_targets.rs"]
mod callback_targets;

#[path = "references/self_dispatch_scan.rs"]
mod self_dispatch_scan;

#[path = "references/dispatch_regions.rs"]
mod dispatch_regions;

#[path = "references/itcl_original_source_geometry_tests.rs"]
mod itcl_original_source_geometry_tests;

#[path = "references/composed_callback.rs"]
mod composed_callback;

#[path = "references/logical_class_selector_tests.rs"]
mod logical_class_selector_tests;

#[path = "references/logical_reference_source_owner_tests.rs"]
mod logical_reference_source_owner_tests;

#[path = "references/retained_call_sites.rs"]
mod retained_call_sites;

#[path = "references/logical_consumed_and_callback_reference_tests.rs"]
mod logical_consumed_and_callback_reference_tests;

#[path = "references/loaded_call_sites.rs"]
mod loaded_call_sites;

#[path = "references/object_own_methods.rs"]
mod object_own_methods;

/// tclsh 8.6 and 9.0 run `::helper` through this alias, never `::a::helper`.
#[test]
fn an_alias_target_is_no_reference_to_the_namesake_of_its_namespace() {
    let source = "proc ::helper {} { return 1 }\nnamespace eval ::a {\n    proc helper {} { return 2 }\n    interp alias {} ::a::al {} helper\n}\nputs [::a::al]\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let view = analysis.for_name_advice();
    let profile = analysis.resolved_profile().expect("a known dialect");
    let found = references(source, profile, 2, 10, &view, true);
    assert_eq!(
        found
            .iter()
            .map(|range| range.start_line)
            .collect::<Vec<_>>(),
        [2]
    );
}

/// `oo::class create A` defines the class `oo::class create A {}` does.
#[test]
fn a_class_created_without_a_body_keeps_its_references() {
    let source = "oo::class create A\noo::define A method m {} {}\nnamespace eval ns { oo::class create A }\nA new\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    let profile = analysis.resolved_profile().expect("a known dialect");
    let found = references(source, profile, 0, 17, &analysis, true);
    assert_eq!(
        found
            .iter()
            .map(|range| (range.start_line, range.start_character))
            .collect::<Vec<_>>(),
        [(0, 17), (1, 11), (3, 0)]
    );
}
