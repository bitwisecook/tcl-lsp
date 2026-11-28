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

//! Moved from `tcl-compiler/src/analyser/tk_checks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::state::Analyser;
use tcl_core_types::DiagCode;

fn codes(source: &str, dialect: &str) -> Vec<(String, String)> {
    let mut a = Analyser::new();
    let res = a.analyse(source, dialect);
    res.diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with("TK"))
        .map(|d| (d.code.to_string(), d.message.clone()))
        .collect()
}

fn has(source: &str, dialect: &str, code: &str) -> bool {
    codes(source, dialect).iter().any(|(c, _)| c == code)
}

/// A binary extension that loads Tk itself leaves no
/// `package require Tk` to find, so a declared `[packages.provides]` edge
/// is the only way the analyser can know. With one, the document is Tk —
/// the TK checks activate and the W120 "requires `package require Tk`"
/// nag goes away.
#[test]
fn declared_package_provides_activates_tk() {
    crate::install_surfaces();
    let src = "package require myExtension
frame .outer.inner
";
    let provides = vec![("myExtension".to_owned(), vec!["Tk".to_owned()])];

    let mut bare = Analyser::new();
    let without = bare.analyse(src, "tcl8.6");
    assert!(
        !without
            .diagnostics
            .iter()
            .any(|d| d.code.as_str() == "TK1002"),
        "no declaration ⇒ not a Tk document: {:?}",
        without.diagnostics
    );
    assert!(
        without
            .diagnostics
            .iter()
            .any(|d| d.code.as_str() == "W120"),
        "no declaration ⇒ the Tk widget still wants a require: {:?}",
        without.diagnostics
    );

    let mut declared = Analyser::new().with_package_provides(provides);
    let with = declared.analyse(src, "tcl8.6");
    assert!(
        with.diagnostics.iter().any(|d| d.code.as_str() == "TK1002"),
        "declared ⇒ the TK checks run: {:?}",
        with.diagnostics
    );
    assert!(
        !with.diagnostics.iter().any(|d| d.code.as_str() == "W120"),
        "declared ⇒ Tk is available, no missing-require warning: {:?}",
        with.diagnostics
    );
    let tk = with
        .package_requires
        .iter()
        .find(|pr| pr.name == "Tk")
        .expect("Tk recorded as available");
    assert_eq!(
        tk.origin,
        tcl_compiler::signature_scan::types::PackageRequireOrigin::Provides(
            "myExtension".to_owned()
        )
    );
}

/// The same edge declared as a source comment, which travels
/// with the file and needs no workspace configuration.
#[test]
fn provides_directive_activates_tk() {
    crate::install_surfaces();
    let src = "# tcl-lsp: package myExtension provides Tk\n\
                   package require myExtension\n\
                   frame .outer.inner\n";
    let res = Analyser::new().analyse(src, "tcl8.6");
    assert!(
        res.diagnostics.iter().any(|d| d.code.as_str() == "TK1002"),
        "declared ⇒ the TK checks run: {:?}",
        res.diagnostics
    );
    assert!(
        !res.diagnostics.iter().any(|d| d.code.as_str() == "W120"),
        "declared ⇒ no missing-require warning: {:?}",
        res.diagnostics
    );
    let tk = res
        .package_requires
        .iter()
        .find(|pr| pr.name == "Tk")
        .expect("Tk recorded as available");
    assert_eq!(
        tk.origin,
        tcl_compiler::signature_scan::types::PackageRequireOrigin::Directive(
            "myExtension".to_owned()
        )
    );
    // The edge names its loader, so Tk is anchored at the `package
    // require` that loads it — not at the comment, wherever that sits.
    let require = res
        .package_requires
        .iter()
        .find(|pr| pr.name == "myExtension")
        .expect("the require itself");
    assert_eq!(tk.range, require.range);
}

