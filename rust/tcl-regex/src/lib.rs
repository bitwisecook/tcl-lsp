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

//! Pure-Rust engines for Tcl 9's Advanced Regular Expression (ARE) dialect and
//! Jim084's bundled integer-program regexp dialect. The ARE engine preserves
//! behavioural fidelity with `tclsh` 9.0 — the same match
//! positions, submatch participation, [`Regex::nsub`], [`Regex::info`] bits,
//! and [`ErrorCode`] compile errors.
//!
//! # Relationship to Henry Spencer's engine
//!
//! The ARE dialect and its reference implementation are the work of Henry
//! Spencer (Copyright © 1998, 1999 Henry Spencer). **The ARE engine is an
//! independent, from-scratch implementation: it shares no source code with
//! Spencer's C, and it uses a different matching algorithm and different data
//! structures.** Spencer's engine compiles the pattern to a *colored NFA* and
//! matches with a lazily-built *DFA superstate cache* plus a recursive
//! `cdissect` pass (`regcomp.c`, `regc_nfa.c`, `regc_color.c`, `regexec.c`,
//! `rege_dfa.c`). This crate instead parses to a typed [`ast::Node`] tree
//! ([`parser`]) and matches it *directly* by reachable-set (Thompson-style)
//! simulation plus a recursive submatch dissector, with a separate
//! continuation-passing backtracker for backreferences ([`exec`]). A regular
//! pattern is first scanned for where its leftmost match starts by a
//! Pike-style simulation of a flat instruction program compiled from the same
//! tree ([`nfa`]). There is no color map and no DFA construction in the ARE
//! implementation. [`jim`] retains Jim's distinct integer program, original
//! `CString` extents, byte ranges and pinned UTF8 decoding/case rules.
//!
//! What this implementation takes from Spencer is the *specification*, not the
//! code: the ARE syntax and semantics it must reproduce, a few well-known
//! design ideas it deliberately mirrors (the extent-then-dissect two-phase
//! structure, and the `x{m,n}` → `x{m-1,n-1} x` bound transform), and the
//! interface constant values ([`InfoFlag`] / [`ErrorCode`]). Compliance is
//! verified against Spencer's own regression corpus, `reg.test` (see `tests/`),
//! which is reproduced verbatim under its original permissive license
//! (Copyright © 1998, 1999 Henry Spencer) and is **not** covered by this
//! crate's license. See `DUAL-LICENSING.md` at the repository root.

// Codepoints and octal flag-bit constants are clearer without digit
// separators; the engine carries codepoints as i64 internally but every
// value is provably within u32 range, so the codepoint casts are sound.
#![allow(
    clippy::unreadable_literal,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_lines,
    clippy::too_many_arguments
)]

mod ast;
#[cfg(feature = "cmd-core")]
pub mod cmd_core;
pub mod defs;
mod exec;
mod inspect;
pub mod jim;
mod nfa;
mod parser;
mod source;
pub use source::{PatternComponent, PatternRole, are_components};

pub use defs::Err as ErrorCode;
pub use exec::{ExecLimits, ExecOutcome, ExecStop, ExecWork, MATCH_FUEL, Span};
pub use inspect::{
    Anchor, AtomKind, BracketLiteralMember, CaptureParticipation, ContradictoryAnchor,
    EditorComponent, EditorComponentKind, LinearChoiceElement, LinearElement, LinearOptionalSuffix,
    LinearTerm, LiteralBranch, LiteralRequirement, Repetition, RepetitionRisk, RepetitionRiskKind,
    SyntaxFacts,
};

use ast::Node;
use std::sync::OnceLock;

/// A compile diagnostic in the exact units supplied to the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompileError {
    /// The same error code as the runtime compile API reports.
    pub code: ErrorCode,
    /// The offending syntax in parser input units, or an empty span at EOF.
    pub span: Span,
}

/// Components recorded by the parser, including before the first syntax error.
#[derive(Debug)]
pub struct EditorInspection {
    pub components: Vec<EditorComponent>,
    pub error: Option<CompileError>,
}

/// A located regex feature that carries meaning beyond its spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyntaxFeatureKind {
    /// A bare wildcard dot. Escaped dots and dots within a class are excluded.
    Wildcard,
    /// A bracket expression, including its delimiters.
    CharacterClass,
    /// A resolved reference to an earlier capture.
    Backreference,
    /// The opening token of a positive or negative lookahead.
    Lookahead,
}

