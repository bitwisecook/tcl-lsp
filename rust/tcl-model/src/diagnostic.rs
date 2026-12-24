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
//! Diagnostic vocabulary shared by every producer: the one [`Diagnostic`]
//! every surface reports, the [`Producer`] that issued it, the code fixes it
//! offers and how safe each is to apply.

use std::collections::BTreeMap;

use tcl_core_types::{DiagCode, Severity};
use tcl_lexer::Span;

/// How much a [`CodeFix`] changes the behaviour of the program it rewrites.
///
/// A fix's *description* says what it does; this says what it costs.  The
/// distinction matters because "Fix All Safe Issues" applies fixes
/// unattended, in bulk, without the author reading each one: only a fix
/// that is **provably** semantics-preserving for the instance it was built
/// from belongs there.  A whitelist of diagnostic *codes* cannot express
/// that, because the same code can produce an equivalent rewrite in one
/// place and a behaviour-changing one in another.
///
/// The classification is per **fix instance**, not per code.  An emitter
/// that can prove equivalence for some inputs and not others must classify
/// each fix it builds on its own evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum FixSafety {
    /// The rewrite is provably equivalent for this instance: every input
    /// produces the same completion code, result, output, and side effects
    /// before and after.  Whitespace and delimiter repairs, and rewrites
    /// whose operands the emitter has proven inert, live here.
    ///
    /// **This is the only class "Fix All Safe Issues" applies.**
    SemanticsEquivalent,
    /// The rewrite deliberately removes a hazard, and in doing so can change
    /// what the program does.  Bracing an `expr` operand (W100) removes
    /// Tcl's second round of substitution — the point of the fix, and the
    /// reason a program relying on that substitution changes behaviour.
    /// Offered as its own named action with an explanation; never applied
    /// unattended.
    BehaviourHardening,
    /// The rewrite changes only the spelling a human reads — comment
    /// layout, a suppression directive, an alternative documented form with
    /// identical semantics that is nonetheless a matter of taste.  Safe to
    /// apply, but not a *correctness* fix, so bulk application is a style
    /// decision the author makes rather than one the server makes for them.
    StyleOnly,
    /// Equivalence is not established: the fix is a suggestion whose
    /// correctness depends on context the emitter could not check (inferred
    /// types, run-time values, traces, aliases, a rename the analyser cannot
    /// see).  The author must read it.  This is the **default** so a new
    /// emitter that has not thought about safety cannot silently opt its
    /// fixes into unattended bulk application.
    #[default]
    RequiresReview,
}

impl FixSafety {
    /// Whether a fix in this class may be applied unattended, in bulk, by
    /// "Fix All Safe Issues".
    ///
    /// The single place that decision is encoded — the server asks the fix,
    /// rather than keeping a second list of diagnostic codes that drifts
    /// from what the emitters actually prove.
    #[must_use]
    pub const fn is_bulk_applicable(self) -> bool {
        matches!(self, Self::SemanticsEquivalent)
    }

    /// A short label for the class, for diagnostics, tooling, and the
    /// `applied` list the fix-all command reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SemanticsEquivalent => "semantics-equivalent",
            Self::BehaviourHardening => "behaviour-hardening",
            Self::StyleOnly => "style-only",
            Self::RequiresReview => "requires-review",
        }
    }
}

/// A suggested code-action fix — maps to an LSP `TextEdit`.
///
/// `span` is the **fix range** the edit applies to, *independent* of the
/// diagnostic's own span: an insertion is a zero-width span anchored at the
/// insertion point (e.g. the end of a `drop`), a replacement covers the text it
/// rewrites.  This is the lower-level twin of the analyser's `CodeFix`, which
/// re-exports this type (see `analyser::types`); it lives here because the
/// iRules-flow / compiler-checks layer is below the analyser.
///
/// `safety` records how much the rewrite changes behaviour — see
/// [`FixSafety`].  Prefer the classified constructors
/// ([`CodeFix::equivalent`], [`CodeFix::hardening`], [`CodeFix::style`],
/// [`CodeFix::review`]) over a struct literal: they make the classification
/// an explicit decision at every emit site.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CodeFix {
    /// Source span the `new_text` replaces (zero-width for an insertion).
    pub span: Span,
    /// Replacement / inserted text.
    pub new_text: String,
    /// Human-readable description (`"Add 'event disable all' + 'return'"`).
    pub description: String,
    /// How much this rewrite changes the program's behaviour.
    pub safety: FixSafety,
}

impl CodeFix {
    /// A fix the emitter has proven equivalent for this instance — the only
    /// class "Fix All Safe Issues" applies.  See
    /// [`FixSafety::SemanticsEquivalent`].
    #[must_use]
    pub fn equivalent(
        span: Span,
        new_text: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self::classified(span, new_text, description, FixSafety::SemanticsEquivalent)
    }

    /// A fix that removes a hazard and may change behaviour in doing so.
    /// See [`FixSafety::BehaviourHardening`].
    #[must_use]
    pub fn hardening(
        span: Span,
        new_text: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self::classified(span, new_text, description, FixSafety::BehaviourHardening)
    }