/// An edge whose loader the document never requires declares nothing —
/// which is what makes the directive the same fact as the configured
/// entry rather than a second mechanism.
#[test]
fn provides_directive_without_the_require_is_inert() {
    crate::install_surfaces();
    let src = "# tcl-lsp: package myExtension provides Tk\nframe .outer.inner\n";
    let res = Analyser::new().analyse(src, "tcl8.6");
    assert!(!res.package_requires.iter().any(|pr| pr.name == "Tk"));
    assert!(!res.diagnostics.iter().any(|d| d.code.as_str() == "TK1002"));
}

/// A directive edge and a configured edge chain into one another.
#[test]
fn provides_directive_and_configured_edge_compose() {
    crate::install_surfaces();
    let src = "# tcl-lsp: package myExtension provides myWidgets\n\
                   package require myExtension\n\
                   frame .outer.inner\n";
    let res = Analyser::new()
        .with_package_provides(vec![("myWidgets".to_owned(), vec!["Tk".to_owned()])])
        .analyse(src, "tcl8.6");
    assert!(res.diagnostics.iter().any(|d| d.code.as_str() == "TK1002"));
    let tk = res
        .package_requires
        .iter()
        .find(|pr| pr.name == "Tk")
        .expect("Tk reached through the two edges");
    assert_eq!(
        tk.origin,
        tcl_compiler::signature_scan::types::PackageRequireOrigin::Provides("myWidgets".to_owned())
    );
}

/// The directive reaches the per-item walk's mid-walk Tk hand-off too.
#[test]
fn provides_directive_agrees_across_walk_strategies() {
    crate::install_surfaces();
    let src = "# tcl-lsp: package myExtension provides Tk\n\
                   package require myExtension\n\
                   proc build {} {\n\
                   \x20   frame .outer.inner\n\
                   }\n";
    let codes = |r: &tcl_compiler::analyser::types::AnalysisResult| {
        let mut c: Vec<String> = r.diagnostics.iter().map(|d| d.code.to_string()).collect();
        c.sort();
        c
    };
    let whole = Analyser::new().analyse(src, "tcl8.6");
    let per_item = Analyser::new().analyse_per_item(src, "tcl8.6");
    assert_eq!(codes(&whole), codes(&per_item));
    assert!(codes(&whole).iter().any(|c| c == "TK1002"));
}

/// A declared edge makes a package available at the
/// require that loads it, and an *explicit* require for the same package
/// further down must not erase that earlier anchor. H301 takes the
/// minimum start per package, so losing it reports the command between
/// the two as used-before-available — a hint that appears only because
/// the file also requires the package explicitly.
#[test]
fn a_later_explicit_require_keeps_the_earlier_declared_anchor() {
    crate::install_surfaces();
    let src = "package require myExtension\n\
                   frame .outer.inner\n\
                   package require Tk\n";
    let res = Analyser::new()
        .with_package_provides(vec![("myExtension".to_owned(), vec!["Tk".to_owned()])])
        .analyse(src, "tcl8.6");
    assert!(
        !res.diagnostics.iter().any(|d| d.code.as_str() == "H301"),
        "Tk is available from the `package require myExtension` above the \
             widget, so nothing is used before its package: {:?}",
        res.diagnostics
    );
    // The implied entry survives alongside the explicit one, anchored
    // earlier than it.
    let implied_start = res
        .package_requires
        .iter()
        .filter(|pr| pr.name == "Tk")
        .map(|pr| pr.range.start())
        .min()
        .expect("Tk recorded");
    let ext_start = res
        .package_requires
        .iter()
        .find(|pr| pr.name == "myExtension")
        .expect("the loader")
        .range
        .start();
    assert_eq!(implied_start, ext_start);
}

/// The closure is transitive and terminates on a cycle.
#[test]
fn declared_package_provides_is_transitive_and_cycle_safe() {
    crate::install_surfaces();
    let provides = vec![
        ("a".to_owned(), vec!["b".to_owned()]),
        ("b".to_owned(), vec!["Tk".to_owned(), "a".to_owned()]),
    ];
    let mut a = Analyser::new().with_package_provides(provides);
    let res = a.analyse(
        "package require a
frame .outer.inner
",
        "tcl8.6",
    );
    let mut names: Vec<&str> = res
        .package_requires
        .iter()
        .map(|pr| pr.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["Tk", "a", "b"]);
    assert!(res.diagnostics.iter().any(|d| d.code.as_str() == "TK1002"));
}