/// A feature and its half-open span in the indexed units supplied to the parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxFeature {
    pub kind: SyntaxFeatureKind,
    pub span: Span,
}

/// One of the `re_info` bits the engine reports about a compiled pattern
/// (`testregexp -about`). The discriminants are the Tcl `REG_U*` bit values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum InfoFlag {
    /// `REG_UBACKREF` — a back reference was used.
    Backref = defs::REG_UBACKREF,
    /// `REG_ULOOKAHEAD` — a lookahead constraint was used.
    Lookahead = defs::REG_ULOOKAHEAD,
    /// `REG_UBOUNDS` — a `{m,n}` bound was used.
    Bounds = defs::REG_UBOUNDS,
    /// `REG_UBRACES` — a literal `{` was treated as ordinary.
    Braces = defs::REG_UBRACES,
    /// `REG_UBSALNUM` — a `\<alphanumeric>` escape was seen.
    BsAlnum = defs::REG_UBSALNUM,
    /// `REG_UPBOTCH` — the POSIX unmatched-`)` botch was exercised.
    PBotch = defs::REG_UPBOTCH,
    /// `REG_UBBS` — a backslash was seen inside brackets.
    Bbs = defs::REG_UBBS,
    /// `REG_UNONPOSIX` — a non-POSIX construct was used.
    NonPosix = defs::REG_UNONPOSIX,
    /// `REG_UUNSPEC` — POSIX-unspecified syntax was used.
    Unspec = defs::REG_UUNSPEC,
    /// `REG_UUNPORT` — an unportable (machine-specific) construct was used.
    Unport = defs::REG_UUNPORT,
    /// `REG_ULOCALE` — a locale-dependent construct was used.
    Locale = defs::REG_ULOCALE,
    /// `REG_UEMPTYMATCH` — the RE can match the empty string.
    EmptyMatch = defs::REG_UEMPTYMATCH,
    /// `REG_UIMPOSSIBLE` — the RE cannot match anything.
    Impossible = defs::REG_UIMPOSSIBLE,
    /// `REG_USHORTEST` — the RE prefers the shortest match.
    Shortest = defs::REG_USHORTEST,
}

impl InfoFlag {
    /// All flags in `re_info` bit order (LSB first) — the order
    /// `testregexp -about` reports them.
    pub const ALL: [InfoFlag; 14] = [
        InfoFlag::Backref,
        InfoFlag::Lookahead,
        InfoFlag::Bounds,
        InfoFlag::Braces,
        InfoFlag::BsAlnum,
        InfoFlag::PBotch,
        InfoFlag::Bbs,
        InfoFlag::NonPosix,
        InfoFlag::Unspec,
        InfoFlag::Unport,
        InfoFlag::Locale,
        InfoFlag::EmptyMatch,
        InfoFlag::Impossible,
        InfoFlag::Shortest,
    ];

    /// The Tcl name, e.g. `REG_UNONPOSIX`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            InfoFlag::Backref => "REG_UBACKREF",
            InfoFlag::Lookahead => "REG_ULOOKAHEAD",
            InfoFlag::Bounds => "REG_UBOUNDS",
            InfoFlag::Braces => "REG_UBRACES",
            InfoFlag::BsAlnum => "REG_UBSALNUM",
            InfoFlag::PBotch => "REG_UPBOTCH",
            InfoFlag::Bbs => "REG_UBBS",
            InfoFlag::NonPosix => "REG_UNONPOSIX",
            InfoFlag::Unspec => "REG_UUNSPEC",
            InfoFlag::Unport => "REG_UUNPORT",
            InfoFlag::Locale => "REG_ULOCALE",
            InfoFlag::EmptyMatch => "REG_UEMPTYMATCH",
            InfoFlag::Impossible => "REG_UIMPOSSIBLE",
            InfoFlag::Shortest => "REG_USHORTEST",
        }
    }
}

/// The set of `re_info` bits for a compiled pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Info(i32);

impl Info {
    #[must_use]
    pub fn bits(self) -> i32 {
        self.0
    }
    #[must_use]
    pub fn contains(self, f: InfoFlag) -> bool {
        self.0 & (f as i32) != 0
    }
    /// The flags present, in `re_info` bit order.
    #[must_use]
    pub fn flags(self) -> Vec<InfoFlag> {
        InfoFlag::ALL
            .iter()
            .copied()
            .filter(|f| self.contains(*f))
            .collect()
    }
}

