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

//! Which `namespace export` patterns are in force — the one owner of that
//! question for the analyser, the language server and the workspace index.
//!
//! A namespace's export list is state on a timeline, written by
//! `NamespaceExportCmd` / `Tcl_Export` (`tclNamesp.c`, the same in 8.4.20 to
//! 9.1.0), and the analyser records it as an ordered event log
//! ([`SignatureNamespaceExport`]): one entry per pattern word, and a
//! tombstone for each `-clear`. The rules C applies, and this module folds:
//!
//! - Every `namespace export` appends; patterns from several commands
//!   accumulate.
//! - `-clear` empties the list before the same command's patterns are added,
//!   so `namespace export a b; namespace export -clear b` leaves `b`. Only
//!   the exact word `-clear` in first position clears (`strcmp`, no prefix):
//!   `-cl`, or a second `-clear`, is a pattern.
//! - A pattern with a namespace qualifier fails (`invalid export pattern
//!   "::bad": pattern can't specify a namespace`), and the command stops at
//!   that word; the patterns before it stay ([`accepts_pattern`]).
//! - A duplicate pattern is not added again. Every question here is "does
//!   some pattern admit this name", so a duplicate changes no answer and the
//!   log keeps both words, which rename still has to rewrite.
//! - A pattern admits a name by `Tcl_StringMatch` ([`admits`]); a pattern
//!   with none of `*?[\` names exactly one command (`TclMatchIsTrivial`,
//!   [`names_one_command`]).
//!
//! What "had this event run by that point" means is the caller's: load order
//! within one document ([`DocumentOrder`], [`LoadOrder`]), and the `source`
//! graph across a workspace (`tcl_lsp_core::source_graph::RunOrder`). Each
//! implements [`ExportTimeline`], and the folds here are written once over it.

use std::collections::HashSet;

use tcl_lexer::Span;

use super::indirection::{in_effect_within, surely_in_effect_within};
use super::types::AnalysisResult;
use crate::signature_scan::types::SignatureNamespaceExport;

/// An order over the points export events are written at.
pub trait ExportTimeline<P: Copy> {
    /// Whether `event` had run when `query` ran: `None` when nothing orders
    /// them. A fold reading `None` abstains toward keeping a name exported.
    fn has_run(&self, event: P, query: P) -> Option<bool>;

    /// Whether `event` **certainly** ran before `query`, for a gate that
    /// must prove a change safe.
    fn surely_ran(&self, event: P, query: P) -> bool;
}

/// One `namespace export` event: a pattern, or a `-clear` tombstone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportEvent<'e, P> {
    /// The pattern as written, relative to the exporting namespace. Empty
    /// and ignored when [`Self::clears`].
    pub pattern: &'e str,
    /// `true` for a `-clear` tombstone.
    pub clears: bool,
    /// Where the event sits on the caller's [`ExportTimeline`].
    pub at: P,
}

impl<'e, P> ExportEvent<'e, P> {
    /// The event a recorded `namespace export` word stands for, placed at
    /// `at`.
    #[must_use]
    pub fn of(record: &'e SignatureNamespaceExport, at: P) -> Self {
        Self {
            pattern: &record.pattern,
            clears: record.clears,
            at,
        }
    }
}

/// Whether `Tcl_Export` accepts `pattern`: it must name no namespace, so any
/// `::` fails it, relative (`a::b`), absolute (`::bad`) or naming the
/// exporting namespace itself.
#[must_use]
pub fn accepts_pattern(pattern: &str) -> bool {
    !tcl_syntax::naming::is_qualified(pattern.as_bytes())
}

/// Whether export `pattern` admits the command tail `name`.
#[must_use]
pub fn admits(pattern: &str, name: &str) -> bool {
    tcl_syntax::glob::string_match(pattern, name)
}

/// Whether `pattern` names exactly one command, its own text — C's
/// `TclMatchIsTrivial`. Such a pattern is that command's name written as
/// data, so renaming the command rewrites it; a glob names no command.
#[must_use]
pub fn names_one_command(pattern: &str) -> bool {
    tcl_syntax::glob::is_literal(pattern)
}

/// The export patterns that may be in force at `query`, each with the point
/// its `namespace export` was written at, in recorded order.
///
/// A pattern may be in force when its event may have run by `query` and no
/// `-clear` that may have run by then is known to have run after it. Events
/// nothing orders against `query` count as run, and a `-clear` nothing
/// orders against a pattern revokes nothing: navigation keeps answering
/// rather than drop a real binding on a guess.
pub fn in_force<'e, P: Copy>(
    events: impl IntoIterator<Item = ExportEvent<'e, P>>,
    order: &(impl ExportTimeline<P> + ?Sized),
    query: P,
) -> Vec<(&'e str, P)> {
    let (patterns, clears) = visible(events, order, query);
    patterns
        .into_iter()
        .filter(|&(_, p)| {
            !clears
                .iter()
                .any(|&clear| order.has_run(clear, p) == Some(false))
        })
        .collect()
}

