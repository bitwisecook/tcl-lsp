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

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tcl_binding::project_paths::resolve_source_target;
use tcl_ide_names::source_graph::{RunEdge, RunEdgeKind};
use tcl_ide_workspace::source_graph::{
    PlacedRequire, ancestor_prefer_latest_raised, ancestor_requires, descendant_requires,
};

fn reqs(pairs: &[(&str, &[&str])]) -> HashMap<String, Vec<String>> {
    pairs
        .iter()
        .map(|(uri, pkgs)| {
            (
                (*uri).to_owned(),
                pkgs.iter().map(|p| (*p).to_owned()).collect(),
            )
        })
        .collect()
}

#[test]
fn resolves_relative_source_against_parent_dir() {
    let got = resolve_source_target(Path::new("/proj/app.tcl"), "lib/util.tcl");
    assert_eq!(got, PathBuf::from("/proj/lib/util.tcl"));
}

#[test]
fn resolves_dot_and_dotdot_segments() {
    let got = resolve_source_target(Path::new("/proj/sub/main.tcl"), "../lib/./util.tcl");
    assert_eq!(got, PathBuf::from("/proj/lib/util.tcl"));
}

#[test]
fn absolute_source_passes_through() {
    let got = resolve_source_target(Path::new("/proj/app.tcl"), "/opt/x/y.tcl");
    assert_eq!(got, PathBuf::from("/opt/x/y.tcl"));
}

#[test]
fn inherits_requires_from_direct_parent() {
    // app.tcl requires Tk and sources lib.tcl.
    let edges = vec![("app".to_owned(), "lib".to_owned())];
    let requires = reqs(&[("app", &["Tk", "http"]), ("lib", &[])]);
    let got = ancestor_requires("lib", &edges, &requires);
    assert_eq!(got, vec!["Tk".to_owned(), "http".to_owned()]);
}

#[test]
fn inherits_transitively_through_a_chain() {
    // app -> mid -> leaf; leaf inherits from both app and mid.
    let edges = vec![
        ("app".to_owned(), "mid".to_owned()),
        ("mid".to_owned(), "leaf".to_owned()),
    ];
    let requires = reqs(&[("app", &["Tk"]), ("mid", &["json"]), ("leaf", &[])]);
    let mut got = ancestor_requires("leaf", &edges, &requires);
    got.sort();
    assert_eq!(got, vec!["Tk".to_owned(), "json".to_owned()]);
}

#[test]
fn unions_requires_from_multiple_entry_points() {
    // Both a.tcl and b.tcl source shared.tcl with different requires.
    let edges = vec![
        ("a".to_owned(), "shared".to_owned()),
        ("b".to_owned(), "shared".to_owned()),
    ];
    let requires = reqs(&[("a", &["Tk"]), ("b", &["http"]), ("shared", &[])]);
    let got = ancestor_requires("shared", &edges, &requires);
    assert_eq!(got, vec!["Tk".to_owned(), "http".to_owned()]);
}

#[test]
fn tolerates_cycles() {
    // a -> b -> a (pathological); must not loop forever.
    let edges = vec![
        ("a".to_owned(), "b".to_owned()),
        ("b".to_owned(), "a".to_owned()),
    ];
    let requires = reqs(&[("a", &["Tk"]), ("b", &["http"])]);
    let got = ancestor_requires("a", &edges, &requires);
    assert_eq!(got, vec!["Tk".to_owned(), "http".to_owned()]);
}

#[test]
fn a_root_with_no_ancestors_inherits_nothing() {
    let edges = vec![("app".to_owned(), "lib".to_owned())];
    let requires = reqs(&[("app", &["Tk"])]);
    assert_eq!(
        ancestor_requires("app", &edges, &requires),
        [] as [std::string::String; 0]
    );
}

// `package prefer latest` across the source graph.
//
// tclsh-proof (8.6.14) that the latch really is interpreter-global and
// crosses `source`:  with `lib.tcl` holding `puts [package prefer]`,
//
//   # app.tcl:  package prefer latest ; source lib.tcl
//   -> latest
//   # app.tcl:  source lib.tcl ; package prefer latest
//   -> stable

