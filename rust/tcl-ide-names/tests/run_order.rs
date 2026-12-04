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

use std::cmp::Ordering;
use tcl_ide_names::source_graph::{RunEdge, RunEdgeKind, RunOrder, RunPoint};

fn edge(parent: &str, child: &str, at: u32) -> RunEdge {
    RunEdge {
        parent: parent.to_owned(),
        child: child.to_owned(),
        at,
        enclosing_body: None,
        kind: RunEdgeKind::Source,
    }
}

// The `source`-graph load order.
//
// Oracle for the whole shape, byte-identical on tclsh 8.6.14 and 9.0.4 —
// `source` inlines the sourced file's whole body at the `source`
// statement's position, so the DFS of the source forest is the run order:
//
//   # src.tcl:  namespace eval ::src { proc p {} {return P} }
//   # exp.tcl:  namespace eval ::src { namespace export p }
//   # imp.tcl:  namespace eval ::dst { namespace import ::src::* }
//
//   # app.tcl:  source src.tcl ; source exp.tcl ; source imp.tcl
//   ::dst::p   -> P                       (export ran before the import)
//   # app.tcl:  source src.tcl ; source imp.tcl ; source exp.tcl
//   ::dst::p   -> invalid command name "::dst::p"   (it did not)

fn point(uri: &str, at: u32) -> RunPoint<'_> {
    RunPoint {
        uri,
        at,
        enclosing_body: None,
    }
}

fn body_point(uri: &str, at: u32, body: (u32, u32)) -> RunPoint<'_> {
    RunPoint {
        uri,
        at,
        enclosing_body: Some(tcl_lexer::Span::new(body.0, body.1)),
    }
}

/// TP: two files sourced by one parent are ordered by their `source`
/// statements — everything in the first has run when the second loads.
#[test]
fn siblings_are_ordered_by_their_source_statements() {
    let order = RunOrder::build(&[edge("app", "exp", 10), edge("app", "imp", 20)]);
    assert_eq!(
        order.has_run(point("exp", 999), point("imp", 0)),
        Some(true),
        "exp.tcl is sourced first, so all of it has run when imp.tcl loads",
    );
    assert_eq!(
        order.has_run(point("imp", 0), point("exp", 999)),
        Some(false),
        "…and nothing in imp.tcl has run while exp.tcl is still loading",
    );
}

/// TP: a parent statement written above the `source` has run inside the
/// child; one written below has not.
#[test]
fn a_parent_statement_is_ordered_against_the_child_body() {
    let order = RunOrder::build(&[edge("app", "lib", 50)]);
    assert_eq!(order.has_run(point("app", 10), point("lib", 5)), Some(true));
    assert_eq!(
        order.has_run(point("app", 90), point("lib", 5)),
        Some(false)
    );
    // …and the child's own statements have run for a parent statement
    // written below the `source`.
    assert_eq!(order.has_run(point("lib", 5), point("app", 90)), Some(true));
    assert_eq!(
        order.has_run(point("lib", 5), point("app", 10)),
        Some(false)
    );
}

/// TP: the leniency at the common document is `in_effect_within`'s — a
/// child sourced from a parent's load level has run for a query inside
/// one of that parent's proc bodies, however far below the `source` is
/// written.
#[test]
fn a_body_local_query_observes_a_later_top_level_source() {
    let order = RunOrder::build(&[edge("app", "lib", 900)]);
    assert_eq!(
        order.has_run(point("lib", 5), body_point("app", 10, (0, 20))),
        Some(true),
        "the whole file loads — sourcing lib.tcl included — before any body runs",
    );
    // …but a `source` written inside that same body, after the query,
    // is an ordinary later statement of the running script.
    let order = RunOrder::build(&[RunEdge {
        parent: "app".to_owned(),
        child: "lib".to_owned(),
        at: 15,
        enclosing_body: Some(tcl_lexer::Span::new(0, 20)),
        kind: RunEdgeKind::Source,
    }]);
    assert_eq!(
        order.has_run(point("lib", 5), body_point("app", 10, (0, 20))),
        Some(false),
    );
}

/// TP: a grandchild is ordered against a sibling of its parent, through
/// the deepest common document.
#[test]
fn a_grandchild_is_ordered_through_the_common_document() {
    // app sources exp @10, then mid @20; mid sources leaf @5.
    let order = RunOrder::build(&[
        edge("app", "exp", 10),
        edge("app", "mid", 20),
        edge("mid", "leaf", 5),
    ]);
    assert_eq!(
        order.has_run(point("exp", 999), point("leaf", 0)),
        Some(true)
    );
    assert_eq!(
        order.has_run(point("leaf", 0), point("exp", 999)),
        Some(false)
    );
}