/// Every export pattern that may be in force at `query`, each paired with
/// whether it surely is.
///
/// - A pattern may be in force unless a `-clear` that surely ran by `query`
///   surely ran after it.
/// - It surely is when its own `namespace export` surely ran by `query`, and
///   every `-clear` that may have run by then surely ran before it.
///
/// An export or `-clear` in another proc's body may or may not have run, so
/// it can make a pattern possible but never sure. Under `namespace export
/// wo*`, tclsh 8.5.19 to 9.1.0 do not export `job` through the `*` of a `proc
/// widen {} { namespace eval tool { namespace export * } }` that is never
/// called, and a `-clear` in such a proc leaves `wo*` exporting.
pub fn in_force_surely<'e, P: Copy>(
    events: impl IntoIterator<Item = ExportEvent<'e, P>>,
    order: &(impl ExportTimeline<P> + ?Sized),
    query: P,
) -> Vec<(&'e str, bool)> {
    let (patterns, clears) = visible(events, order, query);
    patterns
        .into_iter()
        .filter(|&(_, p)| {
            !clears
                .iter()
                .any(|&c| order.surely_ran(c, query) && order.surely_ran(p, c))
        })
        .map(|(pattern, p)| {
            let sure = order.surely_ran(p, query)
                && clears.iter().all(|&clear| order.surely_ran(clear, p));
            (pattern, sure)
        })
        .collect()
}

/// The pattern that stops exporting a command renamed from `old_tail` to
/// `new_tail`, when nothing in `in_force` ([`in_force_surely`]) surely exports
/// the new name instead.
///
/// A literal pattern spelling the old name is rewritten with the command; a
/// glob names no command and stays as it is.
#[must_use]
pub fn pattern_lost_by_rename<'e>(
    in_force: &[(&'e str, bool)],
    old_tail: &str,
    new_tail: &str,
) -> Option<&'e str> {
    let keeps = |pattern: &str| {
        if names_one_command(pattern) {
            pattern == old_tail || pattern == new_tail
        } else {
            admits(pattern, new_tail)
        }
    };
    if in_force
        .iter()
        .any(|&(pattern, sure)| sure && keeps(pattern))
    {
        return None;
    }
    in_force
        .iter()
        .map(|&(pattern, _)| pattern)
        .find(|pattern| admits(pattern, old_tail) && !keeps(pattern))
}

/// Whether some pattern that may be in force at `query` admits `name`.
pub fn exports<'e, P: Copy>(
    events: impl IntoIterator<Item = ExportEvent<'e, P>>,
    name: &str,
    order: &(impl ExportTimeline<P> + ?Sized),
    query: P,
) -> bool {
    in_force(events, order, query)
        .iter()
        .any(|&(pattern, _)| admits(pattern, name))
}

/// The patterns and the `-clear`s that may have run by `query`.
type Visible<'e, P> = (Vec<(&'e str, P)>, Vec<P>);

fn visible<'e, P: Copy>(
    events: impl IntoIterator<Item = ExportEvent<'e, P>>,
    order: &(impl ExportTimeline<P> + ?Sized),
    query: P,
) -> Visible<'e, P> {
    let mut patterns = Vec::new();
    let mut clears = Vec::new();
    for event in events {
        if !order.has_run(event.at, query).unwrap_or(true) {
            continue;
        }
        if event.clears {
            clears.push(event.at);
        } else {
            patterns.push((event.pattern, event.at));
        }
    }
    (patterns, clears)
}

/// A set of export patterns, split so that asking about many names costs a
/// hash probe per name plus a glob match per non-literal pattern —
/// `namespace export Resistor R Capacitor C …` is the common shape.
#[derive(Debug, Default, Clone)]
pub struct ExportSet<'e> {
    literal: HashSet<&'e str>,
    globs: Vec<&'e str>,
}

impl<'e> ExportSet<'e> {
    /// Whether some pattern in the set admits `name`.
    #[must_use]
    pub fn admits(&self, name: &str) -> bool {
        self.literal.contains(name) || self.globs.iter().any(|p| admits(p, name))
    }

    /// The names the set's literal patterns admit, in no particular order.
    pub fn literal_names(&self) -> impl Iterator<Item = &'e str> + '_ {
        self.literal.iter().copied()
    }