/// The per-item walk must reach the same verdict as the whole-file one —
/// its mid-walk Tk hand-off reads the declaration too.
#[test]
fn declared_package_provides_agrees_across_walk_strategies() {
    crate::install_surfaces();
    let src = "package require myExtension
proc build {} {
    frame .outer.inner
}
";
    let provides = vec![("myExtension".to_owned(), vec!["Tk".to_owned()])];
    let whole = Analyser::new()
        .with_package_provides(provides.clone())
        .analyse(src, "tcl8.6");
    let per_item = Analyser::new()
        .with_package_provides(provides)
        .analyse_per_item(src, "tcl8.6");
    let codes = |r: &tcl_compiler::analyser::types::AnalysisResult| {
        let mut c: Vec<String> = r.diagnostics.iter().map(|d| d.code.to_string()).collect();
        c.sort();
        c
    };
    assert_eq!(codes(&whole), codes(&per_item));
    assert!(codes(&whole).iter().any(|c| c == "TK1002"));
}

#[test]
fn tk1002_fires_for_missing_parent() {
    crate::install_surfaces();
    // `.outer` was never created, so `.outer.inner` has no parent.
    assert!(has("frame .outer.inner", "tk", "TK1002"));
}

#[test]
fn tk1002_quiet_when_parent_created() {
    crate::install_surfaces();
    let src = "frame .outer\nframe .outer.inner";
    assert!(!has(src, "tk", "TK1002"));
}

#[cfg(any())] // P04-TODO
#[test]
fn tk_widget_paths_share_the_registry_grammar() {
    crate::install_surfaces();
    assert!(!has(
        "frame .main-pane\nframe .main-pane.child",
        "tk",
        "TK1002"
    ));
    assert!(!tcl_compiler::analyser::tk_checks::is_widget_path("."));
    assert!(!tcl_compiler::analyser::tk_checks::is_widget_path(
        ".bad..child"
    ));
    assert!(!tcl_compiler::analyser::tk_checks::is_widget_path(
        ".dynamic$tail"
    ));
    assert!(!tcl_compiler::analyser::tk_checks::is_widget_path(
        ".dynamic[set tail]"
    ));
    assert!(tcl_compiler::analyser::tk_checks::is_widget_path(
        ".main-pane.child"
    ));
}

#[test]
fn tk1002_quiet_for_root_child() {
    crate::install_surfaces();
    // The root `.` always exists, so `.top` is fine.
    assert!(!has("frame .top", "tk", "TK1002"));
}

#[test]
fn tk1001_fires_for_pack_grid_conflict() {
    crate::install_surfaces();
    let src = "frame .top\npack .top.a\ngrid .top.b";
    assert!(has(src, "tk", "TK1001"));
}