/// TN: documents in different trees have no order — the pre-source-graph
/// behaviour, and what an unrelated pair of files still gets.
#[test]
fn different_trees_are_incomparable() {
    let order = RunOrder::build(&[edge("app", "lib", 10), edge("other", "helper", 10)]);
    assert_eq!(order.has_run(point("lib", 0), point("helper", 0)), None);
    assert_eq!(order.cmp_run(point("lib", 0), point("helper", 0)), None);
}

/// TN: an empty graph orders nothing across documents…
#[test]
fn an_empty_graph_orders_nothing_across_documents() {
    let order = RunOrder::default();
    assert_eq!(order.has_run(point("a", 0), point("b", 0)), None);
    // …and a document the graph has never heard of is equally unordered.
    let order = RunOrder::build(&[edge("app", "lib", 10)]);
    assert_eq!(order.has_run(point("lib", 0), point("stray", 0)), None);
}

/// TP: two statements in the *same* document stay ordered regardless of
/// the graph — the rule that predates this type, unchanged.
#[test]
fn one_document_is_ordered_without_the_graph() {
    let order = RunOrder::default();
    assert_eq!(order.has_run(point("a", 10), point("a", 20)), Some(true));
    assert_eq!(order.has_run(point("a", 20), point("a", 10)), Some(false));
    // Even for a re-sourced file, whose cross-document position abstains.
    let order = RunOrder::build(&[edge("app", "lib", 10), edge("other", "lib", 10)]);
    assert_eq!(
        order.has_run(point("lib", 10), point("lib", 20)),
        Some(true)
    );
}

/// TN (CRITICAL): a file reachable from two different `source` sites has
/// no unique position, so every cross-document comparison touching it
/// abstains — Tcl tolerates re-sourcing, and inventing an order would
/// silently drop references.
#[test]
fn a_re_sourced_document_has_no_position() {
    let order = RunOrder::build(&[edge("app", "lib", 10), edge("app", "lib", 90)]);
    assert_eq!(order.has_run(point("lib", 0), point("app", 50)), None);
    // Two different parents, same story.
    let order = RunOrder::build(&[edge("app", "lib", 10), edge("tool", "lib", 10)]);
    assert_eq!(order.has_run(point("lib", 0), point("app", 50)), None);
}

/// TN: the ambiguity is inherited — a document below a re-sourced one has
/// no unique position either.
#[test]
fn ambiguity_is_inherited_by_descendants() {
    let order = RunOrder::build(&[
        edge("app", "lib", 10),
        edge("app", "lib", 90),
        edge("lib", "deep", 5),
    ]);
    assert_eq!(order.has_run(point("deep", 0), point("app", 50)), None);
}

/// TN: a `source` cycle gives nothing on it a position, and terminates.
#[test]
fn a_source_cycle_abstains() {
    let order = RunOrder::build(&[edge("a", "b", 10), edge("b", "a", 10)]);
    assert_eq!(order.has_run(point("a", 0), point("b", 0)), None);
    // A self-`source` likewise.
    let order = RunOrder::build(&[edge("a", "a", 10), edge("a", "b", 20)]);
    assert_eq!(order.has_run(point("b", 0), point("a", 50)), None);
}

/// `cmp_run` is the strict order: a body-local statement never counts as
/// having run at another document's load level, where `has_run`'s
/// leniency says it may have.
#[test]
fn cmp_run_is_strict_where_has_run_is_lenient() {
    let order = RunOrder::build(&[edge("app", "lib", 900)]);
    let body_stmt = body_point("app", 10, (0, 20));
    // Lenient: the body statement is treated as having run for a query in
    // the sourced child (the body may have been entered).
    assert_eq!(order.has_run(body_stmt, point("lib", 5)), Some(true));
    // Strict: it is *not* known to have run before the child loaded.
    assert_eq!(
        order.cmp_run(body_stmt, point("lib", 5)),
        Some(Ordering::Greater),
        "a body-local statement sorts after every load-level one",
    );
    // Two load-level statements in different files rank by their `source`
    // statements, which is genuine execution order.
    let order = RunOrder::build(&[edge("app", "one", 10), edge("app", "two", 20)]);
    assert_eq!(
        order.cmp_run(point("one", 999), point("two", 0)),
        Some(Ordering::Less),
    );
}