fn edge(parent: &str, child: &str, at: u32) -> RunEdge {
    RunEdge {
        parent: parent.to_owned(),
        child: child.to_owned(),
        at,
        enclosing_body: None,
        kind: RunEdgeKind::Source,
    }
}

fn raises(pairs: &[(&str, &[u32])]) -> HashMap<String, Vec<u32>> {
    pairs
        .iter()
        .map(|(uri, offs)| ((*uri).to_owned(), offs.to_vec()))
        .collect()
}

/// TP: a raise written **above** the `source` is in force in the child.
#[test]
fn a_raise_before_the_source_reaches_the_child() {
    let edges = vec![edge("app", "lib", 30)];
    assert!(ancestor_prefer_latest_raised(
        "lib",
        &edges,
        &raises(&[("app", &[0])])
    ));
}

/// TN: a raise written **below** the `source` has not run when the child
/// loads, so the child keeps the default.
#[test]
fn a_raise_after_the_source_does_not_reach_the_child() {
    let edges = vec![edge("app", "lib", 0)];
    assert!(!ancestor_prefer_latest_raised(
        "lib",
        &edges,
        &raises(&[("app", &[30])])
    ));
}

/// TP: the latch is transitive — once up on entry to a node it is up for
/// everything that node sources, wherever the `source` sits.
#[test]
fn the_latch_travels_the_whole_graph_once_raised() {
    let edges = vec![edge("app", "mid", 30), edge("mid", "leaf", 0)];
    assert!(ancestor_prefer_latest_raised(
        "leaf",
        &edges,
        &raises(&[("app", &[0])])
    ));
}

/// TN: a raise in a node the target is **not** reachable from changes
/// nothing — the graph, not the workspace, decides.
#[test]
fn an_unrelated_raise_does_not_reach_the_target() {
    let edges = vec![edge("app", "lib", 30), edge("other", "sibling", 30)];
    assert!(!ancestor_prefer_latest_raised(
        "lib",
        &edges,
        &raises(&[("other", &[0])])
    ));
}

/// TP: a `source` written inside a proc body still sees a raise written
/// later at the parent's load level — the whole file loads before any
/// body runs, the `in_effect_within` rule every other cross-document
/// ordering question uses.
#[test]
fn a_body_source_sees_a_later_load_level_raise() {
    let edges = vec![RunEdge {
        parent: "app".to_owned(),
        child: "lib".to_owned(),
        at: 10,
        enclosing_body: Some(tcl_lexer::Span::new(0, 20)),
        kind: RunEdgeKind::Source,
    }];
    assert!(ancestor_prefer_latest_raised(
        "lib",
        &edges,
        &raises(&[("app", &[30])])
    ));
    // …but a raise inside that same body, after the `source`, has not run.
    assert!(!ancestor_prefer_latest_raised(
        "lib",
        &edges,
        &raises(&[("app", &[15])])
    ));
}

/// A cycle terminates, and the target is still answered.
#[test]
fn the_prefer_walk_tolerates_cycles() {
    let edges = vec![edge("a", "b", 30), edge("b", "a", 0)];
    assert!(ancestor_prefer_latest_raised(
        "b",
        &edges,
        &raises(&[("a", &[0])])
    ));
    assert!(!ancestor_prefer_latest_raised("b", &edges, &raises(&[])));
}

/// TN: the target's *own* raises are not this question — that is the
/// position-sensitive single-document answer.
#[test]
fn the_targets_own_raise_is_not_an_ancestor_raise() {
    let edges = vec![edge("app", "lib", 30)];
    assert!(!ancestor_prefer_latest_raised(
        "lib",
        &edges,
        &raises(&[("lib", &[0])])
    ));
}

// `descendant_requires` — the up direction
//
// Oracle for the whole group, C Tcl 9.0.4:
//
// ```
// % cat child.tcl
// package require msgcat
// % cat t1.tcl
// puts [expr {[lsearch -exact [package names] msgcat] >= 0}]  ;# 0
// source child.tcl
// puts [package present msgcat]                               ;# 1.7.1
// ```
//
// i.e. the package is absent before the `source` statement and present
// after it — which is why these results carry a position.

