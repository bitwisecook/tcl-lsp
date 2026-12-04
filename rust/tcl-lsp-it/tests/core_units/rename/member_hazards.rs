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

// Source test: rename::tests::member_hazards::fn_guard_a_fully_tracked_member_renames_from_every_trigger_position
#[test]
fn rename_036_fn_guard_a_fully_tracked_member_renames_from_every_trigger_position() {
    crate::install_surfaces();
    let analysis = analyse(IDX79_SAFE);
    for (line, character, what) in [
        (1, 11, "the `method X` declaration"),
        (2, 31, "the `my X` dispatch"),
        (3, 11, "the `export X Get` bareword"),
        (6, 9, "the tracked `[$v X]` call site"),
    ] {
        let edits = rename_with_diagnosis(
            IDX79_SAFE,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            line,
            character,
            "GetX",
            crate::rename_host::rename_analysis(&analysis),
            None,
        )
        .unwrap_or_else(|err| panic!("{what} must not refuse: {}", err.reason));
        let applied = apply_edits(IDX79_SAFE, &edits);
        assert!(
            applied.contains("method GetX {}"),
            "{what}: declaration must rename: {applied}"
        );
        assert!(
            applied.contains("[my GetX]"),
            "{what}: the `my` dispatch must rename: {applied}"
        );
        assert!(
            applied.contains("export GetX Get"),
            "{what}: the export word must rename: {applied}"
        );
        assert!(
            !applied.contains(" X]") && !applied.contains("method X "),
            "{what}: no occurrence of the old name may survive: {applied}"
        );
    }
}

// Source test: rename::tests::member_hazards::fp_rename_refuses_the_untracked_receiver_dispatch
#[test]
fn rename_037_fp_rename_refuses_the_untracked_receiver_dispatch() {
    crate::install_surfaces();
    let src = "oo::class create Vector3d {\n\
                   \x20   variable _x\n\
                   \x20   constructor {args} {\n\
                   \x20       set other [lindex $args 0]\n\
                   \x20       set _x [$other X]\n\
                   \x20   }\n\
                   \x20   method X {} { return $_x }\n\
                   }\n";
    let analysis = analyse(src);
    let err = rename_with_diagnosis(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        6,
        11,
        "GetX",
        crate::rename_host::rename_analysis(&analysis),
        None,
    )
    .expect_err("idx 79's shape must refuse");
    assert!(err.reason.contains("not tracked"), "{}", err.reason);
    assert!(err.range.is_some(), "the refusal must point at the site");
    // And the plain entry point must produce no edits at all — never a
    // partial set.
    assert_eq!(
        rename(
            src,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            6,
            11,
            "GetX",
            crate::rename_host::rename_analysis(&analysis),
            None
        ),
        [] as [tcl_ide_edit::rename::TextEdit; 0]
    );
}

// Source test: rename::tests::member_hazards::fp_rename_refuses_the_untracked_receiver_from_every_trigger_position
#[test]
fn rename_038_fp_rename_refuses_the_untracked_receiver_from_every_trigger_position() {
    crate::install_surfaces();
    let analysis = analyse(IDX79_HAZARD);
    for (line, character, what) in [
        (4, 23, "the untracked `[$other X]` call site"),
        (6, 11, "the `method X` declaration"),
        (8, 11, "the `export X Get` bareword"),
    ] {
        let err = rename_with_diagnosis(
            IDX79_HAZARD,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            line,
            character,
            "GetX",
            crate::rename_host::rename_analysis(&analysis),
            None,
        )
        .map_or_else(
            |err| err,
            |edits| panic!("{what} must refuse; it returned {edits:?} instead"),
        );
        assert!(
            err.reason.contains("not tracked"),
            "{what}: the refusal must name the untracked receiver, got {}",
            err.reason
        );
        assert!(
            rename(
                IDX79_HAZARD,
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
                line,
                character,
                "GetX",
                crate::rename_host::rename_analysis(&analysis),
                None
            )
            .is_empty(),
            "{what} must never yield a partial edit set"
        );
    }
}