/// Nothing runs before itself, at either level — what keeps an import
/// from conflicting with itself once the order spans documents.
#[test]
fn a_point_does_not_precede_itself() {
    let order = RunOrder::build(&[edge("app", "lib", 10)]);
    assert_eq!(
        order.cmp_run(point("lib", 7), point("lib", 7)),
        Some(Ordering::Equal),
    );
    assert_eq!(order.has_run(point("lib", 7), point("lib", 7)), Some(false));
}

// The `package require` half of the load order.
//
// Oracle, byte-identical on tclsh 8.6.14 and 9.0.4.  `pkg/lib.tcl` holds
//
//   puts "lib.tcl body running"
//   namespace eval ::lib { proc p {} {return P} ; namespace export p }
//   package provide mylib 1.0
//
// (1) A require IS a load event, and the provider's whole body — export
//     included — has run by the time it returns:
//
//       # app.tcl
//       before require: lib not loaded
//       lib.tcl body running
//       after require:  lib loaded
//       app::p -> P
//
// (2) …but only for whichever require runs first.  `a.tcl` and `b.tcl`
//     hold the SAME two lines — a probe, then `package require mylib` —
//     and a driver sources a.tcl then b.tcl:
//
//       a.tcl: before its own require, is lib loaded? NO
//       lib.tcl body running
//       b.tcl: before its own require, is lib loaded? YES
//
//     Identical text, opposite answers.  So a require bounds the
//     provider's position from above and pins nothing.

fn require_edge(parent: &str, child: &str, at: u32) -> RunEdge {
    RunEdge {
        kind: RunEdgeKind::PackageRequire,
        ..edge(parent, child, at)
    }
}

/// TP: the provider's statements have run for every query after the
/// `package require` — oracle case (1), `app::p -> P`.
#[test]
fn a_require_proves_the_provider_has_already_run() {
    let order = RunOrder::build(&[require_edge("app", "lib", 10)]);
    assert_eq!(
        order.has_run(point("lib", 30), point("app", 50)),
        Some(true),
        "`package require` at 10 leaves the provider loaded for the import at 50",
    );
    // …and the mirror: the requiring document's later statement did not
    // run before the provider's, which the same bound settles.
    assert_eq!(
        order.has_run(point("app", 50), point("lib", 30)),
        Some(false),
    );
}

/// TP: the provider's *transitive* files ride the same bound — a file the
/// provider `source`s runs when the provider does.
#[test]
fn the_bound_covers_what_the_provider_sources() {
    let order = RunOrder::build(&[require_edge("app", "lib", 10), edge("lib", "deep", 5)]);
    assert_eq!(
        order.has_run(point("deep", 0), point("app", 50)),
        Some(true)
    );
    assert_eq!(
        order.has_run(point("app", 50), point("deep", 0)),
        Some(false)
    );
}

/// TP: one provider required from many files still ranks — the whole
/// point of a bound rather than a position.  A `source` child entered
/// twice is ambiguous; a `package require`d provider is not, because no
/// require claims the provider ran *there*.
#[test]
fn many_requires_of_one_package_all_bound_it() {
    let order = RunOrder::build(&[
        require_edge("a", "lib", 10),
        require_edge("b", "lib", 10),
        require_edge("c", "lib", 10),
    ]);
    for doc in ["a", "b", "c"] {
        assert_eq!(
            order.has_run(point("lib", 30), point(doc, 50)),
            Some(true),
            "{doc}'s own require bounds the provider for {doc}'s later statements",
        );
    }
}

/// ABSTENTION 1 (`auto_path` is mutable) is the caller's — it never emits
/// an edge for a package two documents provide — but the order must not
/// invent one from the *other* files' requires either: a document with no
/// require of its own is not ordered against the provider.
#[test]
fn a_document_that_does_not_require_the_package_is_not_ordered_by_it() {
    let order = RunOrder::build(&[require_edge("a", "lib", 10)]);
    assert_eq!(
        order.has_run(point("lib", 30), point("bystander", 50)),
        None
    );
    assert_eq!(
        order.cmp_run(point("lib", 30), point("bystander", 50)),
        None
    );
}