    /// Whether any pattern in the set is a glob.
    #[must_use]
    pub fn has_globs(&self) -> bool {
        !self.globs.is_empty()
    }
}

impl<'e> FromIterator<&'e str> for ExportSet<'e> {
    fn from_iter<I: IntoIterator<Item = &'e str>>(patterns: I) -> Self {
        let (literal, globs): (Vec<_>, Vec<_>) =
            patterns.into_iter().partition(|p| names_one_command(p));
        Self {
            literal: literal.into_iter().collect(),
            globs,
        }
    }
}

/// An offset with the innermost proc or class body around it.
pub type PlacedOffset = (u32, Option<Span>);

/// [`DocumentOrder`] over points whose bodies are already known, for a fold
/// asked many times.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoadOrder;

impl ExportTimeline<PlacedOffset> for LoadOrder {
    fn has_run(&self, event: PlacedOffset, query: PlacedOffset) -> Option<bool> {
        Some(in_effect_within(event.0, query.0, query.1))
    }

    fn surely_ran(&self, event: PlacedOffset, query: PlacedOffset) -> bool {
        surely_in_effect_within(event.0, event.1, query.0, query.1)
    }
}

/// Only what certainly ran counts as run: an event in a proc body that may
/// never be called is invisible, whether it exports or clears. For a check
/// that reports only what the program surely does; under `namespace export
/// f`, a `-clear` in a proc nothing calls leaves `f` exported (tclsh 8.4.20 to
/// 9.1.0).
#[derive(Debug, Clone, Copy)]
pub struct Surely<O>(pub O);

impl<P: Copy, O: ExportTimeline<P>> ExportTimeline<P> for Surely<O> {
    fn has_run(&self, event: P, query: P) -> Option<bool> {
        Some(self.0.surely_ran(event, query))
    }

    fn surely_ran(&self, event: P, query: P) -> bool {
        self.0.surely_ran(event, query)
    }
}

/// Load order within one analysed document: the whole file loads before any
/// proc body runs, and a statement in a body is certain only to a later
/// point of that same body ([`in_effect_within`],
/// [`surely_in_effect_within`]). Points are byte offsets.
#[derive(Debug, Clone, Copy)]
pub struct DocumentOrder<'r>(pub &'r AnalysisResult);

impl DocumentOrder<'_> {
    fn body(self, at: u32) -> Option<Span> {
        self.0.innermost_definition_body_span(at)
    }
}

impl ExportTimeline<u32> for DocumentOrder<'_> {
    fn has_run(&self, event: u32, query: u32) -> Option<bool> {
        Some(in_effect_within(event, query, self.body(query)))
    }

    fn surely_ran(&self, event: u32, query: u32) -> bool {
        surely_in_effect_within(event, self.body(event), query, self.body(query))
    }
}

/// `ns`'s export events in `result`, placed at their byte offsets.
pub fn document_events<'r, 'n>(
    result: &'r AnalysisResult,
    ns: &'n str,
) -> impl Iterator<Item = ExportEvent<'r, u32>> + use<'r, 'n> {
    result
        .namespace_exports
        .iter()
        .filter(move |e| e.ns == ns)
        .map(|e| ExportEvent::of(e, e.range.start()))
}

/// Whether `ns` may export `name` at offset `at` of the analysed document.
#[must_use]
pub fn exported_at(result: &AnalysisResult, ns: &str, name: &str, at: u32) -> bool {
    exports(
        document_events(result, ns),
        name,
        &DocumentOrder(result),
        at,
    )
}

/// Whether `ns` surely exports `name` at offset `at` of the analysed
/// document, reading only events that certainly ran ([`Surely`]).
#[must_use]
pub fn surely_exported_at(result: &AnalysisResult, ns: &str, name: &str, at: u32) -> bool {
    exports(
        document_events(result, ns),
        name,
        &Surely(DocumentOrder(result)),
        at,
    )
}