// Source test: rename::tests::member_hazards::rename_rewrites_a_method_return_captured_dispatch_site
#[test]
fn rename_039_rename_rewrites_a_method_return_captured_dispatch_site() {
    crate::install_surfaces();
    // `b` is typed only by the object-type lattice's method-return edge,
    // which makes the site a proven `::B` dispatch rather than an
    // untracked receiver: the rename proceeds and rewrites it.
    let src = "oo::class create A { method make {} { ::return [::B new] } }\n\
                   oo::class create B { method greet {} { ::return \"hi\" } }\n\
                   set a [A new]\n\
                   set b [$a make]\n\
                   $b greet\n";
    let analysis = analyse(src);
    // Cursor on the `greet` declaration (line 1, col 29).
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        1,
        29,
        "salute",
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    let lines: Vec<u32> = edits.iter().map(|e| e.range.start_line).collect();
    assert!(lines.contains(&1), "declaration edit missing: {edits:?}");
    assert!(
        lines.contains(&4),
        "the lattice-typed `$b greet` call site must be rewritten: {edits:?}"
    );
    let result = apply_edits(src, &edits);
    assert!(
        result.contains("$b salute") && result.contains("method salute"),
        "applied rename must leave a consistent document:\n{result}"
    );
}

// Source test: rename::tests::member_hazards::rename_still_refuses_on_a_genuinely_untracked_receiver
#[test]
fn rename_040_rename_still_refuses_on_a_genuinely_untracked_receiver() {
    crate::install_surfaces();
    // The refusal gate stays honest: a `$x greet` whose receiver has no
    // binding in either map is still the untracked-receiver
    // hazard, so the rename must refuse (empty edit set) rather than
    // leave the site pointing at a dead name.
    let src = "oo::class create B { method greet {} { return \"hi\" } }\n\
                   proc use {x} { $x greet }\n\
                   set b [B new]\n\
                   $b greet\n";
    let analysis = analyse(src);
    // `x` is a proc parameter — the lattice has no caller to type it
    // from, so it stays untracked.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile(),
        0,
        28,
        "salute",
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    assert!(
        edits.is_empty(),
        "an untracked `$x greet` dispatch must keep refusing the rename: {edits:?}"
    );
}

// Source test: rename::tests::member_hazards::tn_object_command_dispatch_is_scoped_to_its_creation_namespace
#[test]
fn rename_041_tn_object_command_dispatch_is_scoped_to_its_creation_namespace() {
    crate::install_surfaces();
    let src = "namespace eval ::a {\n\
                   \x20   oo::class create Factory {\n\
                   \x20       method make {} { return \"a-made\" }\n\
                   \x20   }\n\
                   \x20   Factory create rex\n\
                   \x20   puts [rex make]\n\
                   }\n\
                   namespace eval ::b {\n\
                   \x20   oo::class create Widget {\n\
                   \x20       method make {} { return \"b-made\" }\n\
                   \x20   }\n\
                   \x20   Widget create rex\n\
                   \x20   puts [rex make]\n\
                   }\n";
    let analysis = analyse(src);
    // Cursor on `make` in `::b::Widget`'s declaration.
    let edits = rename(
        src,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        9,
        15,
        "produce",
        crate::rename_host::rename_analysis(&analysis),
        None,
    );
    let applied = apply_edits(src, &edits);
    assert!(
        applied.contains("method produce {} { return \"b-made\" }"),
        "::b's declaration must rename: {applied}"
    );
    assert!(
        applied.contains("method make {} { return \"a-made\" }"),
        "::a's declaration must be untouched: {applied}"
    );
    // `::a`'s own call site must survive verbatim; `::b`'s must rename.
    let a_call = applied
        .split("namespace eval ::b")
        .next()
        .expect("split keeps the ::a half");
    assert!(
        a_call.contains("puts [rex make]"),
        "::a's `rex make` must not be rewritten (issue #981): {applied}"
    );
    assert!(
        applied
            .split("namespace eval ::b")
            .nth(1)
            .is_some_and(|b| b.contains("puts [rex produce]")),
        "::b's own `rex make` must rename (the finding's lost-site half): {applied}"
    );
}