/// ABSTENTION 2 (CRITICAL — the package may already be loaded): a query
/// written **above** the `package require` gets `None`, never
/// `Some(false)`.
///
/// Oracle case (2) above: `b.tcl`'s probe, written above its own require,
/// answers YES because `a.tcl` loaded the package first — while the
/// byte-identical probe in `a.tcl` answers NO.  A static `Some(false)`
/// here would revoke a `namespace forget` / `-clear` that really had run.
#[test]
fn a_require_never_proves_the_provider_has_not_run_yet() {
    let order = RunOrder::build(&[require_edge("app", "lib", 10)]);
    assert_eq!(
        order.has_run(point("lib", 30), point("app", 5)),
        None,
        "another file may have required the package before app.tcl started",
    );
    assert_eq!(
        order.has_run(point("app", 5), point("lib", 30)),
        None,
        "…so app.tcl's earlier statement is not known to precede the provider either",
    );
    // A `source` edge in the same shape *does* answer both, which is what
    // makes this an abstention rather than a limitation of the machinery.
    let sourced = RunOrder::build(&[edge("app", "lib", 10)]);
    assert_eq!(
        sourced.has_run(point("lib", 30), point("app", 5)),
        Some(false)
    );
    assert_eq!(
        sourced.has_run(point("app", 5), point("lib", 30)),
        Some(true)
    );
}

/// TN: two documents each brought in by a `package require` are ranked
/// against each other exactly as before — not at all.  Both sides are
/// bounds, and two bounds settle nothing.
#[test]
fn two_package_loaded_documents_are_incomparable() {
    let order = RunOrder::build(&[
        require_edge("app", "one", 10),
        require_edge("app", "two", 20),
    ]);
    assert_eq!(order.has_run(point("one", 0), point("two", 0)), None);
    assert_eq!(order.has_run(point("two", 0), point("one", 0)), None);
    assert_eq!(order.cmp_run(point("one", 0), point("two", 0)), None);
    // The `source` shape of the same workspace *is* ordered — the
    // difference is the load event, not the file layout.
    let sourced = RunOrder::build(&[edge("app", "one", 10), edge("app", "two", 20)]);
    assert_eq!(
        sourced.has_run(point("one", 999), point("two", 0)),
        Some(true)
    );
}

/// TN: a document that is both `source`d and `package require`d has two
/// incompatible stories — the `source` says "it ran exactly there", the
/// require says "it had already run" — so it gets neither.
#[test]
fn a_document_both_sourced_and_required_is_ambiguous() {
    let order = RunOrder::build(&[edge("app", "lib", 90), require_edge("app", "lib", 10)]);
    assert_eq!(order.has_run(point("lib", 0), point("app", 50)), None);
    assert_eq!(order.has_run(point("app", 50), point("lib", 0)), None);
}

/// TP: the bound is judged by `in_effect_within` like any other statement
/// — a `package require` at a document's load level counts for a query
/// inside one of that document's proc bodies, however far below it is
/// written, because the whole file loads before any body runs.
#[test]
fn a_body_local_query_observes_a_later_top_level_require() {
    let order = RunOrder::build(&[require_edge("app", "lib", 900)]);
    assert_eq!(
        order.has_run(point("lib", 5), body_point("app", 10, (0, 20))),
        Some(true),
    );
    // …but a require written inside that same body, after the query, is
    // an ordinary later statement of the running script — and this time
    // the abstention applies, because "not yet" is what a bound cannot
    // say.
    let order = RunOrder::build(&[RunEdge {
        kind: RunEdgeKind::PackageRequire,
        ..RunEdge {
            parent: "app".to_owned(),
            child: "lib".to_owned(),
            at: 15,
            enclosing_body: Some(tcl_lexer::Span::new(0, 20)),
            kind: RunEdgeKind::Source,
        }
    }]);
    assert_eq!(
        order.has_run(point("lib", 5), body_point("app", 10, (0, 20))),
        None,
    );
}

/// `cmp_run` inherits the same one-sidedness: the conflict rule may learn
/// that a provider's import ran *first*, never that it ran *second*.
#[test]
fn cmp_run_reads_only_the_half_the_bound_supports() {
    let order = RunOrder::build(&[require_edge("app", "lib", 10)]);
    assert_eq!(
        order.cmp_run(point("lib", 30), point("app", 50)),
        Some(Ordering::Less),
        "the provider's whole body precedes a statement below the require",
    );
    assert_eq!(
        order.cmp_run(point("app", 50), point("lib", 30)),
        Some(Ordering::Greater),
    );
    // Above the require, neither direction is a fact.
    assert_eq!(order.cmp_run(point("lib", 30), point("app", 5)), None);
    assert_eq!(order.cmp_run(point("app", 5), point("lib", 30)), None);
}