/// [`in_force_surely`] for `ns` at offset `at` of the analysed document.
#[must_use]
pub fn in_force_surely_at<'r>(
    result: &'r AnalysisResult,
    ns: &str,
    at: u32,
) -> Vec<(&'r str, bool)> {
    in_force_surely(document_events(result, ns), &DocumentOrder(result), at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyser::Analyser;

    /// Walk order: every event recorded so far has run, in the order recorded.
    /// Points are indices into the record log; ask at [`Self::NOW`].
    #[derive(Debug, Clone, Copy, Default)]
    struct RecordingOrder;

    impl RecordingOrder {
        /// The query point after every recorded event.
        const NOW: usize = usize::MAX;
    }

    impl ExportTimeline<usize> for RecordingOrder {
        fn has_run(&self, event: usize, query: usize) -> Option<bool> {
            Some(event < query)
        }

        fn surely_ran(&self, event: usize, query: usize) -> bool {
            event < query
        }
    }

    fn pattern(p: &str, at: usize) -> ExportEvent<'_, usize> {
        ExportEvent {
            pattern: p,
            clears: false,
            at,
        }
    }

    fn clear(at: usize) -> ExportEvent<'static, usize> {
        ExportEvent {
            pattern: "",
            clears: true,
            at,
        }
    }

    fn now(events: &[ExportEvent<'static, usize>]) -> Vec<&'static str> {
        in_force(events.iter().copied(), &RecordingOrder, RecordingOrder::NOW)
            .into_iter()
            .map(|(p, _)| p)
            .collect()
    }

    /// `namespace export a b; namespace export -clear c d; namespace export
    /// e` leaves `c d e` (tclsh 8.4.20 to 9.1.0).
    #[test]
    fn a_clear_keeps_only_what_follows_it() {
        let events = [
            pattern("a", 0),
            pattern("b", 1),
            clear(2),
            pattern("c", 3),
            pattern("d", 4),
            pattern("e", 5),
        ];
        assert_eq!(now(&events), vec!["c", "d", "e"]);
        assert_eq!(now(&events[..2]), vec!["a", "b"]);
        assert!(now(&events[..3]).is_empty());
    }

    #[test]
    fn tcl_export_rejects_any_qualified_pattern() {
        for bad in ["::bad", "a::b", "tool::x", "x::", "a:::b"] {
            assert!(!accepts_pattern(bad), "{bad}");
        }
        for good in ["p", "p:", ":p", "-clear", "*", "p[ab]", "a\\b"] {
            assert!(accepts_pattern(good), "{good}");
        }
    }

    /// `TclMatchIsTrivial`: none of `*?[\`. A `]` alone is literal.
    #[test]
    fn only_a_pattern_without_glob_metacharacters_names_one_command() {
        for literal in ["work", "a]", "-clear", "p:"] {
            assert!(names_one_command(literal), "{literal}");
        }
        for glob in ["wo*", "w?rk", "p[ab]", "w\\ork"] {
            assert!(!names_one_command(glob), "{glob}");
        }
    }

    #[test]
    fn an_export_set_admits_what_its_patterns_match() {
        let set: ExportSet<'_> = ["work", "get*", "p[ab]", "w\\ork"].into_iter().collect();
        for name in ["work", "getX", "get", "pa", "pb"] {
            assert!(set.admits(name), "{name}");
        }
        for name in ["wor", "setX", "pc", "w\\ork", ""] {
            assert!(!set.admits(name), "{name}");
        }
        assert!(set.has_globs());
        assert_eq!(set.literal_names().collect::<Vec<_>>(), vec!["work"]);
    }

    /// The whole file loads before a body runs: a body that exports after a
    /// top-level `-clear` written below it still exports, tclsh 8.4.20 to
    /// 9.1.0 alike. Only the body's own point is sure of the body's export.
    #[test]
    fn document_order_is_load_order() {
        let src = "proc setup {} {\n    namespace eval ::N {namespace export f}\n    set here 1\n}\nnamespace eval N {namespace export -clear}\nset top 1\n";
        let result = Analyser::new().analyse(src, "tcl8.6").clone();
        let in_body = u32::try_from(src.find("set here").unwrap()).unwrap();
        let top = u32::try_from(src.find("set top").unwrap()).unwrap();
        assert!(exported_at(&result, "::N", "f", in_body));
        assert_eq!(
            in_force_surely_at(&result, "::N", in_body),
            vec![("f", true)]
        );
        assert!(exported_at(&result, "::N", "f", top));
        assert_eq!(in_force_surely_at(&result, "::N", top), vec![("f", false)]);
        assert!(!exported_at(&result, "::N", "g", in_body));
        assert!(surely_exported_at(&result, "::N", "f", in_body));
        assert!(!surely_exported_at(&result, "::N", "f", top));
    }

    /// A `-clear` in a proc nothing calls revokes nothing that surely ran.
    #[test]
    fn surely_ignores_events_in_other_bodies() {
        let src = "namespace eval N {namespace export f}
proc reset {} {namespace eval ::N {namespace export -clear}}
set top 1
";
        let result = Analyser::new().analyse(src, "tcl8.6").clone();
        let top = u32::try_from(src.find("set top").unwrap()).unwrap();
        assert!(surely_exported_at(&result, "::N", "f", top));
        assert_eq!(in_force_surely_at(&result, "::N", top), vec![("f", false)]);
    }
}