/// A compiled regular expression.
pub struct Regex {
    root: Node,
    nsub: usize,
    info: i32,
    cflags: i32,
    has_backref: bool,
    /// The start scan's program, built by the first search that needs it.
    scan: OnceLock<Option<nfa::Program>>,
}

impl Regex {
    /// Compile `pattern` (codepoints) under the engine compile flags `cflags`
    /// (`defs::REG_*`). Use [`defs::REG_ADVANCED`] for the Tcl default ARE.
    ///
    /// # Errors
    /// The first [`ErrorCode`] encountered, matching Tcl's behaviour.
    pub fn compile(pattern: &[u32], cflags: i32) -> Result<Regex, ErrorCode> {
        Self::compile_located(pattern, cflags).map_err(|error| error.code)
    }

    /// Compile while retaining the location of the first error.
    ///
    /// # Errors
    /// The first compile error and its location in the supplied input units.
    pub fn compile_located(pattern: &[u32], cflags: i32) -> Result<Regex, CompileError> {
        let c = parser::compile(pattern, cflags, None)?;
        let has_backref = contains_backref(&c.root);
        Ok(Regex {
            root: c.root,
            nsub: c.nsub,
            info: c.info,
            cflags: c.cflags,
            has_backref,
            scan: OnceLock::new(),
        })
    }

    /// Inspect a pattern using the same grammar and flags as compilation.
    ///
    /// # Errors
    /// The first compile error and its location in the supplied input units.
    pub fn inspect(pattern: &[u32], cflags: i32) -> Result<SyntaxFacts, CompileError> {
        let mut inspection = inspect::Inspection {
            collect_bracket_literals: true,
            ..inspect::Inspection::default()
        };
        let compiled = parser::compile(pattern, cflags, Some(&mut inspection))?;
        inspection
            .empty_alternatives
            .sort_unstable_by_key(|span| span.start);
        inspection.empty_alternatives.dedup();
        Ok(SyntaxFacts {
            features: inspection.features,
            capture_count: compiled.nsub,
            info: Info(compiled.info),
            root: compiled.root,
            atoms: inspection.atoms,
            flags: compiled.cflags,
            empty_alternatives: inspection.empty_alternatives,
        })
    }

    /// Return parsed editor components, retaining constructs recognized before
    /// an incomplete or malformed suffix. Spans are half-open regex input-unit
    /// ranges. Validity remains the result of [`Regex::inspect`].
    #[must_use]
    pub fn inspect_editor(pattern: &[u32], cflags: i32) -> Vec<EditorComponent> {
        Self::inspect_editor_with_error(pattern, cflags).components
    }

    /// Collect located editor components and the first compile error in one pass.
    #[must_use]
    pub fn inspect_editor_with_error(pattern: &[u32], cflags: i32) -> EditorInspection {
        let mut inspection = inspect::Inspection::default();
        let error = parser::compile(pattern, cflags, Some(&mut inspection)).err();
        inspection
            .editor_components
            .sort_unstable_by_key(|item| item.span.start);
        inspection
            .editor_components
            .dedup_by(|a, b| a.kind == b.kind && a.span == b.span);
        EditorInspection {
            components: inspection.editor_components,
            error,
        }
    }

    /// Compile from a `&str` pattern.
    ///
    /// # Errors
    /// As [`Regex::compile`].
    pub fn compile_str(pattern: &str, cflags: i32) -> Result<Regex, ErrorCode> {
        let cps: Vec<u32> = pattern.chars().map(|c| c as u32).collect();
        Regex::compile(&cps, cflags)
    }

    /// The number of capturing subexpressions (`re_nsub`).
    #[must_use]
    pub fn nsub(&self) -> usize {
        self.nsub
    }

    /// The `re_info` bits.
    #[must_use]
    pub fn info(&self) -> Info {
        Info(self.info)
    }

    /// Match against `subject` (codepoints), searching from character `from`,
    /// under exec flags `eflags` (`REG_NOTBOL` / `REG_NOTEOL`), within the
    /// default work budget ([`MATCH_FUEL`]). The answer is three-way: the
    /// capture spans of a completed match (index 0 = whole match; `None` =
    /// non-participating subexpression), a completed no-match, or the
    /// [`ExecStop`] that left the search incomplete — which proves neither
    /// (`docs/design/compiler/value-evaluation.md` § *The typed precision
    /// result*).
    #[must_use]
    pub fn exec(&self, subject: &[u32], from: usize, eflags: i32) -> ExecOutcome {
        self.exec_with(subject, from, eflags, &ExecLimits::default())
    }