// Load-level `source` edges are built with the module-test `edge` helper
// defined above for the `ancestor_prefer_latest_raised` group — same
// shape, same meaning, so it is shared rather than duplicated.

/// The reported shape: `main.tcl` sources `tkFile.tcl`, which
/// requires Tk. Tk becomes available to `main` *at the source statement*.
#[test]
fn descendant_requires_carries_a_sourced_files_package_up() {
    let edges = vec![edge("main", "tk", 7)];
    let requires = reqs(&[("tk", &["Tk"])]);
    let got = descendant_requires("main", &edges, &requires);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].name, "Tk");
    assert_eq!(
        got[0].at, 7,
        "the package arrives at the `source` statement, not at offset 0",
    );
}

/// A file that sources something requiring nothing contributes nothing —
/// the TN that keeps `source`-following from silencing W120 wholesale.
#[test]
fn descendant_requires_is_empty_for_a_sourced_file_with_no_requires() {
    let edges = vec![edge("main", "plain", 7)];
    let requires = reqs(&[("plain", &[])]);
    assert_eq!(
        descendant_requires("main", &edges, &requires),
        [] as [PlacedRequire; 0]
    );
}

/// Transitive: `main` → `mid` → `leaf`. `leaf`'s package reaches `main`,
/// attributed to the position of *`main`'s own* `source`, since that is
/// where the whole subtree enters `main`'s run.
#[test]
fn descendant_requires_is_transitive_and_placed_at_the_first_hop() {
    let edges = vec![edge("main", "mid", 12), edge("mid", "leaf", 400)];
    let requires = reqs(&[("leaf", &["Tk"])]);
    let got = descendant_requires("main", &edges, &requires);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].name, "Tk");
    assert_eq!(
        got[0].at, 12,
        "a transitive package enters at the outermost hop's position, not \
             at an offset that belongs to a different document",
    );
}

/// A cycle terminates instead of spinning, and still reports what it found.
#[test]
fn descendant_requires_terminates_on_a_cycle() {
    let edges = vec![edge("a", "b", 5), edge("b", "a", 9)];
    let requires = reqs(&[("b", &["Tk"])]);
    let got = descendant_requires("a", &edges, &requires);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].name, "Tk");
}

/// The target's *own* requires are the single-document question and are
/// never reported here — otherwise a file would inherit from itself and
/// the caller would double-count.
#[test]
fn descendant_requires_excludes_the_targets_own_requires() {
    let edges = vec![edge("main", "child", 7)];
    let requires = reqs(&[("main", &["http"]), ("child", &["Tk"])]);
    let got = descendant_requires("main", &edges, &requires);
    assert_eq!(
        got.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["Tk"]
    );
}

/// Only `source` edges are followed. A `package require` edge bounds when
/// a provider ran but says nothing about *this* document acquiring it, so
/// it must not contribute — otherwise every document requiring a package
/// would inherit every other requirer's packages.
#[test]
fn descendant_requires_ignores_package_require_edges() {
    let mut e = edge("main", "provider", 7);
    e.kind = RunEdgeKind::PackageRequire;
    let requires = reqs(&[("provider", &["Tk"])]);
    assert_eq!(
        descendant_requires("main", &[e], &requires),
        [] as [PlacedRequire; 0]
    );
}

/// A file sourced from two places contributes at both positions, so a
/// caller gating on offset gets the right answer at each.
#[test]
fn descendant_requires_reports_a_twice_sourced_file_at_both_positions() {
    let edges = vec![edge("main", "tk", 7), edge("main", "tk", 90)];
    let requires = reqs(&[("tk", &["Tk"])]);
    let got = descendant_requires("main", &edges, &requires);
    assert_eq!(
        got.iter().map(|p| p.at).collect::<Vec<_>>(),
        [7, 90],
        "{got:?}",
    );
}