    /// A fix that changes only the spelling a human reads.  See
    /// [`FixSafety::StyleOnly`].
    #[must_use]
    pub fn style(span: Span, new_text: impl Into<String>, description: impl Into<String>) -> Self {
        Self::classified(span, new_text, description, FixSafety::StyleOnly)
    }

    /// A suggestion whose correctness the emitter could not establish.  See
    /// [`FixSafety::RequiresReview`].
    #[must_use]
    pub fn review(span: Span, new_text: impl Into<String>, description: impl Into<String>) -> Self {
        Self::classified(span, new_text, description, FixSafety::RequiresReview)
    }

    /// Shared constructor behind the four classified builders.
    #[must_use]
    pub fn classified(
        span: Span,
        new_text: impl Into<String>,
        description: impl Into<String>,
        safety: FixSafety,
    ) -> Self {
        Self {
            span,
            new_text: new_text.into(),
            description: description.into(),
            safety,
        }
    }
}

/// The compiler-check family a diagnostic came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// Sparse conditional constant propagation (constant branches).
    Sccp,
    /// Global value numbering (redundant and loop-invariant computations).
    Gvn,
    /// Value representation changes (shimmer, thunking, shared copies, byte arrays).
    Shimmer,
    /// Taint flow, path concatenation and destructive file operations.
    Taint,
    /// iRules connection-flow and naming checks.
    Irules,
}

impl Category {
    /// The family's short name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sccp => "sccp",
            Self::Gvn => "gvn",
            Self::Shimmer => "shimmer",
            Self::Taint => "taint",
            Self::Irules => "irules",
        }
    }
}

/// Which producer issued a diagnostic: for a report's explanation and the
/// policy's overlap table, never for ranking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Producer {
    /// The semantic analyser.
    Analyser,
    /// The compiler-checks pipeline, by check family.
    CompilerCheck(Category),
    /// The optimiser's rewrites.
    Optimiser,
    /// The source-text style pass.
    SourceStyle,
    /// The byte-integrity pass.
    SourceDecode,
    /// The `SslicTcl` loader's projection.
    SslicTcl,
    /// The F5 Distributed Cloud translatability walk.
    Xc,
    /// The BIG-IP configuration and iApp model validators.
    BigipModel,
}

impl Producer {
    /// The compiler-check family, for a compiler check.
    #[must_use]
    pub const fn category(self) -> Option<Category> {
        match self {
            Self::CompilerCheck(category) => Some(category),
            _ => None,
        }
    }

    /// The spelling a policy reason renders (`overlap:<producer>`). Every
    /// compiler-check family renders as one producer.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Analyser => "analyser",
            Self::CompilerCheck(_) => "compiler-check",
            Self::Optimiser => "optimiser",
            Self::SourceStyle => "source-style",
            Self::SourceDecode => "source-decode",
            Self::SslicTcl => "sslictcl",
            Self::Xc => "xc",
            Self::BigipModel => "bigip-model",
        }
    }
}

/// One diagnostic, as every surface reports it.
///
/// A producer's own evidence (the analyser's semantic subject, a compiler
/// check's typed payload) stays with the producer beside this record.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    /// The code, as the one catalogue spells it.
    pub code: DiagCode,
    /// Source span the diagnostic anchors to.
    pub span: Span,
    /// The producer's default severity; policy may relabel what a surface shows.
    pub severity: Severity,
    /// One-line user-facing message.
    pub message: String,
    /// Suggested edits, each at its own span (zero or more).
    pub fixes: Vec<CodeFix>,
    /// Which producer issued it.
    pub producer: Producer,
    /// The published record the finding comes from, when it has one.
    pub reference: Option<Box<DiagnosticReference>>,
}

/// A published record behind a finding, such as a vendor's security advisory.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DiagnosticReference {
    /// Where a reader finds the record.
    pub url: String,
    /// What the record says about this finding, by stable field name.
    pub details: BTreeMap<&'static str, String>,
}

impl Diagnostic {
    /// A diagnostic with no suggested fix.
    #[must_use]
    pub fn new(
        producer: Producer,
        code: DiagCode,
        span: Span,
        message: impl Into<String>,
        severity: Severity,
    ) -> Self {
        Self {
            code,
            span,
            severity,
            message: message.into(),
            fixes: Vec::new(),
            producer,
            reference: None,
        }
    }

    /// Attach the diagnostic's suggested edits.
    #[must_use]
    pub fn with_fixes(mut self, fixes: Vec<CodeFix>) -> Self {
        self.fixes = fixes;
        self
    }

    /// Attach the published record the finding comes from.
    #[must_use]
    pub fn with_reference(mut self, reference: DiagnosticReference) -> Self {
        self.reference = Some(Box::new(reference));
        self
    }
}

/// A compiler finding's library-owned data. The library validates the typed
/// payload when decoding it. Generic consumers can validate the code.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LibraryCheckPayload {
    /// Library identity.
    pub library: &'static str,
    /// The diagnostic code associated with the payload family.
    pub code: DiagCode,
    /// The library's serialised payload.
    pub data: serde_json::Value,
}