    /// [`Self::exec`] under `limits`: a work budget of the caller's, and the
    /// token that stops the search where the budget is charged.
    #[must_use]
    pub fn exec_with(
        &self,
        subject: &[u32],
        from: usize,
        eflags: i32,
        limits: &ExecLimits<'_>,
    ) -> ExecOutcome {
        self.exec_metered(subject, from, eflags, limits).0
    }

    /// [`Self::exec_with`], with the work the search spent in the engine's
    /// elementary steps — all of `limits.fuel` when the budget ran out. What
    /// a caller that charges the engine's work to a budget of its own charges
    /// (`docs/design/compiler/value-evaluation.md` § *Units and charges*:
    /// one unit per `MATCH_FUEL` unit spent).
    #[must_use]
    pub fn exec_metered(
        &self,
        subject: &[u32],
        from: usize,
        eflags: i32,
        limits: &ExecLimits<'_>,
    ) -> (ExecOutcome, u64) {
        let (outcome, work) = self.exec_profiled(subject, from, eflags, limits);
        (outcome, work.total())
    }

    /// Run a bounded search and attribute budget charges to matching phases.
    /// A stopped search reports the fuel charged up to its stop. These charges
    /// describe this engine, including when used by the Tcl VM and simulator.
    #[must_use]
    pub fn exec_profiled(
        &self,
        subject: &[u32],
        from: usize,
        eflags: i32,
        limits: &ExecLimits<'_>,
    ) -> (ExecOutcome, ExecWork) {
        let prefer_shortest = self.info & defs::REG_USHORTEST != 0;
        let mut m = exec::Matcher::new(subject, self.cflags, eflags, prefer_shortest, limits);
        let outcome = if self.has_backref {
            m.search_backref(&self.root, self.nsub, from)
        } else {
            m.search(&self.root, self.scan_program(), self.nsub, from)
        };
        (outcome, m.work(self.has_backref))
    }

    fn scan_program(&self) -> Option<&nfa::Program> {
        self.scan
            .get_or_init(|| nfa::Program::compile(&self.root))
            .as_ref()
    }

    /// The bytes the compiled pattern holds on the heap, estimated from its
    /// tree and the start scan a search keeps: what a cache bounded by retained bytes charges for keeping it.
    #[must_use]
    pub fn retained_bytes(&self) -> usize {
        let scan = if self.has_backref {
            0
        } else {
            self.scan_program().map_or(0, nfa::Program::retained_bytes)
        };
        std::mem::size_of::<Regex>() + node_bytes(&self.root) + scan
    }
}

/// The heap bytes `node`'s subtree holds, beyond `node` itself.
fn node_bytes(node: &Node) -> usize {
    let own = std::mem::size_of::<Node>();
    match node {
        Node::Empty | Node::Anchor(..) | Node::Backref { .. } => 0,
        Node::Set(set) => set.retained_bytes(),
        Node::Look { sub, .. } | Node::Capture { sub, .. } | Node::Repeat { sub, .. } => {
            own + node_bytes(sub)
        }
        Node::Concat(items) | Node::Alt(items) => {
            items.iter().map(|item| own + node_bytes(item)).sum()
        }
    }
}

fn contains_backref(node: &Node) -> bool {
    match node {
        Node::Backref { .. } => true,
        Node::Empty | Node::Set(_) | Node::Anchor(..) => false,
        Node::Look { sub, .. } | Node::Capture { sub, .. } | Node::Repeat { sub, .. } => {
            contains_backref(sub)
        }
        Node::Concat(items) | Node::Alt(items) => items.iter().any(contains_backref),
    }
}

#[cfg(test)]
mod tests {
    use super::{Regex, defs::REG_ADVANCED};

    /// #2973: searches share one start scan, and the scan holds each set once
    /// however often a repeat unrolls it.
    #[test]
    fn searches_reuse_the_start_scan() {
        let Ok(regex) = Regex::compile_str("^[a-z]{1,50}[0-9]$", REG_ADVANCED) else {
            panic!("the pattern compiles");
        };
        let retained = regex.retained_bytes();
        let scan = std::ptr::from_ref(regex.scan_program().expect("a regular pattern"));
        let _ = regex.exec(&[u32::from(b'a'), u32::from(b'1')], 0, 0);
        let after = regex.scan_program().expect("a regular pattern");
        assert!(std::ptr::eq(scan, after));
        assert_eq!(after.sets.len(), 2);
        assert_eq!(regex.retained_bytes(), retained);
    }
}