#[test]
fn tk1001_abstains_across_mutually_exclusive_placements() {
    crate::install_surfaces();
    // The source-order walk must not claim that both managers are active:
    // only one arm executes for any one run of the script.
    let src = "frame .top\nif {$use_pack} {\n    pack .top.a\n} else {\n    grid .top.b\n}";
    assert!(!has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn tk1001_abstains_after_a_path_dependent_placement() {
    crate::install_surfaces();
    // A later placement cannot be proved to conflict when the earlier
    // manager was installed only on one control-flow path.
    let src = "frame .top\nif {$use_pack} {\n    pack .top.a\n}\ngrid .top.b";
    assert!(!has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn tk1001_keeps_unrelated_containers_definite_after_path_uncertainty() {
    crate::install_surfaces();
    let src = "frame .left\nframe .right\nif {$use_pack} {\n    pack .left.a\n}\npack .right.a\ngrid .right.b";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn root_container_uncertainty_does_not_widen_to_nested_containers() {
    crate::install_surfaces();
    let src = "if {$use_pack} {\n    pack .root_child\n}\nframe .left\npack .left.a\ngrid .left.b";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn conditional_constructor_does_not_poison_unrelated_geometry() {
    crate::install_surfaces();
    let src = "frame .left\nframe .right\nif {$make_child} {\n    frame .conditional\n}\npack .right.a\ngrid .right.b";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn conditional_teardown_marks_active_geometry_container_uncertain() {
    crate::install_surfaces();
    let src =
        "frame .top\nframe .top.a\npack .top.a\nif {$remove} {\n    destroy .top.a\n}\ngrid .top.b";
    assert!(!has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn unrelated_release_does_not_clear_conditional_teardown_container() {
    crate::install_surfaces();
    let src = "frame .top\nframe .top.a\npack .top.a\nif {$remove} {\n    destroy .top.a\n}\npack forget .unrelated\ngrid .top.b";
    assert!(!has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn conditional_release_uses_explicit_in_container() {
    crate::install_surfaces();
    let src = "frame .holder\nframe .a\nframe .b\npack .a -in .holder\nif {$release} {\n    pack forget .a\n}\ngrid .b -in .holder";
    assert!(!has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn releasing_one_uncertain_in_claim_keeps_shared_container_uncertain() {
    crate::install_surfaces();
    let src = "frame .holder\nframe .a\nframe .b\nif {$place_a} {\n    pack .a -in .holder\n}\nif {$place_b} {\n    pack .b -in .holder\n}\npack forget .a\ngrid .c -in .holder";
    assert!(!has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn conditional_independent_place_does_not_poison_exclusive_geometry() {
    crate::install_surfaces();
    let src = "frame .left\nframe .right\nif {$place_it} {\n    place .left.a\n}\npack .right.a\ngrid .right.b";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn definite_release_clears_path_scoped_geometry_uncertainty() {
    crate::install_surfaces();
    let src = "frame .left\nif {$use_pack} {\n    pack .left.a\n}\npack forget .left.a\npack .left.b\ngrid .left.c";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn definite_destroy_and_recreate_clears_path_scoped_uncertainty() {
    crate::install_surfaces();
    let src = "frame .left\nif {$remove} {\n    destroy .left\n}\ndestroy .left\nframe .left\npack .left.a\ngrid .left.b";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn tk1001_still_fires_for_definite_straight_line_placements() {
    crate::install_surfaces();
    let src = "frame .top\nif {$condition} { set noop 1 }\npack .top.a\ngrid .top.b";
    assert!(has(src, "tk", "TK1001"), "{:?}", codes(src, "tk"));
}

#[test]
fn tk1001_quiet_for_pack_only() {
    crate::install_surfaces();
    let src = "frame .top\npack .top.a\npack .top.b";
    assert!(!has(src, "tk", "TK1001"));
}

#[test]
fn tk1001_tracks_active_placements_not_command_history() {
    crate::install_surfaces();
    // Tk unmanages a content window from its old manager before handing
    // it to the new one; with no other packed sibling, this is legal.
    assert!(!has(
        "frame .top\nframe .top.a\npack .top.a\ngrid .top.a",
        "tk",
        "TK1001"
    ));
    // Explicit release likewise frees the container claim.
    assert!(!has(
        "frame .top\nframe .top.a\nframe .top.b\npack .top.a\npack forget .top.a\ngrid .top.b",
        "tk",
        "TK1001"
    ));
    // A query names a widget but never places it.
    assert!(!has(
        "frame .top\nframe .top.a\nframe .top.b\npack .top.a\ngrid info .top.b",
        "tk",
        "TK1001"
    ));
    // Switching one of two packed siblings leaves the other's pack claim
    // active, so grid is rejected.
    assert!(has(
        "frame .top\nframe .top.a\nframe .top.b\npack .top.a .top.b\ngrid .top.a",
        "tk",
        "TK1001"
    ));

    // Destroying the root tears down the entire Tk window hierarchy and
    // every active geometry claim. The root's spelling must not be
    // treated as the ordinary prefix `..`.
    assert!(!has(
        "frame .top\nframe .top.a\npack .top.a\ndestroy .\nframe .top\nframe .top.b\ngrid .top.b",
        "tk",
        "TK1001"
    ));
}

#[test]
fn tk1001_uses_registry_container_policy_and_qualified_spellings() {
    crate::install_surfaces();
    // `place` manages content but does not call TkSetGeometryContainer, so
    // it can coexist with grid/pack. Qualified exclusive managers still
    // resolve to the same registry descriptors.
    assert!(!has(
        "frame .top\nplace .top.a\ngrid .top.b",
        "tk",
        "TK1001"
    ));
    assert!(has(
        "frame .top\n::pack .top.a\n::grid .top.b",
        "tk",
        "TK1001"
    ));
    // A non-manager command on the same parent is still not a conflict.
    assert!(!has(
        "frame .top\npack .top.a\nraise .top.b",
        "tk",
        "TK1001"
    ));
}

#[test]
fn tk1001_uses_the_effective_in_container_and_every_direct_target() {
    crate::install_surfaces();
    let source = "frame .left\nframe .right\nframe .a\nframe .b\nframe .c\npack .a .b -in .left\ngrid .c -in .right";
    assert!(!has(source, "tk", "TK1001"));
    let conflict = "frame .holder\nframe .a\nframe .b\npack .a -in .holder\ngrid .b -in .holder";
    assert!(has(conflict, "tk", "TK1001"));
}

#[test]
fn tk1001_abstains_when_a_mixed_release_can_remove_another_claim() {
    crate::install_surfaces();
    let source = "frame .left\nframe .right\nframe .left.a\nframe .right.a\nframe .right.b\npack .left.a\npack .right.a\npack forget .left.a $which\ngrid .right.b";
    assert!(!has(source, "tk", "TK1001"), "{:?}", codes(source, "tk"));
}

#[test]
fn tk1001_abstains_when_a_mixed_placement_can_move_another_claim() {
    crate::install_surfaces();
    let source = "frame .left\nframe .right\nframe .left.a\nframe .right.a\nframe .right.b\npack .right.a\npack .left.a $which -in .left\ngrid .right.b";
    assert!(!has(source, "tk", "TK1001"), "{:?}", codes(source, "tk"));
}

#[test]
fn tk1001_uses_the_last_duplicate_container_option() {
    crate::install_surfaces();
    let source = "frame .left\nframe .right\nframe .a\nframe .b\npack .a -in .left -in .right\ngrid .b -in .right";
    assert!(has(source, "tk", "TK1001"), "{:?}", codes(source, "tk"));
}

#[test]
fn no_tk_checks_in_plain_tcl_without_tk_require() {
    crate::install_surfaces();
    // Plain Tcl with no `package require Tk` must stay silent even with
    // Tk-shaped commands.
    let src = "frame .outer.inner";
    assert!(!has(src, "tcl8.6", "TK1002"));
}

#[test]
fn tk_checks_fire_on_plain_tcl_with_package_require_tk() {
    crate::install_surfaces();
    // A `.tcl` file mapped to `tcl8.6` that declares `package require Tk`
    // must still get the checks.
    let src = "package require Tk\nframe .outer.inner";
    assert!(has(src, "tcl8.6", "TK1002"));
}

/// Registry-driven `is_widget_command` must cover every registered widget
/// constructor, not just the handful a hand-maintained list would name —
/// checked here with a `ttk::` constructor and a plain-Tk one, so this is a
/// coverage check on the *mechanism*, not a re-assertion of the case
/// `tk1002_fires_for_missing_parent` uses.
#[test]
fn tk_option_names_follow_their_original_word() {
    crate::install_surfaces();
    for (option, warns) in [
        ("-bad", true),
        ("{-b$ad}", true),
        ("{-b[ad}", true),
        (r"-b\$ad", true),
        ("-b$ad", false),
        ("-text", false),
    ] {
        let source = format!("package require Tk\nbutton .x {option} Hello");
        let result = Analyser::new().analyse(&source, "tcl8.6");
        assert_eq!(
            result
                .diagnostics
                .iter()
                .any(|d| d.code == DiagCode::Tk1003),
            warns,
            "{source}"
        );
    }
}

#[test]
fn tk1002_fires_for_ttk_and_listbox_constructors() {
    crate::install_surfaces();
    assert!(has("ttk::treeview .outer.inner", "tk", "TK1002"));
    assert!(has("listbox .outer.inner", "tk", "TK1002"));
}

/// A command the registry does not recognise at all must never be
/// treated as a widget constructor.  A hardcoded list drifts — naming
/// `ttk::scrollbar` / `ttk::labelframe`, neither of which has a registered
/// spec — and becomes a live false-positive risk as soon as further checks
/// trust `is_widget_command`; the registry-driven version cannot.
#[test]
fn unknown_command_is_never_treated_as_a_widget_constructor() {
    crate::install_surfaces();
    assert!(!has("totallyMadeUpCommand .outer.inner", "tk", "TK1002"));
}

#[test]
fn package_require_tk_substring_alone_does_not_activate() {
    crate::install_surfaces();
    // The cheap substring precheck can match, but without a real
    // `package require Tk` the post-walk gate stays closed.
    let src = "set msg \"package require Tk in a comment\"\nframe .outer.inner";
    assert!(!has(src, "tcl8.6", "TK1002"));
}

/// The analyser's Tk widget/geometry state is keyed by
/// interpreter domain, mirroring C Tk's per-interpreter `TkMainInfo`
/// (`TkCreateMainWindow`, 9.0.4 `generic/tkWindow.c`: a fresh
/// `nameTable` and a fresh `.` root per interpreter).  The interpreter
/// isolation these tests lean on is tclsh 9.0.4-verified (a command —
/// and a widget path *is* a command — created inside `child eval {…}`
/// never appears in the parent's `info commands`); the Tk-specific half
/// is read from the C sources, since Tk cannot be run headless here.
mod interp_domains {
    use super::{codes, has};
    use tcl_compiler::analyser::state::Analyser;
    use tcl_core_types::DiagCode;

    /// FP: a parent-side `grid` and a child-side `pack` on the
    /// same *path* are two different containers, so no conflict.
    #[test]
    fn tk1001_fp_does_not_fire_across_isolated_interps() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top; pack .top.a }\n\
                       frame .top\n\
                       grid .top.b\n";
        assert!(
            !has(src, "tk", "TK1001"),
            "cross-interpreter geometry must not conflict: {:?}",
            codes(src, "tk")
        );
    }

    /// TP control: the same conflict entirely in the parent still fires.
    #[test]
    fn tk1001_tp_same_domain_conflict_still_fires() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .other }\n\
                       frame .top\n\
                       pack .top.a\n\
                       grid .top.b\n";
        assert!(has(src, "tk", "TK1001"));
    }

    /// FN: a conflict genuinely inside one child interpreter must fire —
    /// deciding it against a pool that mixes in the parent's calls would
    /// miss it.
    #[test]
    fn tk1001_fn_conflict_inside_one_child_body_fires() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top; pack .top.a; grid .top.b }\n";
        assert!(has(src, "tk", "TK1001"));
    }

    /// Two evals into the *same* live interpreter accumulate into one
    /// hierarchy, as in C — so a conflict split across them fires.
    #[test]
    fn tk1001_tp_conflict_split_across_two_evals_into_one_interp() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top; pack .top.a }\n\
                       child eval { grid .top.b }\n";
        assert!(has(src, "tk", "TK1001"));
    }

    /// TN: no conflict anywhere, in either domain.
    #[test]
    fn tk1001_tn_pack_only_in_both_domains() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top; pack .top.a }\n\
                       frame .top\n\
                       pack .top.b\n";
        assert!(!has(src, "tk", "TK1001"));
    }

    /// FN: `.top` exists only in the child, so the parent's
    /// `.top.inner` really does have no parent.
    #[test]
    fn tk1002_fn_parent_created_only_in_child_still_missing_here() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top }\n\
                       frame .top.inner\n";
        assert!(
            has(src, "tk", "TK1002"),
            "parent in another interpreter must not vouch: {:?}",
            codes(src, "tk")
        );
    }

    /// The mirror image: `.top` exists only in the parent, so the
    /// child's `.top.inner` has no parent either.
    #[test]
    fn tk1002_fn_parent_created_only_in_parent_is_missing_in_child() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       frame .top\n\
                       child eval { frame .top.inner }\n";
        assert!(has(src, "tk", "TK1002"));
    }

    /// TN: parent and child created in the same domain — silent.
    #[test]
    fn tk1002_tn_same_domain_parent_is_quiet() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top; frame .top.inner }\n";
        assert!(!has(src, "tk", "TK1002"));
    }

    /// TN: the hierarchy accumulates across separate evals into one
    /// live interpreter.
    #[test]
    fn tk1002_tn_parent_from_an_earlier_eval_into_the_same_interp() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       child eval { frame .top }\n\
                       child eval { frame .top.inner }\n";
        assert!(!has(src, "tk", "TK1002"));
    }

    /// The handle form (`child eval`) and the literal form
    /// (`interp eval child`) name the same domain — tclsh 9.0.4-verified
    /// that both reach one command table.
    #[test]
    fn handle_and_literal_eval_forms_share_one_hierarchy() {
        crate::install_surfaces();
        let src = "interp create child\n\
                       interp eval child { frame .top }\n\
                       child eval { frame .top.inner }\n";
        assert!(!has(src, "tk", "TK1002"));
    }

    /// An empty path targets the *current* interpreter (tclsh
    /// 9.0.4-verified), so it shares the caller's hierarchy in both
    /// directions.
    #[test]
    fn tn_empty_interp_path_stays_in_the_current_hierarchy() {
        crate::install_surfaces();
        let parent_first = "frame .top\ninterp eval {} { frame .top.inner }\n";
        assert!(!has(parent_first, "tk", "TK1002"));
        let conflict = "frame .top\npack .top.a\ninterp eval {} { grid .top.b }\n";
        assert!(has(conflict, "tk", "TK1001"));
    }

    /// A nested child (`interp create t` inside `s`'s body creates the
    /// path `s t` — tclsh 9.0.4-verified) is a third, distinct
    /// hierarchy.
    #[test]
    fn nested_interpreter_paths_are_distinct_hierarchies() {
        crate::install_surfaces();
        let src = "interp create s\n\
                       s eval { interp create t\n t eval { frame .top } }\n\
                       frame .top.inner\n";
        assert!(has(src, "tk", "TK1002"));
    }

    /// `interp delete` ends the domain: a recreated path starts with an
    /// empty window table (tclsh 9.0.4-verified for the analogous
    /// command table), so the old `.top` no longer vouches.
    #[test]
    fn deleted_and_recreated_interpreter_starts_a_fresh_hierarchy() {
        crate::install_surfaces();
        let src = "interp create c\n\
                       c eval { frame .top }\n\
                       interp delete c\n\
                       interp create c\n\
                       c eval { frame .top.inner }\n";
        assert!(has(src, "tk", "TK1002"));
    }

    /// A safe child is still its own hierarchy — and a conflict inside
    /// it is still a conflict.
    #[test]
    fn safe_child_is_its_own_hierarchy() {
        crate::install_surfaces();
        let isolated = "interp create -safe c\n\
                            c eval { frame .top; pack .top.a }\n\
                            frame .top\n\
                            grid .top.b\n";
        assert!(!has(isolated, "tk", "TK1001"));
        let inside = "interp create -safe c\n\
                          c eval { frame .top; pack .top.a; grid .top.b }\n";
        assert!(has(inside, "tk", "TK1001"));
    }

    /// A `$handle` bound by `set h [interp create]` resolves to a real
    /// domain, so it isolates exactly like the literal spelling.
    #[test]
    fn tracked_handle_binding_resolves_to_its_own_domain() {
        crate::install_surfaces();
        let src = "set h [interp create sandbox]\n\
                       $h eval { frame .top }\n\
                       frame .top.inner\n";
        assert!(has(src, "tk", "TK1002"));
    }

    /// Unknowable target — the domain widens rather than asserting a
    /// missing parent: `$i` could name the very interpreter the parent
    /// script runs in.
    #[test]
    fn unresolved_interp_path_widens_rather_than_flagging() {
        crate::install_surfaces();
        let from_parent = "frame .top\n\
                              proc run {i} { interp eval $i { frame .top.inner } }\n";
        assert!(
            !has(from_parent, "tk", "TK1002"),
            "unknowable target must abstain: {:?}",
            codes(from_parent, "tk")
        );
        let to_parent = "proc run {i} { interp eval $i { frame .top } }\n\
                             frame .top.inner\n";
        assert!(!has(to_parent, "tk", "TK1002"));
    }

    /// Widening is not blanket silence: with no `.top` created anywhere
    /// in the file, the unknowable body's `.top.inner` is still flagged.
    #[test]
    fn unresolved_interp_path_still_flags_a_parent_created_nowhere() {
        crate::install_surfaces();
        let src = "proc run {i} { interp eval $i { frame .top.inner } }\n";
        assert!(has(src, "tk", "TK1002"));
    }

    /// The geometry side never merges an unknowable domain into another:
    /// a `pack` there and a `grid` in the parent are not a conflict
    /// (avoiding a warning we cannot justify).
    #[test]
    fn unresolved_interp_path_does_not_conflict_with_the_parent() {
        crate::install_surfaces();
        let src = "frame .top\n\
                       grid .top.b\n\
                       proc run {i} { interp eval $i { pack .top.a } }\n";
        assert!(!has(src, "tk", "TK1001"));
    }

    /// Domain keying does not depend on the `tk` dialect: a plain
    /// `.tcl` file with `package require Tk` gets the same isolation.
    #[test]
    fn domain_keying_applies_under_package_require_tk_too() {
        crate::install_surfaces();
        let src = "package require Tk\n\
                       interp create child\n\
                       child eval { frame .top; pack .top.a }\n\
                       frame .top\n\
                       grid .top.b\n";
        assert!(!has(src, "tcl8.6", "TK1001"));
        let fires = "package require Tk\n\
                         interp create child\n\
                         child eval { frame .top }\n\
                         frame .top.inner\n";
        assert!(has(fires, "tcl8.6", "TK1002"));
    }
}

#[test]
fn per_item_matches_full_for_tk_with_proc() {
    crate::install_surfaces();
    // The incremental per-item path must agree with full analysis for a
    // Tk document whose widgets / geometry live inside a proc (the
    // whole-file accumulator an isolated body cannot see).
    let src = "package require Tk\n\
                   frame .top\n\
                   proc build {} {\n\
                   pack .top.a\n\
                   grid .top.b\n\
                   }\n";
    let full = Analyser::new().analyse(src, "tcl8.6");
    let per_item = Analyser::new().analyse_per_item(src, "tcl8.6");
    let codes_of = |r: &tcl_compiler::analyser::types::AnalysisResult| {
        let mut v: Vec<(String, u32)> = r
            .diagnostics
            .iter()
            .map(|d| (d.code.to_string(), d.span.start()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(codes_of(&full), codes_of(&per_item));
    // And the conflict really is reported (proc-body geometry flushed).
    assert!(full.diagnostics.iter().any(|d| d.code == DiagCode::Tk1001));
}