/// A require bounds the provider and its sourced descendants.
#[test]
fn package_alternatives_cover_the_required_tree_and_nothing_else() {
    let order = RunOrder::build(&[require_edge("app", "lib", 10), edge("lib", "deep", 5)]);
    let before = point("app", 0);
    let after = point("app", 11);
    for doc in ["lib", "deep"] {
        let provider_point = point(doc, 0);
        assert_eq!(order.has_run(provider_point, after), Some(true), "{doc}");
        assert_eq!(
            order.cmp_run(after, provider_point),
            Some(Ordering::Greater),
            "{doc}"
        );
        assert_eq!(order.has_run(provider_point, before), None, "{doc}");
    }
    assert_eq!(order.cmp_run(before, after), Some(Ordering::Less));
}

/// Source-only trees keep their exact order in both directions.
#[test]
fn a_workspace_with_no_package_edge_has_no_alternatives() {
    let order = RunOrder::build(&[edge("a", "b", 10), edge("b", "c", 5)]);
    let points = [point("a", 0), point("b", 0), point("c", 0)];
    for (i, &earlier) in points.iter().enumerate() {
        for &later in &points[i + 1..] {
            assert_eq!(order.has_run(earlier, later), Some(true));
            assert_eq!(order.has_run(later, earlier), Some(false));
            assert_eq!(order.cmp_run(earlier, later), Some(Ordering::Less));
            assert_eq!(order.cmp_run(later, earlier), Some(Ordering::Greater));
        }
    }
}

/// Incompatible entry routes withhold cross-document order for the provider
/// and for documents it sources.
#[test]
fn an_ambiguous_document_gets_no_alternatives() {
    let edges = [require_edge("app", "lib", 10), edge("other", "lib", 3)];
    let order = RunOrder::build(&edges);
    let nested_order =
        RunOrder::build(&[edges[0].clone(), edges[1].clone(), edge("lib", "deep", 1)]);
    for (order, doc) in [(&order, "lib"), (&nested_order, "deep")] {
        for entry in [point("app", 11), point("other", 4)] {
            let child = point(doc, 0);
            assert_eq!(order.has_run(child, entry), None);
            assert_eq!(order.cmp_run(child, entry), None);
            assert_eq!(order.cmp_run(entry, child), None);
        }
    }
}

/// An unknown document has no cross-document order.
#[test]
fn an_unknown_document_has_no_alternatives() {
    let order = RunOrder::build(&[require_edge("app", "lib", 10)]);
    let unknown = point("never-indexed", 0);
    for known in [point("lib", 0), point("app", 11)] {
        assert_eq!(order.has_run(unknown, known), None);
        assert_eq!(order.cmp_run(known, unknown), None);
    }
    let empty = RunOrder::default();
    assert_eq!(empty.has_run(point("a", 0), point("b", 0)), None);
    assert_eq!(empty.cmp_run(point("b", 0), point("a", 0)), None);
}

/// Each require site independently bounds the same provider.
#[test]
fn every_require_site_survives_the_per_document_fold() {
    let order = RunOrder::build(&[
        require_edge("a", "lib", 10),
        require_edge("b", "lib", 20),
        require_edge("c", "lib", 30),
    ]);
    let provider = point("lib", 0);
    for (doc, at) in [("a", 10), ("b", 20), ("c", 30)] {
        assert_eq!(order.has_run(provider, point(doc, at)), None, "{doc}");
        let after = point(doc, at + 1);
        assert_eq!(order.has_run(provider, after), Some(true), "{doc}");
        assert_eq!(
            order.cmp_run(after, provider),
            Some(Ordering::Greater),
            "{doc}"
        );
    }
}

/// Precedence can use an upper bound when the other point pins the answer.
#[test]
fn trust_needs_the_side_the_answer_rests_on() {
    let order = RunOrder::build(&[
        edge("app", "exact", 10),
        require_edge("app", "bound", 20),
        require_edge("app", "other-bound", 30),
    ]);
    let exact = point("exact", 0);
    let bound = point("bound", 0);
    let early = point("app", 5);
    let late = point("app", 40);
    let other_bound = point("other-bound", 0);

    assert_eq!(order.has_run(exact, late), Some(true));
    assert_eq!(order.has_run(late, exact), Some(false));
    assert_eq!(order.has_run(bound, late), Some(true));
    assert_eq!(order.has_run(bound, early), None);
    assert_eq!(order.has_run(late, bound), Some(false));
    assert_eq!(order.has_run(early, bound), None);
    assert_eq!(order.has_run(bound, other_bound), None);
    assert_eq!(order.has_run(other_bound, bound), None);
}
