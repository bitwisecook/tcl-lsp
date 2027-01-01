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

//! Result and record types for the analyser.
//!
//! These are the subset of the semantic model that the analyser
//! actually populates. Each handler fills in the variant fields of
//! the records it owns as it walks.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use tcl_lexer::{Span, Token};

use crate::signature_scan::types::{
    ParamDef, SignatureCommandAlias, SignatureCommandInvocation, SignatureNamespaceExport,
    SignatureNamespaceForget, SignatureNamespaceImport, SignaturePackagePrefer,
    SignaturePackageRequire, SignatureSource,
};

pub use tcl_core_types::DiagCode;
/// Severity of a diagnostic — the shared [`tcl_core_types::Severity`] so the
/// analyser, compiler-checks, and LSP/CLI layers speak one type.
pub use tcl_core_types::Severity;

/// Lexical scope kind — the scope kinds the analyser ever creates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeKind {
    /// The top-level ``::`` global scope.
    Global,
    /// A ``namespace eval`` scope.
    Namespace,
    /// A ``proc`` body scope.
    Proc,
    /// An ``uplevel #0 { … }`` body scope.  The script runs in the
    /// global frame, so this scope's locals belong to a global-rooted
    /// frame rather than the enclosing proc — completion / definition
    /// see globals + this scope's locals, not the proc's locals.
    Uplevel,
    /// A `TclOO` `method` / `constructor` / `destructor` body scope.
    /// Like [`Self::Proc`] but the body runs as an object method: its
    /// formal parameters and the class's instance ``variable``s are
    /// pre-bound, and ``$self`` / ``my`` self-dispatch is recognised.
    Method,
    /// A script passed to a procedure that runs it in its own frame
    /// (`proc t {s} {eval $s}`).  Named for that procedure: commands resolve
    /// in the procedure's namespace, and a variable the script does not set
    /// is one of the procedure's, not one of the enclosing scope.
    ProcScript,
}

impl ScopeKind {
    /// Stable lower-case wire form (`"global"`, `"namespace"`,
    /// `"proc"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Namespace => "namespace",
            Self::Proc => "proc",
            Self::Uplevel => "uplevel",
            Self::Method => "method",
            Self::ProcScript => "proc-script",
        }
    }
}

/// A suggested fix for a [`Diagnostic`] — maps to an LSP `TextEdit`.
///
/// Re-exported from [`crate::irules_checks`] (the canonical, lower-level
/// definition shared with the iRules-flow / compiler-checks layer) so the
/// analyser and those passes speak one `CodeFix` type.  Populated by
/// emitters that know exactly *what* the user should change (E101
/// inserts a missing ``{``, E103
/// inserts a missing ``}``, W123 may suggest a similarly-named command, etc.).
/// Each fix carries a [`FixSafety`] classification recording how much the
/// rewrite changes behaviour; "Fix All Safe Issues" applies only the
/// provably equivalent ones.
pub use crate::irules_checks::{CodeFix, FixSafety};

/// Diagnostic emitted by the analyser.
///
/// Carries a stable ``code`` (e.g. ``"W210"``), the source
/// [`Span`] the diagnostic anchors to, a one-line ``message``, a
/// [`Severity`], and optional [`CodeFix`] suggestions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Stable W-/IRULE-coded identifier.
    pub code: DiagCode,
    /// Source span the diagnostic anchors to.
    pub span: Span,
    /// One-line user-facing message.
    pub message: String,
    /// Severity classifier.
    pub severity: Severity,
    /// Suggested fixes (zero or more).  Empty when no
    /// emitter-supplied fix is available.
    pub fixes: Vec<CodeFix>,
    /// Vendor metadata when the finding refers to a published F5 advisory.
    pub irules_advisory: Option<Box<IrulesAdvisoryFinding>>,
    /// The parsed name the finding is about. Consumers read this, never
    /// [`Self::message`], which is presentation.
    pub subject: Option<DiagnosticSubject>,
}

/// The source name a diagnostic is about, as the producer parsed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticSubject {
    /// A command head no binding resolves (W123).
    UnresolvedCommand(Box<str>),
    /// An `expr` math function no binding resolves (W123).
    UnresolvedMathFunction(Box<str>),
    /// The procedures of the document that may have returned the object
    /// (W308, E002, E003). Another file of the program can define one again.
    ProcedureResult(Box<[Box<str>]>),
    /// The command of the call's namespace that would take the place of the
    /// registry's (E002, E003, W001, W127). Another file of the program can define it.
    NamespaceCommand(Box<str>),
}

impl DiagnosticSubject {
    /// The name exactly as written at the diagnostic's span, or that of the
    /// first procedure.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::UnresolvedCommand(name)
            | Self::UnresolvedMathFunction(name)
            | Self::NamespaceCommand(name) => name,
            Self::ProcedureResult(names) => names.first().map_or("", |name| name),
        }
    }
}

/// The advisory and the evidence available for the configured appliance build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrulesAdvisoryFinding {
    /// The registry's vendor advisory record.
    pub advisory: &'static tcl_registry::irules_advisories::IrulesAdvisory,
    /// Applicability of the advisory to the configured release.
    pub applicability: tcl_registry::irules_advisories::Applicability,
    /// The configured version string, if one was supplied.
    pub target_version: Option<String>,
}

impl Diagnostic {
    /// Construct a diagnostic without a suggested fix.
    ///
    /// Emitters that can offer a source edit add it with
    /// [`Self::with_fix`] or [`Self::with_fixes`]. Keeping the empty list
    /// here makes the common, fix-less case explicit without repeating the
    /// representation detail at every emission site.
    #[must_use]
    pub fn new(code: DiagCode, span: Span, message: impl Into<String>, severity: Severity) -> Self {
        Self {
            code,
            span,
            message: message.into(),
            severity,
            fixes: Vec::new(),
            irules_advisory: None,
            subject: None,
        }
    }

    /// Attach the parsed name the finding is about.
    #[must_use]
    pub fn with_subject(mut self, subject: DiagnosticSubject) -> Self {
        self.subject = Some(subject);
        self
    }

    /// Attach one suggested edit.
    #[must_use]
    pub fn with_fix(mut self, fix: CodeFix) -> Self {
        self.fixes.push(fix);
        self
    }

    /// Attach the complete set of suggested edits computed by an emitter.
    #[must_use]
    pub fn with_fixes(mut self, fixes: Vec<CodeFix>) -> Self {
        self.fixes = fixes;
        self
    }
}

/// One `namespace ensemble create|configure` that decided which subcommands
/// an ensemble has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnsembleRecord {
    /// The ensemble's resolved, qualified command name.
    pub ensemble: String,
    /// Offset of the `create` or `configure` word.
    pub at: u32,
    /// Where the subcommands come from.
    pub table: EnsembleTable,
}

/// Where an ensemble's subcommands come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnsembleTable {
    /// Neither `-map` nor `-subcommands`: the commands this namespace exports
    /// when the ensemble is called.
    Exports(String),
    /// The literal entries of `-map` or `-subcommands`, empty when the value
    /// is computed.
    Explicit(Vec<(String, EnsembleSubcommandTarget)>),
}

/// One statically recorded `namespace ensemble` subcommand: the command it
/// dispatches to, plus **how** the ensemble bound the two together.
///
/// The value half of
/// [`AnalysisResult::ensemble_subcommand_targets`]'s inner map. Navigation
/// (`definition` / `hover` / `references`) only wants [`Self::target`]; a
/// source-rewriting consumer (rename) has to read [`Self::provenance`] as
/// well, because the subcommand word is the target's own tail under
/// `-subcommands` and an arbitrary key under `-map`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EnsembleSubcommandTarget {
    /// The resolved, qualified command name the subcommand dispatches to
    /// (`::app::widget::Show`). For a `-map` target that is a command
    /// *prefix* (`-map {go {string length}}`) this is the prefix's head —
    /// the command actually invoked.
    pub target: String,
    /// Which option declared the mapping.
    pub provenance: crate::signature_scan::types::EnsembleSubcommandProvenance,
    /// The `-map` target has words after the command, which come before those
    /// of the call.
    pub baked: bool,
}

/// One same-file user-call arity candidate, buffered during the command
/// walk for post-walk resolution against same-file procs / `TclOO`
/// forwards / `interp alias` / static `rename` targets — the set the
/// registry-only [`super::diagnostics::validity`] arity check can't see
/// (see `Analyser::resolve_indirect_call_target`).  Distinct from
/// [`super::state::Analyser::pending_arity`] (the registry-command
/// candidate queue): this one is queued for *every* call, independent of
/// whether `cmd_name` also resolves to a registry signature, since a
/// user proc/alias/rename can shadow a builtin name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingUserCallArity {
    /// Command name as written at the call site — also the diagnostic's
    /// display name (a same-file call has no subcommand-style split).
    pub cmd_name: String,
    /// Call-site resolution namespace
    /// (`Analyser::command_resolution_namespace`).
    pub ns: String,
    /// `false` inside a proc/method body (definitions there are visible
    /// regardless of textual order, since bodies only run after the
    /// whole file has loaded); `true` at top level (order-gated —
    /// mirrors `pending_arity`'s identical field).
    pub enforce_order: bool,
    /// Offset of the command-name token, for the top-level order gate.
    pub call_off: u32,
    /// Full diagnostic span (command head through the last argument).
    pub full_span: Span,
    /// Lower-bound positional argument count (exact when
    /// `positional_any_expand` is `false`).
    pub nargs_min: usize,
    /// Whether any positional word is `{*}`-expanded — when true,
    /// `nargs_min` is a lower bound only, so E002 ("too few") can never
    /// fire (expansion may still supply the missing arguments at run
    /// time), but E003 ("too many") can still fire when even that lower
    /// bound already exceeds the max; matches the identical convention
    /// in the registry-command arity check.
    pub positional_any_expand: bool,
    /// Widened source span of each argument word (closer included), so the
    /// flush — which only then knows the resolved arity's `max` — can
    /// anchor E003 on the surplus run and target the removal fix.  Empty
    /// when the call has a `{*}` expansion (the surplus run is ambiguous).
    pub arg_spans: Vec<Span>,
    /// Widened end of the command-head word: the removal fix's deletion
    /// start when every positional argument is surplus (`max == 0`).
    pub head_end: u32,
    /// Whether a word may be an option of a renamed or aliased builtin.
    pub may_have_options: bool,
}

/// A queued class-constructor arity candidate, mirroring
/// [`PendingUserCallArity`]'s architecture. It is queued when registry data
/// identifies the first argument as a possible manufacturer method, and is
/// resolved post-walk
/// ([`super::state::Analyser::flush_ctor_arity_diagnostics`]) once
/// `all_classes` — and thus the class hierarchy a constructor may be
/// inherited through — is fully populated.  A candidate that doesn't
/// resolve to a locally-known class, or resolves to one with no explicit
/// constructor anywhere in its MRO (`TclOO`'s default constructor accepts
/// any argument count), is silently dropped at flush time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingCtorArity {
    /// Class name as written at the call site (`Dog`, `::ns::Dog`).
    pub class_name: String,
    /// Call-site resolution namespace
    /// (`Analyser::command_resolution_namespace`).
    pub ns: String,
    /// Same order-gating convention as [`PendingUserCallArity::enforce_order`]
    /// — a top-level `Dog new` must have `Dog`'s definition lexically
    /// precede it; a call inside a proc/method body is not order-gated.
    pub enforce_order: bool,
    /// Manufacturer method as written at the call site. Its reachability and
    /// argument layout are resolved from the class family's registry grammar
    /// after all class facts are available.
    pub manufacturer: String,
    /// Offset of the class-name token, for the top-level order gate.
    pub call_off: u32,
    /// Full diagnostic span (class-name head through the last argument).
    pub full_span: Span,
    /// Lower-bound positional count of the words after the manufacturer
    /// keyword, including any registry-declared structural words before the
    /// constructor payload.
    pub nargs_min: usize,
    /// Whether any positional word is `{*}`-expanded — same convention as
    /// [`PendingUserCallArity::positional_any_expand`].
    pub positional_any_expand: bool,
}

/// A queued `TclOO` `next` / `nextto` call-site arity candidate.
///
/// Unlike [`PendingUserCallArity`] / [`PendingCtorArity`] (queued
/// unconditionally and resolved by *name*), this is queued only when the
/// call site is lexically inside a method body — the callee is never
/// named at the call site at all; it is derived entirely from *where*
/// the call sits (`Analyser::current_method_context`). Resolved post-walk
/// ([`super::state::Analyser::flush_next_arity_diagnostics`]) once
/// `all_classes` is fully populated, via
/// [`super::class_hierarchy::ClassHierarchy::next_provider`]. A candidate
/// whose enclosing method has no further provider along the MRO (`next`
/// past the end of the chain, or a `nextto` target that isn't a locally
/// known class) is silently dropped — see the same abstention convention
/// documented on [`PendingCtorArity`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNextArity {
    /// Qualified name of the class whose method body the call sits in —
    /// always the class that *textually declares* this method, since a
    /// method's `Method` scope is only ever created while walking that
    /// class's own body.
    pub class_qualified: String,
    /// Simple name of the enclosing method (`next`/`nextto` always
    /// re-invoke the *same* method name, never a different one).
    pub method_name: String,
    /// `nextto`'s explicit target class as written at the call site
    /// (`None` for bare `next`, which starts the MRO search one past
    /// `class_qualified`).
    pub target_class: Option<String>,
    /// Call-site resolution namespace, for resolving `target_class`.
    pub ns: String,
    /// Command name as written (`"next"` / `"nextto"`) — the
    /// diagnostic's display name.
    pub display_name: String,
    /// Full diagnostic span (command head through the last argument).
    pub full_span: Span,
    /// Lower-bound positional argument count, *excluding* `nextto`'s own
    /// target-class word.
    pub nargs_min: usize,
    /// Whether any positional word is `{*}`-expanded — same convention as
    /// [`PendingUserCallArity::positional_any_expand`].
    pub positional_any_expand: bool,
}

/// Variable definition record.
///
/// Populated by [`Analyser`](super::Analyser) every time it
/// processes a ``set`` / ``variable`` / ``upvar`` / loop binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarDef {
    /// Variable name (no leading ``$``).
    pub name: String,
    /// Source span of the defining occurrence.
    pub definition_span: Span,
    /// Spans of every read site that resolves to this definition.
    pub references: Vec<Span>,
    /// True when an unused-var warning should still fire even if
    /// the var is exported via a known mechanism (e.g. ``upvar``).
    pub warn_if_unused: bool,
    /// Array element indices observed for this variable (`set arr(name) …`
    /// / `$arr(name)`).  Used by completion to offer `$arr(name)`.
    pub array_indices: std::collections::BTreeSet<String>,
    /// For a local that aliases a namespace/global cell (`global v`,
    /// `variable v`, `namespace upvar ns v local`), the qualified name of that
    /// cell (`::v`, `::ns::v`, …).  Every alias of the same cell — across
    /// procs, and the namespace-level declaration itself — carries the same
    /// target, so Find-References / Rename can unify them into one variable
    /// (the analyser analogue of Tcl's `VAR_LINK`).  `None` for an ordinary
    /// local or a directly-defined variable.
    pub link_target: Option<String>,
    /// Span of the source word that **names** [`Self::link_target`] — the
    /// word a rename of that cell must rewrite.
    ///
    /// For `variable v` and `global ::ns::v` this is the declaration word
    /// itself, so it equals [`Self::definition_span`]: the local alias name
    /// *is* the cell's (tail) name, and renaming the cell renames the local
    /// spelling with it.
    ///
    /// For `namespace upvar ::ns v local` and `upvar #0 ::ns::v local` it is
    /// a **different** word from the declaration: the cell is named by
    /// `otherVar` (`v` / `::ns::v`), while `local` is an independent local
    /// spelling that the cell's name does not determine.  Renaming the cell
    /// must rewrite `otherVar` and leave `local` alone — rewriting `local`
    /// instead re-points the alias at a cell that no longer exists (tclsh
    /// 9.0.4 / 8.6.16 alike: `can't read "total": no such variable`).
    ///
    /// `None` whenever [`Self::link_target`] is `None`.
    pub link_target_span: Option<Span>,
}

impl VarDef {
    /// Record `span` as a read site, ignoring a span already present.
    ///
    /// A byte span is one source location, so the same location can never be
    /// two reads of the same cell: a repeat means two recorders saw the same
    /// word.  That is expected now that the registry `VarRead` role records
    /// name words generically *and* a handful of commands still
    /// record their own read through a dedicated handler (`set`'s one-argument
    /// form).  Deduping at the sink keeps both recorders honest instead of
    /// making one of them conditional on the other.
    pub fn push_reference(&mut self, span: Span) {
        if !self.references.contains(&span) {
            self.references.push(span);
        }
    }
}

/// How a proc parameter is used inside the proc body.
///
/// Drives optimisation, shimmer analysis, taint propagation, and
/// diagnostics — tells downstream passes how a parameter value
/// flows through the proc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProcArgTrait {
    /// Argument is eval'd as a script (``eval`` / ``uplevel`` /
    /// ``subst``).
    Eval,
    /// Argument is used as a loop / control body.
    Body,
    /// Argument names a variable that the proc writes (upvar +
    /// set, or a registry-marked write site).
    VarWrite,
    /// Argument names a variable that the proc reads via
    /// ``upvar`` (read-only alias).
    VarRead,
    /// Argument is evaluated as an expression.
    Expr,
    /// Argument is used as the list in a ``foreach`` / ``lmap``.
    LoopList,
    /// The parameter's **value** is used as a variable *name* in the
    /// proc's **own** (callee-local) scope — e.g. ``set $p 1``,
    /// ``scan $s %d $p``, ``lassign $l $p``, ``regsub … $p``, or a
    /// registry ``VarWrite`` / ``VarRead`` role landing on a bare
    /// ``$param`` substitution.
    ///
    /// Distinct from [`VarWrite`](Self::VarWrite) /
    /// [`VarRead`](Self::VarRead): those imply the param *aliases* a
    /// caller-frame variable via ``upvar`` (so passing a literal name
    /// at the call site consumes the caller's variable).  This trait is
    /// callee-local only — ``f x`` does **not** consume the caller's
    /// ``x``; the callee merely uses the string ``x`` to name one of
    /// its own locals.  It is always emitted alongside `VarRead` (the
    /// param's string value *is* read), so consumers querying
    /// `VarRead` alone for "is the param used at all" still see it;
    /// the refinement only matters for caller-side dead-store /
    /// unused-variable suppression, which must skip a param that is
    /// `DynamicNameLocal` without also being a genuine `VarWrite`.
    DynamicNameLocal,
    /// The parameter's **value** is used as a **command name** — either the
    /// command word of an invocation (``$cmd arg1 arg2``) or a registry / stub
    /// ``CommandPrefix`` callback argument (a command prefix such as
    /// ``tcltest::customMatch``'s matcher, ``selection handle``'s handler, or a
    /// stub ``:command_prefix`` argument).  Passing a literal at the call site
    /// therefore names a command, which a consumer can resolve (call graph) or
    /// highlight as a command.
    Command,
}

impl ProcArgTrait {
    /// Stable lower-case name suitable for serialisation.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ProcArgTrait::Eval => "eval",
            ProcArgTrait::Body => "body",
            ProcArgTrait::VarWrite => "var_write",
            ProcArgTrait::VarRead => "var_read",
            ProcArgTrait::Expr => "expr",
            ProcArgTrait::LoopList => "loop_list",
            ProcArgTrait::DynamicNameLocal => "dynamic_name_local",
            ProcArgTrait::Command => "command",
        }
    }
}

/// Proc definition record.
///
/// Reuses the [`ParamDef`] type the signature scanner uses — same
/// param shape, same parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcDef {
    /// Proc name as written (no namespace qualifiers).
    pub name: String,
    /// Fully-qualified proc name with leading ``::``.
    pub qualified_name: String,
    /// Parameter list in declaration order.
    ///
    /// Empty *and* [`Self::params_computed`] set means "unknown", not
    /// "none" — see that field.
    pub params: Vec<ParamDef>,
    /// The parameter-list word was **computed**, so the proc's formals are
    /// unmodelled.
    ///
    /// `proc p [makeargs] {…}` / `proc q $params {…}` build the formal list at
    /// definition time from a value; which names it declares, and how many,
    /// are run-time facts (tclsh 9.0.4 / 8.6.16: with
    /// `proc makeargs {} {return {a b}}`, `proc p [makeargs] {…}` then
    /// `info args p` → `a b`, and `p 1 2` runs).  Reading the unresolved word
    /// as a one-parameter literal would register a `VarDef` whose *name is the
    /// source text* (`"[makeargs]"`) and make the call-site arity checker
    /// demand exactly one argument.  Nothing is claimed instead: no
    /// per-parameter `VarDef`, and the arity resolvers abstain
    /// (`0..unlimited`).
    pub params_computed: bool,
    /// The formals bind as Jim binds them: a defaulted formal ahead of a
    /// required one may be omitted, and `args` may sit anywhere.
    pub jim_formals: bool,
    /// Source span of the proc-name token.
    pub name_span: Span,
    /// Source span of the proc body (braces excluded).
    pub body_span: Span,
    /// Doc-comment text harvested from the line(s) above the
    /// ``proc`` statement, or empty when none was found.
    pub doc: String,
    /// Inferred parameter usage traits, keyed by parameter
    /// name.  Populated by ``infer_param_traits`` after the
    /// body walk.  Empty when no traits inferred (parameter
    /// unused, or proc body wasn't statically scannable).
    pub param_traits: HashMap<String, std::collections::HashSet<ProcArgTrait>>,
    /// Parameters whose *value* names a variable in the **immediate caller's**
    /// frame — the `upvar 1 $param local` shape, and only that one.
    ///
    /// Strictly narrower than the [`ProcArgTrait::VarWrite`] /
    /// [`ProcArgTrait::VarRead`] entries in [`Self::param_traits`], which say
    /// a parameter's value is used as a variable *name* through an `upvar`
    /// but not which frame the alias lands in.  `upvar 0` aliases the
    /// callee's own frame, `upvar #0` the global one, `upvar 2` the caller's
    /// caller — none of them creates anything in the calling frame, so a
    /// call-site consumer (hover / go-to-definition / find-references on a
    /// caller-frame variable) must intersect the two rather than trust the
    /// trait alone.  Populated by
    /// [`super::param_traits::caller_frame_upvar_params`].
    pub caller_frame_params: std::collections::HashSet<String>,
    /// **Literal** caller-frame names this proc binds in its immediate
    /// caller's frame — spelled in the proc's *own* body (`upvar 1 name
    /// name`), so no call-site argument word carries them.
    /// `name → written-through-alias`: `true` means
    /// a call *creates* the variable in the calling frame, `false` that it
    /// only reads it.  Populated by
    /// [`super::param_traits::caller_frame_literal_targets`]; empty when
    /// the body binds none.
    pub caller_frame_literals: std::collections::HashMap<String, bool>,
}

impl ProcDef {
    /// The proc's declared argument arity — or the **abstaining**
    /// `0..unlimited` when its parameter list was computed
    /// ([`Self::params_computed`]).
    ///
    /// A computed list declares an unknown number of formals with unknown
    /// names, so no call-site count can be wrong: `proc p [makeargs] {…}` with
    /// `makeargs` returning `{a b}` really does take two arguments (tclsh
    /// 9.0.4 / 8.6.16: `p 1 2` → `p got 1 2`), and reading the unresolved word
    /// as one literal parameter made `p 1 2` draw a false
    /// `E003 Too many arguments`.  Every arity consumer asks here rather than
    /// calling [`crate::signature_scan::arity::arity_of`] on `params`
    /// directly, so the abstention cannot be forgotten at one call site.
    #[must_use]
    pub fn arity(&self) -> tcl_registry::Arity {
        if self.params_computed {
            return tcl_registry::Arity::new(0, tcl_registry::Arity::UNLIMITED);
        }
        if self.jim_formals {
            return crate::signature_scan::arity::jim_arity_of(&self.params);
        }
        crate::signature_scan::arity::arity_of(&self.params)
    }
}

/// A lightweight *named definition* introduced by a registry
/// symbol-definer command (a `tcltest::test NAME …` case, …).
///
/// Unlike [`ProcDef`] / [`ClassDef`] these carry no parameter list or member
/// table — just enough to list the name in the document / workspace outline and
/// jump to it.  The analyser records one per call to a command whose registry
/// spec declares a [`tcl_registry::SymbolDef`]; the argument index and category
/// come from that descriptor, so no command name is hardcoded here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinedSymbol {
    /// Definition name as resolved (constant-propagated from the name
    /// argument).  For a test this is the test-case label (`foo-1.1`).
    pub name: String,
    /// Fully-qualified name with leading ``::`` (the enclosing namespace
    /// applied), for workspace-symbol container grouping.
    pub qualified_name: String,
    /// The outline category, straight from the registry descriptor.
    pub kind: tcl_registry::DefinedSymbolKind,
    /// Source span of the name argument's token — the outline selection range.
    pub name_span: Span,
    /// Source span covering the whole call (name token through the last
    /// argument), used as the outline entry's fold range.
    pub full_span: Span,
    /// Short description harvested from the descriptor's detail argument when
    /// it resolves to a constant, else `None`.
    pub detail: Option<String>,
}

/// A word that names a test, a test constraint or a match mode. These names
/// belong to no namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestNameUse {
    /// What the word names.
    pub kind: tcl_registry::DefinedSymbolKind,
    /// The name it stands for.
    pub name: String,
    /// The name as written, or the whole word where the source does not spell
    /// the name there ([`Self::spelled`]).
    pub span: Span,
    /// Whether [`Self::span`] is the name letter by letter, not a `$name` or
    /// an escape that gives it.
    pub spelled: bool,
    /// Whether the word creates the name: `testConstraint NAME value`,
    /// `customMatch MODE command`, `test NAME …`.
    pub defines: bool,
}

/// One call of a test-definition command (`tcltest::test`), in any of its
/// forms, as [`tcl_registry::test_call::TestCallSpec`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    /// The registry name of the command.
    pub command: String,
    /// From the command's name through its last word.
    pub span: Span,
    /// The namespace the test's scripts run in.
    pub namespace: String,
    /// The arguments. Options written in one word are words of their own here.
    pub words: Vec<TestWord>,
    /// What the arguments mean; `None` when that depends on a computed word.
    pub call: Option<tcl_registry::test_call::TestCall>,
    /// The names in the constraints, each where it is written; for a value
    /// that comes from a variable, the word that reads it.
    pub constraints: Vec<(String, Span)>,
    /// How the constraints combine; `None` without known constraints.
    pub constraint_form: Option<tcl_registry::test_call::ConstraintForm>,
}

/// An argument of a [`TestCase`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestWord {
    /// The word as written, with its quoting.
    pub span: Span,
    /// The value, when it is constant. Not kept for the scripts.
    pub value: Option<String>,
}

impl TestCase {
    /// The word that gives `part`.
    #[must_use]
    pub fn part(&self, part: tcl_registry::test_call::TestPart) -> Option<&TestWord> {
        self.words.get(self.call?.part(part)?)
    }

    /// The word that names the test.
    #[must_use]
    pub fn name(&self) -> Option<&TestWord> {
        self.words.get(self.call?.name)
    }

    /// The word that describes the test.
    #[must_use]
    pub fn description(&self) -> Option<&TestWord> {
        self.words.get(self.call?.description)
    }
}

/// Method definition inside a `TclOO` class.
///
/// Populated by the class-body walker; the shape is shared so the
/// class-hierarchy / MRO algorithms have a stable target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodDef {
    /// Method name as written.
    pub name: String,
    /// Parameters parsed from the method's parameter list.
    /// Empty for ``destructor`` (no parameter slot in the syntax).
    ///
    /// Empty *and* [`Self::params_computed`] set means "unknown", not
    /// "none" — see that field.
    pub params: Vec<ParamDef>,
    /// The method's formals are unmodelled: either the parameter-list word
    /// was itself computed, or — the case this field was added for
    /// — the *method* itself was installed by a literal
    /// loop (`foreach m {alpha beta gamma} { method $m {args} {…} }`)
    /// whose per-iteration name this walk can read off the loop's own
    /// literal list, but whose per-iteration signature it deliberately
    /// does not attempt to re-derive (a reflective installer's parameter
    /// list can itself be computed per iteration — `method $m {*}[classDef
    /// $m]` — so treating one iteration's literal `{args}` as
    /// representative of every other would be a fabrication for the
    /// general shape this exists to cover, even on the rare iteration
    /// where it happens to be right).
    ///
    /// Mirrors [`crate::analyser::ProcDef::params_computed`] exactly: every
    /// arity-shaped consumer must ask [`Self::arity`] rather than compute
    /// one from [`Self::params`] directly, so the abstention cannot be
    /// forgotten at one call site.
    pub params_computed: bool,
    /// Source span of the name token.
    pub name_span: Span,
    /// Source span of the method body (braces excluded).
    pub body_span: Span,
    /// Method kind: the spelling of the [`crate::ir::MethodKind`] its row
    /// lands in (``"method"`` / ``"classmethod"`` / ``"constructor"`` /
    /// ``"destructor"``), or ``"forward"``.
    pub kind: String,
    /// `true` only for a `classmethod`-kind entry declared via `TclOO`'s
    /// `self` wrapper (`self method NAME …`) directly on this class.
    /// Unlike `ooutil`'s `classmethod` keyword —
    /// confirmed against tclsh 9.0.4/8.6 to propagate to a subclass's own
    /// bound command via its `Delegate`-mixin machinery, which walks
    /// `info class superclass` — a plain `self method` is visible ONLY on
    /// the exact class that declared it: `oo::class create Gadget {
    /// superclass Widget }` does NOT gain `Widget`'s `self method make`
    /// (real tclsh: `unknown method "make"`). The class-command MRO walk
    /// in `tcl-lsp-core`'s `method_dispatch_definition` accepts a
    /// `class_methods` entry from an ancestor provider only when this is
    /// `false`; a provider matching the receiver class itself is always
    /// accepted regardless.
    pub is_self_method: bool,
    /// Visibility: ``"public"`` / ``"private"`` /
    /// ``"unexported"``.
    pub visibility: String,
    /// Doc-comment text harvested from preceding lines.
    pub doc: String,
    /// For a ``"forward"`` method (``forward NAME TARGET ?ARG…?``), the
    /// forwarded ``(target command, prepended args)`` — `TclOO`'s
    /// version of `interp alias` partial application (confirmed against
    /// tclsh 9.0.4: a forwarded method call binds the prepended args
    /// first, then the caller's own arguments, against `TARGET`'s own
    /// arity). `None` for every other kind, and for a `forward` whose
    /// target couldn't be parsed.
    pub forward_target: Option<(String, Vec<String>)>,
}

impl MethodDef {
    /// The method's declared argument arity — or the **abstaining**
    /// `0..unlimited` when its parameter list is unmodelled
    /// ([`Self::params_computed`]).
    ///
    /// Exactly [`ProcDef::arity`]'s contract, extended to `MethodDef`: every
    /// arity consumer (`$obj method` call-site checking, `next`/`nextto`
    /// dispatch) asks here rather than calling
    /// [`crate::signature_scan::arity::arity_of`] on [`Self::params`]
    /// directly, so a member whose name is all this walk could honestly
    /// record never has its absent parameter list mistaken for a
    /// zero-argument one.
    #[must_use]
    pub fn arity(&self) -> tcl_registry::Arity {
        if self.params_computed {
            return tcl_registry::Arity::new(0, tcl_registry::Arity::UNLIMITED);
        }
        crate::signature_scan::arity::arity_of(&self.params)
    }

    /// Whether this nameless member — a constructor or destructor, recorded
    /// under the synthetic `<keyword>` name its member keyword gives it — was
    /// declared by the keyword `word`.
    ///
    /// A provider meeting the keyword itself (the cursor on `constructor` in a
    /// class body) asks the member it declared, and reads what that member is
    /// off [`Self::kind`], rather than comparing the word with a spelling: a
    /// definer whose constructor member is spelt otherwise resolves the same
    /// way.
    #[must_use]
    pub fn is_declared_by_keyword(&self, word: &str) -> bool {
        self.name
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'))
            == Some(word)
    }
}

/// Stable composite key naming a class's instance method or class method:
/// `{class}::method::{name}` / `{class}::classmethod::{name}`.  The single
/// canonical form for re-identifying the *same* member across a round-trip —
/// the incremental item-tree diff ([`crate::analyser::item_tree`]) and any
/// LSP-facing consumer that hands a member identity to the client and gets
/// it back later (the code-lens `codeLens/resolve` handshake) — so the two
/// never drift onto different naming schemes for the same member.  A class
/// or proc's own qualified name (`::Bar`, `::helper`) never contains
/// `::method::`/`::classmethod::`, so this key cannot collide with theirs.
#[must_use]
pub fn class_member_key(class_qualified: &str, name: &str, is_classmethod: bool) -> String {
    if is_classmethod {
        format!("{class_qualified}::classmethod::{name}")
    } else {
        format!("{class_qualified}::method::{name}")
    }
}

/// Stable composite key naming a class's `property`: `{class}::property::{name}`.
/// Properties are a third, independent member table — never a `method` or
/// `classmethod` — so this never collides with [`class_member_key`]'s output;
/// same round-trip rationale (item-tree diff, code-lens `codeLens/resolve`).
#[must_use]
pub fn class_property_key(class_qualified: &str, name: &str) -> String {
    format!("{class_qualified}::property::{name}")
}

/// Stable composite key naming a class's own effective `constructor`:
/// `{class}::constructor`.  Unlike a method or property there is exactly one
/// dispatch-reachable constructor per class (`oo::configurable` allows
/// several to be *declared*, but only the last is ever effective — see
/// [`crate::analyser::class_hierarchy::ClassHierarchy::constructor_provider`]),
/// so this carries no `{name}` suffix; same round-trip rationale as
/// [`class_member_key`] / [`class_property_key`].
#[must_use]
pub fn class_constructor_key(class_qualified: &str) -> String {
    format!("{class_qualified}::constructor")
}

/// The `destructor` counterpart of [`class_constructor_key`]:
/// `{class}::destructor`.
#[must_use]
pub fn class_destructor_key(class_qualified: &str) -> String {
    format!("{class_qualified}::destructor")
}

/// Stable composite key naming a per-object method added by `oo::objdefine`:
/// `{receiver}::objdefine-method::{name}` — the receiver key is the one
/// [`AnalysisResult::object_methods`] files the declaration under.  Its own
/// third shape, so it never collides with [`class_member_key`]'s output; the
/// code lens round-trips it through `codeLens/resolve`.
#[must_use]
pub fn object_method_key(receiver: &str, name: &str) -> String {
    format!("{receiver}::objdefine-method::{name}")
}

/// One per-object method added by an `oo::objdefine`: the method declaration
/// plus the **objdefine site's**
/// receiver offset, the anchor a consumer resolves to a variable
/// binding so same-named receivers in different scopes never collide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectMethodDef {
    /// The declared method (name, spans, kind, visibility).
    pub def: MethodDef,
    /// Byte offset of the `oo::objdefine` receiver word — inside the
    /// scope whose binding of the receiver variable this record
    /// belongs to.
    pub objdefine_offset: u32,
}

/// Effective **per-object member state** for one receiver binding — the
/// durable home for `oo::objdefine` effects, folded in source
/// order across every block on the same binding (the same binding identity
/// [`ObjectMethodDef::objdefine_offset`] anchors: the innermost proc / method
/// body declaring the receiver variable, or the top level).
///
/// [`AnalysisResult::object_methods`] stays the per-block *declaration*
/// record (navigation to each declared member, reassignment abstention);
/// this is the *folded* record — what the object's own table and visibility
/// look like after the last walked block — which is what dispatch-order
/// consumers (definition, completion) and the `oo::objdefine` W315 need.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectMemberState {
    /// The object's own member table after every walked block: declared
    /// methods, minus retractions, with renames applied — each entry
    /// carrying its effective visibility.
    pub methods: HashMap<String, MethodDef>,
    /// Names this binding's blocks explicitly `export` — including names the
    /// object's *class* provides, which is exactly the flip that had nowhere
    /// to live.  Kept mutually exclusive with
    /// [`Self::unexports`], last writer wins, the same contract as the
    /// class-side pairs.
    pub exports: std::collections::HashSet<String>,
    /// Names explicitly `unexport`ed — see [`Self::exports`].
    pub unexports: std::collections::HashSet<String>,
    /// Byte offset of the binding's first `oo::objdefine` receiver word —
    /// the anchor a consumer resolves to a variable binding, exactly as
    /// [`ObjectMethodDef::objdefine_offset`] is resolved.
    pub anchor_offset: u32,
    /// Byte offset of the receiver word of **every** `oo::objdefine` call
    /// folded into this binding, in walk order — including blocks that
    /// declare nothing (`oo::objdefine solo deletemethod m`,
    /// `… filter m`).  Consumers locate each call from it to find the
    /// definition words (`filter`, `deletemethod`, `renamemethod`,
    /// `forward … my m`) that name a per-object method.
    pub block_offsets: Vec<u32>,
    /// True when any contributing block ran under a conditional: the
    /// cross-block table is then not order-provable, and the per-object
    /// W315 abstains rather than judge retractions against it.
    pub conditional: bool,
    /// Whether a block gave the object members this record cannot name: a
    /// computed name or body, or a mixin.
    pub members_unread: bool,
    /// The classes that the blocks mixed into the object, as written.
    pub mixins: Vec<String>,
    /// Whether [`Self::members_unread`] has another reason than
    /// [`Self::mixins`]: a computed name or body, or a filter.
    pub members_computed: bool,
}

/// `TclOO` property definition.
///
/// Recorded by the OO body walker for ``property`` subcommands
/// inside an ``oo::class create`` / ``oo::define`` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyDef {
    /// Property name as written.
    pub name: String,
    /// Source span of the property-name token.
    pub name_span: Span,
    /// Property kind: ``"readable"`` / ``"writable"`` /
    /// ``"readwrite"``.  Defaults to ``"readwrite"`` when ``-kind``
    /// is omitted.
    pub kind: String,
    /// True when ``-get BODY`` was supplied.
    pub has_getter: bool,
    /// True when ``-set BODY`` was supplied.
    pub has_setter: bool,
    /// The braced ``-get`` and ``-set`` bodies, which run as methods.
    pub accessor_bodies: Vec<Span>,
}

/// Which of a class's two method tables a definition-body member word acts on.
///
/// `TclOO` keeps the members a class gives its *instances* ([`ClassDef::methods`])
/// and the members defined on the class *object* itself
/// ([`ClassDef::class_methods`], what `self …` targets) in separate tables, and
/// every member word is scoped to exactly one of them: an unwrapped
/// `deletemethod` / `unexport` in a class body acts on the instance side, the
/// same word under `self` acts on the class-object side, and neither reaches
/// across.  Naming the side explicitly is what stops a class-side `unexport m`
/// from also un-exporting an identically-named instance method,
/// and what lets a cross-document retraction record which table it removes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberSide {
    /// [`ClassDef::methods`] — what instances of the class dispatch.
    Instance,
    /// [`ClassDef::class_methods`] — what the class object itself dispatches
    /// (`self method …`, `self { … }`).
    ClassObject,
}

impl MemberSide {
    /// The [`ClassDef`] method table this side names.
    #[must_use]
    pub fn table(self, class_def: &mut ClassDef) -> &mut HashMap<String, MethodDef> {
        match self {
            Self::Instance => &mut class_def.methods,
            Self::ClassObject => &mut class_def.class_methods,
        }
    }

    /// This side's `(exports, unexports)` visibility sets — the pair
    /// `export` / `unexport` writes when scoped to this side.
    ///
    /// The sided counterpart of [`Self::table`], and the reason
    /// `apply_visibility_member` has no `if side == Instance` branch: both
    /// sides take the identical last-writer-exclusive update, they just land in
    /// a different pair.  [`ClassDef::exports`] / [`ClassDef::unexports`] are
    /// the **instance**-side pair by contract and
    /// [`ClassDef::class_exports`] / [`ClassDef::class_unexports`] the
    /// class-object-side one.
    #[must_use]
    pub fn visibility_sets(
        self,
        class_def: &mut ClassDef,
    ) -> (&mut HashSet<String>, &mut HashSet<String>) {
        match self {
            Self::Instance => (&mut class_def.exports, &mut class_def.unexports),
            Self::ClassObject => (&mut class_def.class_exports, &mut class_def.class_unexports),
        }
    }

    /// This side's declared method-filter list — what `filter` (instance) and
    /// `self filter` (class object) each assign.
    ///
    /// The two are genuinely separate slots in `TclOO`, not one list read
    /// twice, and they intercept different dispatches (see
    /// [`ClassDef::filters`] / [`ClassDef::class_filters`] for the oracle).
    #[must_use]
    pub fn filter_list(self, class_def: &mut ClassDef) -> &mut Vec<String> {
        match self {
            Self::Instance => &mut class_def.filters,
            Self::ClassObject => &mut class_def.class_filters,
        }
    }
}

/// A reason one `TclOO` definition body **cannot run at all** — real Tcl
/// aborts the whole `oo::class create` / `oo::define` and creates no class.
///
/// Recorded by the member walker where the retracting word is applied (the one
/// site that knows the side's table state at that point in the body) and
/// drained by the class handlers, which turn each into a `W315`.  Every arm is
/// oracle-pinned byte-identical on tclsh 9.0.4 and 8.6.14, and each carries the
/// interpreter's own error text so the diagnostic reads as the failure the user
/// will actually hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefinitionAbortKind {
    /// A retracting word (`deletemethod m`, `renamemethod m x`) named a member
    /// that does not exist **on the side the word is scoped to** — either never
    /// declared, or declared only on the other side.
    ///
    /// ```tcl
    /// oo::class create ::E1 { deletemethod ghost ; method ghost {} {} }
    /// ;# -> method ghost does not exist        (and ::E1 is never created)
    /// oo::class create ::E2 { self { method cm {} {} } ; deletemethod cm }
    /// ;# -> method cm does not exist
    /// ```
    MissingMember,
    /// `renamemethod a b` where `b` is already a member of the same side.
    ///
    /// ```tcl
    /// oo::class create ::E3 { method a {} {} ; method b {} {} ; renamemethod a b }
    /// ;# -> method called b already exists
    /// ```
    ///
    /// Side-scoped like everything else: `method a` + `self method b` +
    /// `renamemethod a b` is legal and leaves the instance side with `b`.
    DestinationExists,
    /// `renamemethod a a` — the source and destination are the same name.
    ///
    /// ```tcl
    /// oo::class create ::A4 { method a {} {} ; renamemethod a a }
    /// ;# -> cannot rename method to itself
    /// ```
    RenameToItself,
    /// A word that the definition command refuses whatever the class holds.
    /// [`DefinitionAbort::member`] is Tcl's message.
    ///
    /// ```tcl
    /// oo::class create ::V { variable a::b }
    /// ;# -> invalid declared variable name "a::b": must not contain namespace separators
    /// oo::configurable create ::P { property x -kind foo }
    /// ;# -> bad kind "foo": must be readable, readwrite, or writable
    /// ```
    RefusedWord,
    /// A slot call that starts with an operation the slot does not have.
    /// [`DefinitionAbort::member`] is Tcl's message.
    ///
    /// ```tcl
    /// oo::class create ::S { mixin -bogus ::A }
    /// ;# -> unknown method "-bogus": must be -append, -clear or -set
    /// ```
    UnknownSlotOperation,
}

impl DefinitionAbortKind {
    /// Whether the word is refused whatever the class or object holds.
    #[must_use]
    pub const fn is_refused_word(self) -> bool {
        matches!(self, Self::RefusedWord | Self::UnknownSlotOperation)
    }
}

/// One member a record **retracts without declaring** — the cross-document
/// tombstone described on
/// [`ClassDef::retracted_members`](crate::analyser::ClassDef::retracted_members).
///
/// Carries a *destination*: a `renamemethod old new` in a
/// cross-file `oo::define` stub does not merely delete `old`, it moves the
/// member to `new`, and the stub has no [`MethodDef`] of its own to move — the
/// member's params / body / visibility live in the defining file's record.
/// Recording the arrival name here is what lets the workspace join re-key that
/// other record's member, so `new` appears instead of the member vanishing.
///
/// `arrival` is `None` for a plain `deletemethod`, and also for a
/// `renamemethod old $new` whose destination is computed — that names nothing
/// statically, so the retraction stands alone and the move abstains, the
/// direction this campaign abstains toward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberRetractionRecord {
    /// The member name retracted.
    pub member: String,
    /// The side the retracting word was scoped to.
    pub side: MemberSide,
    /// The name the member arrives under, when the retracting word was a
    /// **move** rather than a deletion.
    pub arrival: Option<String>,
    /// Span of the arrival word — the synthetic declaration site the moved
    /// member gets, and therefore what go-to-definition on the new name
    /// answers with.  `None` whenever [`Self::arrival`] is.
    pub arrival_span: Option<Span>,
}

impl MemberRetractionRecord {
    /// A plain retraction with no destination.
    #[must_use]
    pub fn deletion(member: String, side: MemberSide) -> Self {
        Self {
            member,
            side,
            arrival: None,
            arrival_span: None,
        }
    }
}

/// One `renamemethod` that successfully **moved** a member, with the member
/// state the move ran against.
///
/// Recording the move is what lets a *rename* of the arrived member be checked:
/// its declaration site is the `renamemethod`'s destination word, so renaming
/// it rewrites that word and nothing else — turning `renamemethod old new` into
/// `renamemethod old X`. For some `X` that is a body real Tcl refuses to run,
/// and the request has to be refused rather than answered with edits that make
/// the class invalid.
///
/// [`Self::abort_if_renamed_to`] is the single fold both consumers use: the
/// member walker asks it about the destination actually written (that is how
/// `W315` is decided), and the rename gate asks it about the name the user
/// typed. Neither re-derives the rule, so the diagnostic and the gate cannot
/// drift apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamedMember {
    /// The name the member was declared under, retracted by this move.
    pub source: String,
    /// The name it arrived under — the key it now occupies in `side`'s table.
    pub destination: String,
    /// The side the move happened on. A collision is side-local: `method a` +
    /// `self method b` + `renamemethod a b` is legal and leaves the instance
    /// side with `b` (tclsh 9.0.4 / 8.6.14).
    pub side: MemberSide,
    /// Span of the destination word — the moved member's synthetic name span,
    /// and therefore the one token a rename of it rewrites.
    pub destination_span: Span,
    /// Names live on `side` **at the moment the move ran**: the source already
    /// removed, the destination not yet inserted.
    ///
    /// A snapshot rather than the final table because the interpreter reads the
    /// table at that point too, and both directions of that matter:
    /// `deletemethod sib ; renamemethod old sib` is legal (`sib` is gone by
    /// then) and `renamemethod old sib ; method sib {} {}` is legal as well
    /// (`sib` does not exist yet) — both pinned identical on 9.0.4 and 8.6.14.
    pub blocked: Vec<String>,
}

impl RenamedMember {
    /// Why naming this moved member `candidate` would abort the whole class
    /// definition, or `None` when that name is legal here.
    ///
    /// The two shapes, oracle-pinned byte-identical on tclsh 9.0.4 and 8.6.14
    /// (no class is created in either case):
    ///
    /// ```tcl
    /// oo::class create ::A1 { method old {} {…} ; renamemethod old old }
    /// ;# -> cannot rename method to itself
    /// oo::class create ::B1 { method old {} {…} ; method sib {} {…}
    ///                         renamemethod old sib }
    /// ;# -> method called sib already exists
    /// ```
    #[must_use]
    pub fn abort_if_renamed_to(&self, candidate: &str) -> Option<DefinitionAbortKind> {
        if candidate == self.source {
            Some(DefinitionAbortKind::RenameToItself)
        } else if self.blocked.iter().any(|n| n == candidate) {
            Some(DefinitionAbortKind::DestinationExists)
        } else {
            None
        }
    }

    /// Whether renaming the **ordinary member** `member` to `candidate` would
    /// collide at *this* move's site — the mirror direction.
    ///
    /// `method old {} {…} ; method sib {} {…} ; renamemethod old new` is legal,
    /// but renaming `sib` to `new` rewrites the sibling's declaration and
    /// produces `method new {} {…} ; renamemethod old new`, which aborts with
    /// `method called new already exists`. The same recorded snapshot answers
    /// it: `member` was live here, and `candidate` is the name this move needs
    /// free.
    #[must_use]
    pub fn collides_with_renaming(&self, member: &str, candidate: &str) -> bool {
        candidate == self.destination && self.blocked.iter().any(|n| n == member)
    }
}

/// One recorded [`DefinitionAbortKind`] with the member name it names and the
/// span of the offending word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionAbort {
    /// Why the definition cannot run.
    pub kind: DefinitionAbortKind,
    /// The member name the offending word named, or Tcl's message for a
    /// [`DefinitionAbortKind::is_refused_word`].
    pub member: String,
    /// Span of the offending argument word — the name that does not exist, or
    /// the destination that is already taken.
    pub span: Span,
}

impl DefinitionAbort {
    /// The diagnostic message for this abort, mirroring the interpreter's own
    /// error text after a fixed "cannot run" preamble.
    #[must_use]
    pub fn message(&self) -> String {
        format!("this class definition cannot run: {}", self.reason())
    }

    /// [`Self::message`] for a **per-object** definition (`oo::objdefine`),
    /// whose failing script is an object definition, not a class one — the
    /// interpreter's own reason text is identical on both paths.
    #[must_use]
    pub fn object_message(&self) -> String {
        format!("this object definition cannot run: {}", self.reason())
    }

    /// The interpreter-mirroring reason text shared by both message forms.
    fn reason(&self) -> String {
        match self.kind {
            DefinitionAbortKind::MissingMember => {
                format!("method \"{}\" does not exist", self.member)
            }
            DefinitionAbortKind::DestinationExists => {
                format!("method called \"{}\" already exists", self.member)
            }
            DefinitionAbortKind::RenameToItself => "cannot rename method to itself".to_string(),
            DefinitionAbortKind::RefusedWord | DefinitionAbortKind::UnknownSlotOperation => {
                self.member.clone()
            }
        }
    }
}

/// One word of a definition-body member a class factory splices into every
/// class it manufactures, as a **template** over the creation call's own
/// arguments.
///
/// The template is call-site independent, which is the whole point: it is
/// derived once, where the metaclass is written, and then resolved against
/// each `Meta create …` call — including one in a different file, which is
/// the only way the per-file walk can classify such a call at all.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FactoryWord {
    /// A word the manufacturer writes literally in its own body
    /// (`superclass ::tk::MegawidgetClass`), with the token it occupies
    /// **in the metaclass's own document**.
    Literal {
        /// The word's text.
        text: String,
        /// Its token in the defining document — usable only while resolving
        /// a call in that same document (see
        /// [`ClassFactory::resolve_in_other_document`]).
        token: Token,
    },
    /// A `{*}$param` splice of the creation call's argument at this index
    /// (argument 0 being the manufacturer subcommand itself), so the words
    /// it contributes are the caller's own and carry the caller's tokens.
    CallerSplice(usize),
}

/// One definition-body member a class factory injects, as a template.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FactoryMember {
    /// Member keyword followed by its argument words.
    pub words: Vec<FactoryWord>,
}

/// The word layout one manufacturer subcommand of a class factory imposes,
/// plus what it splices into every body it makes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ManufacturerSpec {
    /// Argument index of the new class's name.
    pub name_arg: usize,
    /// Argument index of the new class's definition body.
    pub body_arg: usize,
    /// The members the manufacturer always injects, or `None` when its
    /// prologue could not be read — the
    /// [`ClassDef::inheritance_unknown`] case.
    pub injected: Option<Vec<FactoryMember>>,
}

/// Workspace-wide class factories, keyed by fully-qualified metaclass name —
/// what a host hands the analyser so a `Meta create …` call can be classified
/// when `Meta` is written in another document.
pub type ClassFactoryIndex = BTreeMap<String, ClassFactory>;

/// A creation call the walk could not classify, kept for a **second verdict**
/// once the parameterised-class observation join has settled.
///
/// A metaclass proved only by that post-pass does not exist while the walk
/// runs: `::T::D::class create ::T::W { … }` in the same document reads as a
/// call to an unknown command, so the class it makes is recorded nowhere.
/// Which verdict the head deserves is therefore not answerable during the
/// walk — the same situation version-floor arity resolution meets, and the
/// same answer: buffer the inputs, decide afterwards.
///
/// Only calls whose head names **nothing this document knows** are kept, which
/// is the one shape a later proof can turn into a creation; a head that
/// already resolves has had its verdict, right or wrong, and is not revisited.
#[derive(Debug, Clone)]
pub struct DeferredClassCreation {
    /// The call's head word, exactly as `handle_oo_class_command` received it.
    pub cmd_name: String,
    /// Its argument words.
    pub args: Vec<String>,
    /// Their tokens, for the name and body spans the replay records.
    pub arg_tokens: Vec<Token>,
    /// The scope the call was written in, so the replayed class homes where
    /// the walk would have homed it.
    pub scope_path: Vec<usize>,
    /// The head's own token — the call offset a rename chain resolves at.
    pub cmd_tok: Token,
}

/// Instance methods dispatchable on some workspace **descendant** of each
/// class, keyed by the ancestor's fully-qualified name — what a host hands
/// the analyser so the template-method abstention can see a
/// subclass written in another document.
///
/// `map["::Formatter"]` holds every instance-side member name reachable on
/// any workspace class that lists `::Formatter` anywhere in its
/// linearisation — including names the descendant inherits from a mixin,
/// and excluding `private` members, which `TclOO` hides even from a base
/// class's own `my` dispatch.  `BTreeMap`/`BTreeSet` so equal contents
/// compare equal regardless of build order (the host's compare-then-set
/// depends on it).
pub type SubclassProvidedMethods = BTreeMap<String, std::collections::BTreeSet<String>>;

/// The class records **other documents** of the workspace write, keyed by
/// fully-qualified class name — what a host hands the analyser so
/// method-existence (W308) and method-arity (E002 / E003) checks reach an
/// instance of a class defined in another file (#2613).
///
/// Each entry holds every foreign record of that class: its `oo::class
/// create` site and any `oo::define` extension stubs, each still carrying
/// the spans of its own document. The analyser folds them into its view
/// conservatively (see `Analyser::foreign_class_view`): a class created in
/// more than one place, or never created in a document the host saw, stays
/// unknown; an extension's members are added but never taken away, since
/// the order the files load in is not known. `BTreeMap` so equal contents
/// compare equal regardless of build order (the host's compare-then-set
/// depends on it). Each record is shared (`Arc`), so a host handing the same
/// record to many documents copies a pointer and compares by identity first.
pub type WorkspaceClassDefs = BTreeMap<String, Vec<std::sync::Arc<ClassDef>>>;

/// How a user-defined `TclOO` metaclass manufactures classes.
///
/// Recorded on the metaclass's own [`ClassDef`] when it is written, so a
/// `Meta create Name …` call anywhere — same file or, through the workspace
/// factory index, another one — is classified from a fact that was *proved*
/// at the definition rather than guessed from the call's shape.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct ClassFactory {
    /// The registry metaclass command at the root of this factory's
    /// superclass chain (`oo::class`), whose definition-body grammar governs
    /// every body the factory makes.
    pub root_metaclass: String,
    /// Per manufacturer subcommand (`create` / `new` / …) word layout, for
    /// the subcommands the factory **overrides**.  A subcommand with no entry
    /// runs the inherited manufacturer, i.e. the builtin `create Name Body`
    /// layout with nothing injected.
    pub overrides: BTreeMap<String, ManufacturerSpec>,
    /// Manufacturer methods reachable through ordinary class-command
    /// dispatch after applying the metaclass object's `self export` and
    /// `self unexport` changes to the registry defaults.
    pub exported_manufacturers: std::collections::BTreeSet<String>,
    /// Whether calling one of the classes this factory makes with a **bare
    /// unrecognised word** both constructs an object and returns that word —
    /// Tk's `::tk::IconList .il` idiom.
    ///
    /// Proved where the metaclass is written, from its unrecognised-word
    /// fallback member (`TclOO`'s `unknown`), and `false` whenever the proof
    /// does not go through: no such member, a member that constructs but
    /// returns something else, or one that returns the word without
    /// constructing anything. See
    /// `Analyser::unknown_dispatch_binds_instance` for the exact rule and its
    /// residuals.
    ///
    /// A consumer reads this to decide whether `set w [Widget .w]` binds `w`
    /// to an instance of `Widget`; `false` means "not proved", so the handle
    /// stays untyped rather than being guessed.
    pub unknown_binds_instance: bool,
}

impl ClassFactory {
    /// The same factory with every literal word's token replaced by
    /// `elsewhere` — what a **cross-document** consumer must use, because the
    /// stored tokens index the metaclass's own document, not the caller's.
    ///
    /// A member whose registry spec *retracts* (`deletemethod` /
    /// `renamemethod`) reads its argument tokens for real, so an injection
    /// containing one cannot be resolved against a foreign document at all:
    /// the whole injection collapses to `None` (inheritance unknown) rather
    /// than being applied against a substituted span.  `retracts` is supplied
    /// by the caller, which owns the registry lookup.
    #[must_use]
    pub fn resolve_in_other_document(
        &self,
        elsewhere: Token,
        retracts: &dyn Fn(&str) -> bool,
    ) -> Self {
        let overrides = self
            .overrides
            .iter()
            .map(|(sub, spec)| {
                let injected = spec.injected.as_ref().and_then(|members| {
                    members
                        .iter()
                        .map(|m| rehome_member(m, elsewhere, retracts))
                        .collect::<Option<Vec<_>>>()
                });
                (sub.clone(), ManufacturerSpec { injected, ..*spec })
            })
            .collect();
        Self {
            root_metaclass: self.root_metaclass.clone(),
            overrides,
            exported_manufacturers: self.exported_manufacturers.clone(),
            // A property of the metaclass's own body, carrying no token, so
            // it crosses a document boundary unchanged.
            unknown_binds_instance: self.unknown_binds_instance,
        }
    }
}

/// One injected member's words re-homed onto `elsewhere`, or `None` when the
/// member's own effect reads the tokens it would lose.
fn rehome_member(
    member: &FactoryMember,
    elsewhere: Token,
    retracts: &dyn Fn(&str) -> bool,
) -> Option<FactoryMember> {
    let keyword = match member.words.first() {
        Some(FactoryWord::Literal { text, .. }) => text.as_str(),
        // A member whose *keyword* is spliced from the caller is not a shape
        // the prologue reader produces, and cannot be classified here.
        _ => return None,
    };
    if retracts(keyword) {
        return None;
    }
    Some(FactoryMember {
        words: member
            .words
            .iter()
            .map(|w| match w {
                FactoryWord::Literal { text, .. } => FactoryWord::Literal {
                    text: text.clone(),
                    token: elsewhere,
                },
                splice @ FactoryWord::CallerSplice(_) => splice.clone(),
            })
            .collect(),
    })
}

/// Where a [`ClassDef::metaclass`] value came from.
///
/// An enum rather than a bare flag because the interesting half is what the
/// *default* means: `"oo::class"` sitting in a record no creation command
/// ever touched is a placeholder, and a join that reads it as evidence
/// invents a disagreement out of nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MetaclassProvenance {
    /// Left at [`ClassDef::default()`]'s `"oo::class"` — no walk read it.
    ///
    /// The abstaining direction, and therefore the default: a record that
    /// cannot say where its metaclass came from constrains nothing in a
    /// join, while every consumer that simply reads `metaclass` keeps the
    /// stand-in it always had.
    #[default]
    StandIn,
    /// Read from a creation command's own head word — `oo::class create`
    /// and the other `TclOO` metaclasses, `snit::type` / `snit::widget`,
    /// `itcl::class`. The only spelling that is evidence.
    Observed,
}

/// Whether a class's `mixin` slot still holds only what its metaclass put
/// there when it created the class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum MixinSlot {
    /// The metaclass's own mixin still comes first: the slot was never
    /// written, or was only appended to.
    #[default]
    AsCreated,
    /// Another mixin was put ahead of it (`mixin -prepend`).
    Prepended,
    /// A slot operation may have replaced or removed it.
    Written,
}

impl MixinSlot {
    /// The state after `mixin args…` ran on a slot that recorded `mixins`.
    ///
    /// tclsh 9.0.5 and 9.1.0, on an `oo::configurable` class: `-append` and
    /// `-appendifnew` leave the support mixin first in `info class mixins`,
    /// `-prepend` puts the new one ahead of it, `-remove` takes away only
    /// what it names, and `-set`, a bare list and `-clear` drop it.
    #[must_use]
    pub fn after(
        self,
        slot: tcl_registry::definer::SlotSpec,
        args: &[String],
        mixins: &[String],
    ) -> Self {
        use tcl_registry::definer::SlotOp;
        let Some((op, values)) = slot.split_call(args) else {
            return self;
        };
        let written = match op {
            SlotOp::Append | SlotOp::AppendIfNew => Self::AsCreated,
            SlotOp::Prepend => Self::Prepended,
            SlotOp::Remove if values.iter().all(|value| mixins.contains(value)) => Self::AsCreated,
            SlotOp::Remove | SlotOp::Set | SlotOp::Clear => Self::Written,
        };
        self.max(written)
    }
}

/// Class definition record.
///
/// The structural fields (`superclasses`, `mixins`, `methods`,
/// `class_methods`) feed the class-hierarchy / MRO algorithms; the
/// body walker populates them.  The remaining fields (``metaclass``,
/// ``properties``, ``variables``, ``filters``, ``exports``,
/// ``unexports``, ``constructors``, ``destructor``, ``doc``) carry
/// the full record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    /// Class name as written.
    pub name: String,
    /// Fully-qualified class name with leading ``::``.
    pub qualified_name: String,
    /// Source span of the name token.
    pub name_span: Span,
    /// Source span of the class body (braces excluded).
    pub body_span: Span,
    /// Command-head offset of the `TclOO` creation that established this class.
    pub creation_offset: Option<u32>,
    /// Metaclass — one of ``"oo::class"`` / ``"oo::configurable"``
    /// / ``"oo::abstract"`` / ``"oo::singleton"``.  Defaults to
    /// ``"oo::class"``.
    ///
    /// The default is a *stand-in*, not a reading of the source: a record
    /// built by anything other than a creation command — an
    /// ``oo::define`` stub, the ``oo::objdefine`` holder — carries it
    /// having observed nothing. [`Self::metaclass_provenance`] is what
    /// tells the two apart.
    pub metaclass: String,
    /// Where [`Self::metaclass`] came from — the observed-fields mask this
    /// record needs, and the only entry it needs.
    ///
    /// Every other field defaults to a value that *is* its own "nothing
    /// observed" reading — empty tables, empty superclass list, `None`,
    /// `false`, a zero span — so a join can treat the default as a lower
    /// bound and take the other side's. `metaclass` alone defaults to a
    /// fabricated concrete name, which a join comparing it as evidence
    /// reads as a walk having *proved* `oo::class`; a `via_define` stub for
    /// a computed-name class made by `::T::Mother` then looked like two
    /// walks disagreeing about the metaclass, and the record abstained down
    /// to no factory and no superclasses.
    pub metaclass_provenance: MetaclassProvenance,
    /// Direct superclasses in declaration order.  Each entry
    /// is a fully-qualified class name with leading ``::``.
    pub superclasses: Vec<String>,
    /// Class-level mixins in declaration order.  Same naming
    /// convention as `superclasses`.
    pub mixins: Vec<String>,
    /// What the `mixin` members (or `oo::define … mixin`) applied to the class
    /// left of the slot its metaclass filled. A metaclass can install a mixin
    /// of its own when it creates the class — Tcl 9's `oo::configurable` adds
    /// the mixin that supplies `configure` — and a written slot operation may
    /// have replaced or cleared it, which [`Self::mixins`] alone cannot show
    /// (`mixin -clear` and a never-written slot both leave it empty).
    pub mixin_slot: MixinSlot,
    /// Instance methods keyed by simple name.
    pub methods: HashMap<String, MethodDef>,
    /// Class methods keyed by simple name.
    pub class_methods: HashMap<String, MethodDef>,
    /// Constructor methods (multiple constructors allowed under
    /// ``oo::configurable``).  Stored in declaration order.
    pub constructors: Vec<MethodDef>,
    /// Destructor method, when one was defined.
    pub destructor: Option<MethodDef>,
    /// Class-level instance variables declared via ``variable``.
    pub variables: Vec<String>,
    /// Configurable properties keyed by name.
    pub properties: HashMap<String, PropertyDef>,
    /// **Instance-side** method filters declared via an unwrapped (or
    /// `private`-wrapped) ``filter`` — the class's `info class filters` slot.
    /// They intercept dispatches on *instances* of the class.
    ///
    /// Sided because `TclOO` keeps two independent filter slots, exactly as it
    /// keeps two method tables. Oracle, byte-identical on tclsh
    /// 9.0.4 and 8.6.14:
    ///
    /// ```tcl
    /// oo::class create ::A { method real {} {…} ; method logit {args} {…} ; filter logit }
    /// info class filters ::A    ;# -> logit
    /// info object filters ::A   ;# -> (empty)      the class object is unfiltered
    /// [::A new] real            ;# -> logit fires, `self target` is `::A real`
    /// oo::class create ::P { private { method s {} {} ; filter s } }
    /// info class filters ::P    ;# -> s            `private` is instance-side too
    /// ```
    pub filters: Vec<String>,
    /// **Class-object-side** method filters declared via ``self filter`` — the
    /// class object's own `info object filters` slot.
    ///
    /// A class-side filter intercepts dispatches on the *class command itself*,
    /// including the constructor path, and never touches instance dispatch.
    /// Oracle, byte-identical on tclsh 9.0.4 and 8.6.14:
    ///
    /// ```tcl
    /// oo::class create ::B { method inst {} {…}
    ///                        self { method cls {} {…} ; method logit {args} {…} ; filter logit } }
    /// info object filters ::B   ;# -> logit
    /// info class filters ::B    ;# -> (empty)      instances are unfiltered
    /// ::B cls                   ;# -> logit fires, `self target` is `::B cls`
    /// ::B new                   ;# -> logit fires, `self target` is `::oo::class new`
    /// [::B new] inst            ;# -> logit does NOT fire
    /// ```
    pub class_filters: Vec<String>,
    /// Methods explicitly exported via an **instance-side** ``export``.
    pub exports: HashSet<String>,
    /// Methods explicitly unexported via an **instance-side** ``unexport``.
    ///
    /// Kept **mutually exclusive** with [`Self::exports`] — each set records the
    /// last explicit writer for a name, and the cross-file consumer
    /// (`workspace_index::method_dispatch_chain`) reads any `exports` entry as
    /// decisive, so a name left in both would advertise a method the interpreter
    /// rejects.
    pub unexports: HashSet<String>,
    /// Methods explicitly exported via ``self export`` — the **class-object**
    /// side's counterpart of [`Self::exports`], maintained under the identical
    /// last-writer-exclusive rule ([`MemberSide::visibility_sets`]).
    ///
    /// A separate pair rather than a side tag on the existing one because
    /// `exports`/`unexports` are the instance-side record *by contract*: the
    /// workspace effective-export union and `rename_safety` both read them that
    /// way, so a class-side flip landing there would silently re-state an
    /// unrelated instance method's export bit. Without this pair a
    /// `self unexport m` in one file never reached another file's class-command
    /// dispatch, which went on advertising a member `::C m` rejects with
    /// `unknown method "m"`.
    ///
    /// Rides the same cross-file channel as [`Self::retracted_members`] — a
    /// `via_define` stub carries it — and shares that channel's documented
    /// unordered caveat: cross-file load order is not knowable from the index,
    /// so the workspace takes the union rather than a last writer.
    pub class_exports: HashSet<String>,
    /// Methods explicitly unexported via ``self unexport`` — see
    /// [`Self::class_exports`].
    pub class_unexports: HashSet<String>,
    /// Members this record **retracts** (`deletemethod` / `renamemethod`)
    /// without itself declaring them — a *tombstone* for a cross-document
    /// consumer, keyed by member name and the side the retracting word was
    /// scoped to.
    ///
    /// A retraction of a member the same document declares needs no tombstone:
    /// it already removed the entry from that side's table, and the order within
    /// one body is known. What cannot be modelled locally is
    /// `oo::class create ::C { method m … }` in one file and
    /// `oo::define ::C { deletemethod m }` in another: the second file's
    /// [`Self::via_define`] stub finds nothing to remove, so without this the
    /// workspace goes on advertising and resolving `m` even though sourcing the
    /// extension deletes it. Cross-file *order* is
    /// unprovable, so the tombstone is unordered — exactly as a cross-file
    /// `oo::define ::C { method extra … }` is an unordered addition today.
    pub retracted_members: Vec<MemberRetractionRecord>,
    /// Reasons this record's definition body **cannot run at all** — a
    /// retraction of a member absent from its side's table, or a
    /// `renamemethod` onto a name already taken.
    ///
    /// **Transient.** Recorded by the member walker, which is the only place
    /// that knows a side's table state at the point the offending word runs,
    /// and *drained* by the class handlers the moment the body walk returns —
    /// so the record that reaches `all_classes` (and the workspace index)
    /// always has this empty. It is not part of the class's published shape;
    /// it is the walker's channel to the diagnostic emitter.
    ///
    /// The partial class is still recorded, deliberately: a body that cannot
    /// run has no outline at all in real Tcl, but degrading navigation to
    /// nothing is worse than describing what the author clearly meant —
    /// the same judgement parse errors already get.
    pub definition_aborts: Vec<DefinitionAbort>,
    /// Every `renamemethod` in this record's body that **moved** a member, with
    /// the member state the move ran against.
    ///
    /// The moved member's declaration site is the `renamemethod`'s destination
    /// word, so a rename of it rewrites that word — and some new names turn the
    /// body into one real Tcl refuses to run. Unlike
    /// [`Self::definition_aborts`] this is **not** transient: the rename gate
    /// re-analyses the document and reads it from the recorded class, so it has
    /// to survive into `all_classes`.
    pub renamed_members: Vec<RenamedMember>,
    /// Names genuinely bareword-callable from any method body of this
    /// class, because ``link`` (``oo::Helpers::link``) installed a
    /// per-object-namespace alias — keyed by the alias name, valued by
    /// the real member name it dispatches to via ``my TARGET`` (alias ==
    /// target for the plain ``link NAME`` form). In contrast, a bareword
    /// matching an un-linked sibling method/classmethod/property name is
    /// **not** reachable that way and errors "invalid command name" at
    /// runtime.
    pub linked_members: HashMap<String, String>,
    /// Doc-comment text harvested from the line(s) above the
    /// ``oo::class create`` / ``oo::define`` statement.
    pub doc: String,
    /// `true` when this record originates from an ``oo::define`` on a class
    /// **not** created in this file — a cross-file extension "stub" (it adds
    /// members / a `superclass` to a class defined elsewhere) rather than the
    /// class's own ``oo::class create`` definition.  Go-to-definition prefers a
    /// real creation site over such a stub; `false` for `oo::class create` and
    /// for an ``oo::define`` that extends a class created earlier in the same
    /// file.
    pub via_define: bool,
    /// `true` when the class was manufactured by a **user-defined metaclass**
    /// whose `create` override the analyser could not read, so the superclass
    /// list it splices into the class is unknown.  The class itself is real
    /// and its own body is fully modelled; only its inheritance is opaque.
    /// Method-existence checks (W308) must abstain on such a class exactly as
    /// they do for one whose superclass lives outside the workspace index —
    /// a method it inherits is not one it is missing.
    pub inheritance_unknown: bool,
    /// `true` when calling **this class's own command** with a bare,
    /// unrecognised first word constructs an instance and yields its name —
    /// Tk's `::tk::IconList .il`.
    ///
    /// Proved where the class is written, from its metaclass's
    /// unrecognised-word fallback member
    /// ([`ClassFactory::unknown_binds_instance`]), so a consumer in another
    /// document reads a settled fact instead of needing the metaclass's own
    /// body. `false` is "not proved", never "proved not to" — the abstaining
    /// direction, which leaves a handle untyped rather than mistyped.
    ///
    /// Distinct from the *family-wide*
    /// [`DefinitionBodyGrammar::bare_word_construction`](tcl_registry::definer::DefinitionBodyGrammar::bare_word_construction)
    /// flag snit carries: that one is true of every snit type by definition,
    /// this one is true only of the classes a particular metaclass makes.
    pub class_command_fallback: ClassCommandFallback,
    /// `true` when the class's definition body installs members the analyser
    /// could not read, so the recorded member tables are a **lower bound**
    /// on what the class really has.
    ///
    /// Two shapes set it, both registry-driven rather than keyword-matched:
    ///
    /// * a recognised member word whose declaration is supplied through an
    ///   unresolvable `{*}` expansion or a computed name —
    ///   `constructor {*}[info class constructor ::Base]`,
    ///   `method $m {*}[info class definition ::Base $m]` (the ticklecharts
    ///   `chart3D` reflection idiom). Tcl expands these at definition time,
    ///   so the members are entirely real; only their spelling is opaque.
    /// * a body command that is **not** a member word and either has no
    ///   registry spec at all (a helper proc that installs members) or takes
    ///   a script argument the member walk does not descend into
    ///   (`foreach m {…} { method $m … }`, `if {…} { method … }`).
    ///
    /// The class itself, and every member that *was* readable, stay fully
    /// modelled — this only says "there may be more". Method-existence
    /// checks (W308) must therefore abstain on such a class, exactly as they
    /// do for [`Self::inheritance_unknown`]: a method installed by
    /// reflection is not a method that is missing. tclsh 9.0.4 and 8.6.16
    /// agree that `oo::class create C3 { constructor {*}[info class
    /// constructor ::C] ; foreach m {options} { method $m {*}[info class
    /// definition ::C $m] } }` yields `info class methods ::C3` → `options`,
    /// and `[C3 new] options` really runs.
    pub member_set_incomplete: bool,
    /// The classes a class-side relation (`self mixin M`, in the class body
    /// or an `oo::define`) mixed into the **class object** itself, as
    /// written. They contribute methods to `Cls method` dispatch that no
    /// recorded table holds, so the class-object W308 abstains while any is
    /// present (#2603). tclsh 8.6.18 / 9.0.4: `oo::class create C { self
    /// mixin M }` makes `C mm` run `M`'s `mm`.
    pub class_object_relations: Vec<String>,
    /// The names that `self forward` gives the class object. They have no row
    /// in [`Self::class_methods`], which navigation and rename read.
    pub class_forwards: Vec<String>,
    /// Present when this class is itself a **class factory** — a user-defined
    /// `TclOO` metaclass whose superclass chain reaches `oo::class`.
    ///
    /// It describes how the factory manufactures classes (which creation
    /// argument is the name, which is the body, what the manufacturer splices
    /// into every body), derived once here rather than re-derived at each
    /// `Meta create …` call.  Publishing it on the `ClassDef` is what lets a
    /// *different file*'s walk classify `::tk::Megawidget create IconList …`
    /// at all: without it, that call is indistinguishable from
    /// `interp create` or `image create`.
    pub factory: Option<ClassFactory>,
}

/// Concatenate an **appended** ordered slot (`variable`, `filter`) from a
/// record whose words ran `from_ran_second` relative to `into`'s.
///
/// These slots accumulate rather than replace: on 8.6.16 and 9.0.4,
/// `oo::class create C { filter f; variable x }` then
/// `oo::define C { filter g; variable y }` reports filters `f g` and
/// variables `x y`. A name the slot already carries is not repeated —
/// declaring `variable x` twice leaves one `x` — and the surviving order
/// is run order, which is why the earlier record's entries lead.
///
/// See [`ClassDef::absorb_declarations`] for the slots that replace instead.
fn append_ordered_slot(into: &mut Vec<String>, from: &[String], from_ran_second: bool) {
    let (mut merged, tail) = if from_ran_second {
        (std::mem::take(into), from.to_vec())
    } else {
        (from.to_vec(), std::mem::take(into))
    };
    for name in tail {
        if !merged.contains(&name) {
            merged.push(name);
        }
    }
    *into = merged;
}

/// Add `key`'s declaration to `table`, replacing an existing entry only
/// when the contributing record is the one that ran second — see
/// [`ClassDef::absorb_declarations`].
fn insert_declaration<V: Clone>(
    table: &mut HashMap<String, V>,
    key: &str,
    value: &V,
    replace: bool,
) {
    match table.entry(key.to_owned()) {
        std::collections::hash_map::Entry::Occupied(mut slot) => {
            if replace {
                slot.insert(value.clone());
            }
        }
        std::collections::hash_map::Entry::Vacant(slot) => {
            slot.insert(value.clone());
        }
    }
}

/// Whether `class_q` is the name of a [computed](ClassDef::is_computed) class.
#[must_use]
pub fn is_computed_class_name(class_q: &str) -> bool {
    crate::naming::key_tail(class_q).starts_with(super::state::DYNAMIC_CLASS_MARKER)
}

impl ClassDef {
    /// Whether the class word of its `oo::define` is computed, so that
    /// nothing says which class the members belong to.
    #[must_use]
    pub fn is_computed(&self) -> bool {
        is_computed_class_name(&self.qualified_name)
    }

    /// Take every declaration `other` makes that this record does not
    /// already carry.
    ///
    /// Two records can describe one class: the computed-name creation
    /// observed inside a procedure body, and whatever the ordinary walk
    /// already built under the proved name — in particular an
    /// [`oo::define` stub](Self::via_define), whose members are a real
    /// additional contribution to the same class rather than a second
    /// reading of the same body. A join that simply picked the more
    /// complete record therefore silently dropped the other's members,
    /// which is how a stub's `method m` disappeared the moment the join
    /// stopped abstaining.
    ///
    /// **This join knows the order.** An `oo::define` extending a class
    /// necessarily runs after the creation it extends, so
    /// [`via_define`](Self::via_define) tells the two records apart *and*
    /// tells us which ran second. Every rule below is that ordering applied
    /// to one kind of field, and each kind takes it differently — so the
    /// rules are per-slot facts read off a real interpreter, not one
    /// pattern assumed to generalise. Measured identically on tclsh 8.6.16
    /// and 9.0.4, `oo::class create C {…}` followed by `oo::define C {…}`:
    ///
    /// | field | second definition supplies | result |
    /// |---|---|---|
    /// | `method m {a}` → `method m {a b}` | a new body | `{a b} …` — replace |
    /// | `export m` → `unexport m` | the opposite bit | unexported; `m` leaves the public table |
    /// | `mixin ::A` → `mixin ::B` | a new list | `::B` — replace (`mixin -append` is the additive form) |
    /// | `superclass ::S0` → `superclass ::S9` | a new list | `::S9` — replace |
    /// | `filter f` → `filter g` | another filter | `f g` — **append** |
    /// | `variable x` → `variable y` | another name | `x y` — **append**, de-duplicated |
    /// | `method m` → `deletemethod m` | a retraction | `m` is gone; dispatch raises `unknown method "m"` |
    ///
    /// So:
    ///
    /// * **Keyed tables** (`methods`, `class_methods`, `properties`,
    ///   `linked_members`) union, and a key both records declare goes to
    ///   whichever ran second. Where neither side is a stub the choice
    ///   cannot matter: a second creation under a name already taken never
    ///   runs (`can't create object "::D::class": command already exists
    ///   with that name`, same tclsh), so two non-stub observations are two
    ///   readings of one body and a colliding key holds the same
    ///   declaration either way. This record then keeps its own, being the
    ///   observation the caller judged more complete.
    /// * **Visibility** (`exports`/`unexports` and the class-side pair) is
    ///   one bit per member, not two independent sets, so a union can leave
    ///   a member in both — and a workspace consumer reads an `exports`
    ///   entry as decisive, which would advertise a method the later
    ///   definition took away. The later record's bit wins and clears its
    ///   opposite, the same last-writer-exclusive update
    ///   `oo::apply_visibility_member` performs while walking one body.
    /// * **Replaced ordered slots** (`mixins`) take the later record's list
    ///   whole when it has one, and the earlier record's only when the
    ///   later never set the slot.
    /// * **Appended ordered slots** (`variables`, `filters`,
    ///   `class_filters`) concatenate in run order, dropping a name the
    ///   list already carries — `variable x` twice leaves one `x`.
    /// * **Whole-body singletons** (`constructors`, `destructor`) follow the
    ///   replace rule, taking the earlier record's only when the later
    ///   declares none.
    /// * **Retractions** are *applied*, not merely carried. A `deletemethod`
    ///   in the later record removes the member from the joined table and a
    ///   `renamemethod` moves it, because this join is the point where the
    ///   ordering is known. The tombstones ride along as well, for the
    ///   cross-file consumer that still needs them, but compiler-side
    ///   consumers of `all_classes` never apply the workspace retraction
    ///   fold and would otherwise treat a deleted member as live.
    ///
    /// Two observations of one identical body — the case this join was
    /// written for, where neither record is a stub — remain a no-op under
    /// every rule above.
    ///
    /// Identity, spans, provenance flags and `definition_aborts` are not
    /// declarations and are left to the caller;
    /// [`definition_aborts`](Self::definition_aborts) in particular is
    /// transient and already consumed by W315 before either record reaches
    /// a join.
    pub(crate) fn absorb_declarations(&mut self, other: &Self) {
        // Destructured exhaustively on purpose: a field added to
        // `ClassDef` fails to compile here until it has been classified,
        // rather than being quietly dropped by every join.
        let Self {
            name: _,
            qualified_name: _,
            name_span: _,
            body_span: _,
            creation_offset: _,
            metaclass: _,
            metaclass_provenance: _,
            superclasses: _,
            mixins,
            mixin_slot,
            methods,
            class_methods,
            constructors,
            destructor,
            variables,
            properties,
            filters,
            class_filters,
            exports,
            unexports,
            class_exports,
            class_unexports,
            retracted_members,
            definition_aborts: _,
            renamed_members,
            linked_members,
            doc,
            via_define,
            inheritance_unknown: _,
            class_command_fallback: _,
            member_set_incomplete: _,
            class_object_relations,
            class_forwards,
            factory: _,
        } = other;

        // `other` is the `oo::define` that extends what this record created,
        // so it ran second and its declarations replace rather than add.
        // When *this* record is the stub the ordering is simply reversed:
        // `other` ran first and only fills what this one never mentions.
        let other_ran_second = *via_define && !self.via_define;
        for (key, def) in methods {
            insert_declaration(&mut self.methods, key, def, other_ran_second);
        }
        for (key, def) in class_methods {
            insert_declaration(&mut self.class_methods, key, def, other_ran_second);
        }
        for (key, def) in properties {
            insert_declaration(&mut self.properties, key, def, other_ran_second);
        }
        for (key, target) in linked_members {
            insert_declaration(&mut self.linked_members, key, target, other_ran_second);
        }

        for side in [MemberSide::Instance, MemberSide::ClassObject] {
            let (other_exports, other_unexports) = match side {
                MemberSide::Instance => (exports, unexports),
                MemberSide::ClassObject => (class_exports, class_unexports),
            };
            self.absorb_visibility(side, other_exports, other_unexports, other_ran_second);
        }

        // `mixin` (and the whole-body singletons) replace the slot;
        // `variable` / `filter` append to it. Both confirmed on 8.6.16 and
        // 9.0.4 — see this function's table.
        if other_ran_second && !mixins.is_empty() || self.mixins.is_empty() {
            self.mixins.clone_from(mixins);
        }
        self.mixin_slot = self.mixin_slot.max(*mixin_slot);
        for (into, from) in [
            (&mut self.variables, variables),
            (&mut self.filters, filters),
            (&mut self.class_filters, class_filters),
        ] {
            append_ordered_slot(into, from, other_ran_second);
        }
        if other_ran_second && !constructors.is_empty() || self.constructors.is_empty() {
            self.constructors.clone_from(constructors);
        }
        if other_ran_second && destructor.is_some() || self.destructor.is_none() {
            self.destructor.clone_from(destructor);
        }

        for record in retracted_members {
            if !self.retracted_members.contains(record) {
                self.retracted_members.push(record.clone());
            }
        }
        for record in renamed_members {
            if !self.renamed_members.contains(record) {
                self.renamed_members.push(record.clone());
            }
        }
        if other_ran_second {
            self.apply_retractions(retracted_members);
        }
        if self.doc.is_empty() {
            self.doc.clone_from(doc);
        }
        for (ours, theirs) in [
            (&mut self.class_object_relations, class_object_relations),
            (&mut self.class_forwards, class_forwards),
        ] {
            for name in theirs {
                if !ours.contains(name) {
                    ours.push(name.clone());
                }
            }
        }
    }

    /// Merge one side's `export` / `unexport` pair from a record whose
    /// words ran `other_ran_second` relative to this one's.
    ///
    /// `TclOO` keeps one visibility *bit* per member, not two independent
    /// sets: `export m` sets it and `unexport m` clears it, so the later
    /// word wins outright and the earlier one leaves no trace. Confirmed on
    /// 8.6.16 and 9.0.4 — after `oo::class create E1 { method m {} {};
    /// export m }` then `oo::define E1 { unexport m }`,
    /// `info class methods E1` is empty while `-private` still lists `m`,
    /// and `[E1 new] m` raises `unknown method "m"`; the reverse order
    /// re-exports it.
    ///
    /// The same last-writer-exclusive update
    /// [`oo::apply_visibility_member`](crate::analyser::oo) performs while
    /// walking a single body, applied across the two records this join
    /// holds. A plain union would leave a member in both sets, and the
    /// workspace reads an `exports` entry as decisive — so it would go on
    /// advertising a method the later definition took away.
    fn absorb_visibility(
        &mut self,
        side: MemberSide,
        other_exports: &HashSet<String>,
        other_unexports: &HashSet<String>,
        other_ran_second: bool,
    ) {
        for (from, exported) in [(other_exports, true), (other_unexports, false)] {
            for name in from {
                let (exports, unexports) = side.visibility_sets(self);
                let (mine, opposite) = if exported {
                    (exports, unexports)
                } else {
                    (unexports, exports)
                };
                // Skip only a name this record already decided *and*
                // decided later; otherwise `other`'s bit is the live one.
                if !other_ran_second && (mine.contains(name) || opposite.contains(name)) {
                    continue;
                }
                mine.insert(name.clone());
                opposite.remove(name);
            }
        }
    }

    /// Apply retractions recorded by a definition that ran **after** this
    /// record's members were declared.
    ///
    /// A `via_define` stub for a class created elsewhere finds nothing to
    /// remove while it is walked, so `deletemethod m` / `renamemethod m n`
    /// can only be written down as a tombstone. Across files that is all
    /// anyone can say — load order is unknowable, which is why
    /// [`Self::retracted_members`] is documented as unordered and the
    /// workspace applies it as a fold. Here the order *is* known, and the
    /// tombstone alone is not enough: compiler-side consumers of
    /// `AnalysisResult::all_classes` never run that fold, so a deleted
    /// member would stay dispatchable, keep answering method-existence
    /// checks, and feed derived factory facts.
    ///
    /// tclsh 8.6.16 and 9.0.4 agree on both shapes: after
    /// `oo::class create D1 { method m …; method keep … }` then
    /// `oo::define D1 { deletemethod m }`, `info class methods D1` is
    /// `keep` and `[D1 new] m` raises `unknown method "m"`; after
    /// `renamemethod m n` the table holds `n` alone.
    fn apply_retractions(&mut self, retractions: &[MemberRetractionRecord]) {
        for record in retractions {
            let table = record.side.table(self);
            let Some(mut moved) = table.remove(&record.member) else {
                continue;
            };
            // A move re-homes the member under the arrival name, whose
            // declaration site is the `renamemethod` destination word — the
            // token go-to-definition must answer with, and the only one a
            // rename of the arrived member may rewrite.
            let (Some(arrival), Some(span)) = (&record.arrival, record.arrival_span) else {
                continue;
            };
            arrival.clone_into(&mut moved.name);
            moved.name_span = span;
            table.insert(arrival.clone(), moved);
        }
    }
}

impl Default for ClassDef {
    /// Default-construct a [`ClassDef`].
    ///
    /// All names default to empty strings, both spans default to
    /// ``Span::new(0, 0)``, and the metaclass defaults to
    /// ``"oo::class"`` — with
    /// [`metaclass_provenance`](ClassDef::metaclass_provenance)
    /// [`StandIn`](MetaclassProvenance::StandIn), so
    /// that stand-in is never mistaken for a reading of the source.
    /// Used by handlers that build a class record incrementally
    /// (most common shape — only `name` / `qualified_name` /
    /// `name_span` / `body_span` need explicit values).
    fn default() -> Self {
        let zero = Span::new(0, 0);
        Self {
            name: String::new(),
            qualified_name: String::new(),
            name_span: zero,
            body_span: zero,
            creation_offset: None,
            metaclass: "oo::class".to_string(),
            metaclass_provenance: MetaclassProvenance::StandIn,
            superclasses: Vec::new(),
            mixins: Vec::new(),
            mixin_slot: MixinSlot::AsCreated,
            methods: HashMap::new(),
            class_methods: HashMap::new(),
            constructors: Vec::new(),
            destructor: None,
            variables: Vec::new(),
            properties: HashMap::new(),
            filters: Vec::new(),
            class_filters: Vec::new(),
            exports: HashSet::new(),
            unexports: HashSet::new(),
            class_exports: HashSet::new(),
            class_unexports: HashSet::new(),
            retracted_members: Vec::new(),
            definition_aborts: Vec::new(),
            renamed_members: Vec::new(),
            linked_members: HashMap::new(),
            doc: String::new(),
            via_define: false,
            inheritance_unknown: false,
            class_command_fallback: ClassCommandFallback::None,
            member_set_incomplete: false,
            class_object_relations: Vec::new(),
            class_forwards: Vec::new(),
            factory: None,
        }
    }
}

/// Statically proved behaviour of an unrecognised word dispatched through a
/// class command. An enum keeps the proof state explicit and leaves room for
/// future fallback effects without adding another boolean to [`ClassDef`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClassCommandFallback {
    /// No construction-and-return proof is available.
    #[default]
    None,
    /// The fallback constructs an instance named by the word and returns it.
    ConstructsNamedInstance,
}

impl ClassCommandFallback {
    /// Whether the fallback provides the named-instance contract.
    #[must_use]
    pub fn constructs_named_instance(self) -> bool {
        self == Self::ConstructsNamedInstance
    }
}

/// A lexical scope (global, namespace, or proc body).
///
/// The analyser builds a tree of these as it walks; the root is
/// ``AnalysisResult.global_scope``.
///
/// Children are stored inline as ``Vec<Scope>``, so the tree is
/// a strict ownership graph.  The parent link is implicit, held
/// by the analyser's traversal stack
/// (``Analyser::current_scope_path``) rather than embedded as a
/// back-pointer.  Snapshot / restore only needs to copy the result
/// tree, not rewrite back-pointers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    /// Scope kind (global, namespace, proc).
    pub kind: ScopeKind,
    /// Scope identifier — namespace name for namespace/global
    /// scopes, proc qualified name for proc scopes.
    pub name: String,
    /// Body span (braces excluded), `None` for the global scope.
    pub body_span: Option<Span>,
    /// Span of the word that *names* this scope, when the scope was opened by
    /// a command that spells its name out — the `NAME` word of `namespace
    /// eval NAME { … }`.
    ///
    /// `None` for scopes with no written name word: the global scope, an
    /// `interp eval` domain, a synthesised source-seed frame, and proc /
    /// method scopes (whose name span already travels on the richer
    /// [`ProcDef::name_span`] / [`MethodDef`] records).
    ///
    /// Consumers that must point *at the name* rather than at the body read
    /// this: the outline's `selectionRange` ("the range that should be
    /// selected and revealed when this symbol is picked") is the name token
    /// for every other symbol kind, and a namespace that answered its whole
    /// body there selected the entire block when clicked.
    pub name_span: Option<Span>,
    /// Variables defined directly in this scope.
    pub variables: HashMap<String, VarDef>,
    /// Procs defined directly in this scope.
    pub procs: HashMap<String, ProcDef>,
    /// Classes defined directly in this scope.
    pub classes: HashMap<String, ClassDef>,
    /// Lightweight named definitions (tcltest tests, …) declared directly in
    /// this scope by a registry symbol-definer command, in declaration order.
    pub defined_symbols: Vec<DefinedSymbol>,
    /// Child scopes (in declaration order).
    pub children: Vec<Scope>,
    /// True for a **`TclOO`** method scope: the body executes with the
    /// *object's* run-time namespace current (`::oo::ObjN`, path
    /// `::oo::Helpers`), so bare command calls are statically approximated
    /// as resolving from the GLOBAL namespace — the class's defining
    /// namespace is NEVER searched (tclsh 8.6.16 / 9.0.4-pinned: a helper
    /// proc in the class's defining namespace is unreachable unqualified
    /// from a method body; a global one is found). snit / itcl method
    /// scopes stay `false` — their members genuinely resolve in the
    /// type / class namespace.
    pub oo_global_resolution: bool,
    /// True when this [`Self::oo_global_resolution`] frame is a real
    /// `TclOO` **method invocation** (`method` / `constructor` /
    /// `destructor` / class-side / `oo::objdefine method`) rather than
    /// merely a frame whose namespace path reaches `::oo::Helpers`.
    ///
    /// The pair encodes two facts real Tcl keeps separate, and conflating
    /// them is a live defect. A Tcl 9 class
    /// `initialise` / `initialize` body runs in the class object's own
    /// namespace with `namespace path` = `::oo::Helpers ::oo`, so it sets
    /// `oo_global_resolution` — the helpers genuinely **resolve** there —
    /// but it is not a method context, so calling one raises `… may only
    /// be called from inside a method` (tclsh 9.0.4). Such a scope leaves
    /// this `false`.
    ///
    /// `W123` keys on resolution, so it must consult
    /// [`crate::analyser::scope::innermost_scope_reaches_oo_helpers`];
    /// completion and hover key on callability, so they consult
    /// [`crate::analyser::scope::innermost_scope_is_oo_method_frame`].
    /// `my` is callable in both kinds of frame — it lives in the object's
    /// own namespace, not `::oo::Helpers`, and a class is an object — which
    /// is why the per-command half of the rule is registry data
    /// (`Traits::TCLOO_REQUIRES_METHOD_FRAME`) rather than a second scope
    /// flag.
    pub oo_method_frame: bool,
    /// The fully-qualified class defining this **instance-side `TclOO`
    /// method** scope's implementation — the value `[self class]` answers in
    /// this frame — or `None` everywhere else.
    ///
    /// Deliberately `None` for the class-side forms funnelled into the same
    /// [`ScopeKind::Method`]: in a `self method` body `self class` *raises*
    /// "method not defined by a class", and in a `classmethod` body it
    /// answers the internal delegate class (`::oo::ObjN:: oo ::delegate`),
    /// never the written class — both pinned on tclsh 9.0.4, so neither has
    /// a statically-foldable value. Also `None` for snit / itcl members
    /// (not `TclOO`; `self` has different meaning),
    /// for class-level `initialise` scripts, and for `oo::objdefine`'s
    /// synthetic per-object records. Consumed by the analyser's constant
    /// command-substitution fold so `set ns [namespace
    /// qualifiers [self class]]` folds only where real Tcl produces that
    /// value.
    pub oo_defining_class: Option<String>,
}

impl Scope {
    /// Construct a fresh empty scope.
    #[must_use]
    pub fn new(kind: ScopeKind, name: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
            body_span: None,
            name_span: None,
            variables: HashMap::new(),
            procs: HashMap::new(),
            classes: HashMap::new(),
            defined_symbols: Vec::new(),
            children: Vec::new(),
            oo_global_resolution: false,
            oo_method_frame: false,
            oo_defining_class: None,
        }
    }

    /// Construct the canonical top-level ``::`` global scope.
    #[must_use]
    pub fn global() -> Self {
        Self::new(ScopeKind::Global, "::")
    }
}

/// Analysis result from a user-defined ``unknown`` proc.
///
/// Populated when the analyser encounters ``proc unknown {cmd args}
/// { ... }``: the body is lowered to IR and inspected for
/// dispatch shapes (switch arms, ``exec``, ``auto_load``,
/// chains to a saved ``_original_unknown``, case-folding
/// dispatch).  The result gates the W123 (unresolved command)
/// emitter so commands handled by ``unknown`` aren't false-
/// positived.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
// `chains_original` / `empty_stub` / `case_insensitive` /
// `has_pattern_dispatch` / `has_exec` / `has_auto_load` are
// orthogonal facts detected about the body of an ``unknown``
// proc, each consumed independently by the W123 suppression
// logic, so they stay as separate bools rather than a bitflags set.
#[allow(clippy::struct_excessive_bools)]
pub struct UnknownProcInfo {
    /// Command names explicitly dispatched (e.g. switch arm
    /// labels).
    pub dispatch_targets: std::collections::BTreeSet<String>,
    /// Calls a renamed original ``unknown`` (e.g.
    /// ``_original_unknown``).
    pub chains_original: bool,
    /// Body is empty — nothing resolves at all.
    pub empty_stub: bool,
    /// Normalises case before dispatch (all known commands are
    /// valid).
    pub case_insensitive: bool,
    /// Uses glob or regexp switch dispatch — opaque match
    /// semantics.
    pub has_pattern_dispatch: bool,
    /// Calls ``exec`` — opaque external dispatch.
    pub has_exec: bool,
    /// Calls ``auto_load`` — dynamic package loading.
    pub has_auto_load: bool,
}

/// Lazily-built, equality-transparent cache of the [`ClassHierarchy`]
/// derived from [`AnalysisResult::all_classes`].
///
/// The hierarchy is a pure function of `all_classes`, so it is excluded
/// from equality (two results with equal classes are equal regardless of
/// cache state) and reset on clone (rebuilt on demand).  This lets the LSP
/// providers (hover / completion / definition / rename / type-hierarchy)
/// share one MRO/method-provider computation per analysis instead of
/// rebuilding it on every request.
#[derive(Debug, Default)]
pub struct HierarchyCache(std::sync::OnceLock<super::class_hierarchy::ClassHierarchy>);

impl Clone for HierarchyCache {
    fn clone(&self) -> Self {
        // Fresh cache; the clone rebuilds identically on first access.
        Self(std::sync::OnceLock::new())
    }
}

impl PartialEq for HierarchyCache {
    fn eq(&self, _: &Self) -> bool {
        // A derived cache never affects analysis-result equality.
        true
    }
}

/// A lexical region whose body runs in a scoped command environment.
///
/// Recorded by the analyser when it recurses into the
/// [`ArgRole::Body`](tcl_registry::ArgRole::Body) argument of a command whose
/// spec carries a [`body_scope`](tcl_registry::CommandSpec::body_scope) (e.g. a
/// `report::defstyle` style script).  `span` covers the body's brace-delimited
/// region; the post-walk W123 pass and the LSP hover / completion providers
/// resolve a command head against `env` when its position falls inside `span`.
#[derive(Debug, Clone)]
pub struct ScopedBodyRegion {
    /// Byte span of the scoped body (the brace-delimited word).
    pub span: Span,
    /// The command environment ambient inside the body.
    pub env: &'static tcl_registry::scoped::ScopedCommandEnv,
}

impl PartialEq for ScopedBodyRegion {
    fn eq(&self, other: &Self) -> bool {
        // Environments are `&'static` singletons; pointer identity is the
        // cheapest sound comparison and avoids requiring `PartialEq` on the
        // registry-side hover/subcommand descriptors.
        self.span == other.span && std::ptr::eq(self.env, other.env)
    }
}

impl ScopedBodyRegion {
    /// Whether `offset` falls strictly inside this region's body.
    #[must_use]
    pub fn contains(&self, offset: u32) -> bool {
        self.span.start() <= offset && offset < self.span.end()
    }
}

/// A `load FILE ?PREFIX?` the analyser saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadTarget {
    /// The file word as reconstructed by the segmenter.
    pub raw_path: String,
    /// Source span of the file word.
    pub range: Span,
    /// `true` when the file word is a plain literal (no `$` or `[`).
    pub is_literal: bool,
    /// The initialisation prefix word, when one is written.
    pub prefix: Option<String>,
}

/// A literal command head and first argument in a written substitution.
///
/// The insertion end includes trailing whitespace up to the command terminator.
/// The head span records spelling, independently of runtime command binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSubstitutionCommand {
    /// The explicitly written command head.
    pub head: Span,
    /// The first literal argument, when present.
    pub first_argument: Option<Span>,
    /// The final cursor position assigned to this command.
    pub insertion_end: u32,
    /// Written heads whose executable bodies enclose this substitution, outermost first.
    pub control_body_owners: Option<Arc<[Span]>>,
}

/// A path replacement recorded during the walk for position-sensitive lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NamespacePathWrite {
    pub(super) at: u32,
    pub(super) entries: Option<Vec<String>>,
    pub(super) conditional: bool,
    pub(super) definition_body: Option<Span>,
}

/// Positioned namespace paths for command resolution within a document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamespacePathHistory(pub(super) HashMap<String, Vec<NamespacePathWrite>>);

impl NamespacePathHistory {
    /// Every recorded write, whichever namespace it applies to.
    pub(super) fn writes(&self) -> impl Iterator<Item = &NamespacePathWrite> {
        self.0.values().flatten()
    }

    /// Paths that may be in effect at a call. An entry of `None` means a
    /// computed path. The initial empty path is possible until a definite
    /// replacement has run.
    pub(super) fn possible_paths(
        &self,
        namespace: &str,
        at: u32,
        body: Option<Span>,
    ) -> impl Iterator<Item = Option<&[String]>> {
        self.possible_path_writes(namespace, at, body)
            .map(|(_, path)| path)
    }

    /// Path alternatives with their installation offsets to check lifetime.
    pub(super) fn possible_path_writes(
        &self,
        namespace: &str,
        at: u32,
        body: Option<Span>,
    ) -> impl Iterator<Item = (u32, Option<&[String]>)> {
        let writes = self.0.get(namespace).map_or(&[][..], Vec::as_slice);
        let last_local = writes
            .iter()
            .rfind(|write| write.definition_body == body && write.at < at && !write.conditional);
        // A definition can run after any later load-time replacement. An
        // unconditional write before the definition is already in effect on
        // entry, and hides the earlier load-time paths.
        let last_before_definition = body.and_then(|span| {
            writes.iter().rfind(|write| {
                write.definition_body.is_none() && write.at < span.start() && !write.conditional
            })
        });
        let initial = (last_local.is_none() && last_before_definition.is_none())
            .then_some((0, Some(&[][..])));
        initial.into_iter().chain(
            writes
                .iter()
                .filter(move |write| {
                    if write.definition_body == body {
                        write.at < at && last_local.is_none_or(|last| last.at <= write.at)
                    } else if write.definition_body.is_none() {
                        last_local.is_none()
                            && last_before_definition.is_none_or(|last| last.at <= write.at)
                    } else {
                        body.is_some() || write.at < at
                    }
                })
                .map(|write| (write.at, write.entries.as_deref())),
        )
    }
}

/// Complete analysis result for a single document.
///
/// Holds the full field set the analyser can produce. Fields that
/// no emitter populates default to empty / `None` — they're carried
/// in the shape so a consumer can serialise the complete result.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnalysisResult {
    /// Source geometry collected by the opt-in editor analysis.
    pub event_substitution_commands: Vec<EventSubstitutionCommand>,
    /// A runtime script in an iRule can change command bindings across handlers.
    pub irules_runtime_eval_seen: bool,
    /// Root scope tree (`::`).
    pub global_scope: Scope,
    /// Procs keyed by qualified name.
    pub all_procs: HashMap<String, ProcDef>,
    /// Every `proc` declaration's own name-token span, in source order —
    /// unlike `all_procs` (a map that, for a qualified name declared more
    /// than once in the same document, retains only the *last* processed
    /// declaration — plain Tcl's own "last redefinition wins" semantics),
    /// this keeps one entry per declaration, including an earlier, shadowed
    /// one. Exists purely so a query landing on a shadowed declaration's own
    /// name token can still be recognised as declaring that qualified name
    /// and re-resolved to whichever `ProcDef` currently wins in `all_procs`
    /// — `all_procs`' own span alone can never satisfy that lookup, since it
    /// only ever holds the winner's.
    pub proc_declaration_sites: Vec<(String, Span)>,
    /// The `ProcDef`s a later same-named `proc` displaced from
    /// [`Self::all_procs`], keyed by qualified name, in source order —
    /// empty for every document that redefines nothing.
    ///
    /// `all_procs` keeps plain Tcl's "last redefinition wins", which is the
    /// right answer for a call site *after* the last declaration and the
    /// wrong one for a call between two of them: that call reaches the
    /// earlier definition, with the earlier definition's span and parameter
    /// list. This is the order-gated companion the map cannot express —
    /// the `proc` analogue of [`Self::rename_offsets`] /
    /// [`Self::alias_offsets`] — and
    /// [`Self::proc_def_in_effect_at`] is how consumers ask it.
    ///
    /// Distinct from [`Self::proc_declaration_sites`], which records only
    /// *spans* (enough to recognise a shadowed declaration's own name token)
    /// and so cannot answer what the displaced definition's parameters were.
    pub superseded_procs: HashMap<String, Vec<ProcDef>>,
    /// The procedures that load-time calls of a factory create (#2143), in
    /// source order: `proc Make {name} {proc $name {x} {return $x}}` and then
    /// `Make port` create `::port`. Each [`ProcDef::name_span`] is the factory
    /// call, since the name is written nowhere as a declaration.
    ///
    /// Kept out of [`Self::all_procs`]: a rename or an outline must not take
    /// the call for a declaration it can edit.
    pub materialised_procs: Vec<ProcDef>,
    /// Classes keyed by qualified name.
    pub all_classes: HashMap<String, ClassDef>,
    /// Every class-body span contributing member declarations to a
    /// qualified class name, in source order: the `oo::class create`
    /// block's own body span, plus one entry per later same-class
    /// `oo::define ClassName { ... }` extension (or inline-form call) in
    /// this file. The multi-span analogue of [`ClassDef::body_span`]
    /// (which stays pinned to the class's primary/creation site for
    /// hover / document-symbol / rename-target purposes): a class
    /// extended via a *separate* `oo::define` block has textually
    /// disjoint body spans, not one contiguous range, so any consumer
    /// asking "which class's body lexically contains this offset" for
    /// `my`-dispatch resolution must check every entry here rather than
    /// just `ClassDef::body_span`.
    pub class_body_spans: Vec<(String, Span)>,
    /// Free variables (vars defined outside any proc scope) keyed
    /// by qualified name.
    pub all_variables: HashMap<String, VarDef>,
    /// Every lightweight named definition (tcltest tests, …) in the document,
    /// in source order — the flat companion to the per-scope
    /// [`Scope::defined_symbols`] the workspace-symbol provider walks.
    pub all_defined_symbols: Vec<DefinedSymbol>,
    /// Every call of a test-definition command, in source order.
    pub test_cases: Vec<TestCase>,
    /// Every word that names a test, a constraint or a match mode, in source
    /// order.
    pub test_names: Vec<TestNameUse>,
    /// Diagnostics emitted during analysis, in source order.
    pub diagnostics: Vec<Diagnostic>,
    /// Command invocations (lightweight `name + span` records,
    /// matches the [`SignatureCommandInvocation`] shape from
    /// `signature_scan` so cross-feature consumers see one type).
    pub command_invocations: Vec<SignatureCommandInvocation>,
    /// Braced command heads that follow a command with a missing body.
    /// Keyed by the unexpanded head span so name resolution can keep valid calls.
    pub detached_braced_body_candidates: HashMap<Span, Span>,
    /// Package require records.
    pub package_requires: Vec<SignaturePackageRequire>,
    /// Package provide records (``package provide NAME ?VERSION?``).
    pub package_provides: Vec<PackageProvide>,
    /// ``package ifneeded NAME VERSION ?SCRIPT?`` records — the load
    /// scripts this document registers, in source order.  Only the *name*
    /// end matters to consumers: an
    /// `ifneeded` body is an arbitrary script evaluated later in the
    /// global namespace, so its presence marks the package's loading
    /// as not statically known.
    pub package_ifneededs: Vec<PackageIfneeded>,
    /// ``package prefer latest`` records — the interpreter-global
    /// version-selection mode raises, in source order.  See
    /// [`SignaturePackagePrefer`] for why only the
    /// raise to `latest` is a record.
    pub package_prefer_latest: Vec<SignaturePackagePrefer>,
    /// True when a non-literal ``package require`` / ``load`` /
    /// ``auto_path`` mutation has been seen — downstream W123
    /// emission suppresses unknown-command diagnostics under this
    /// flag because the dynamic provider may register the missing
    /// command at runtime.
    pub has_dynamic_providers: bool,
    /// Source-target records.
    pub source_targets: Vec<SignatureSource>,
    /// Every `load` of a binary extension, in document order. The analyser
    /// reads none of them; the issue report lists them.
    pub load_targets: Vec<LoadTarget>,
    /// Every path-constant fact the document's load-time surface records —
    /// top-level `set`s, and `variable`/`set` writes inside literal
    /// `namespace eval` bodies — in document order, values **unfolded**
    /// ([`crate::auto_path_eval::constant_path_assignments`]).
    ///
    /// Recorded raw rather than folded because folding the
    /// `[file dirname [info script]]` idiom needs the document's own
    /// filesystem path, which the analyser deliberately does not know — the
    /// same text must analyse identically wherever the file lives.  Consumers
    /// that know the path (the source-graph edge resolver, `auto_path`
    /// folding) chain-fold these with
    /// [`crate::auto_path_eval::fold_constant_assignments`], which also owns
    /// the multi-write poisoning rule.
    pub path_constant_assignments: Vec<crate::auto_path_eval::PathConstantWrite>,
    /// Command-alias records keyed by qualified alias name.
    pub command_aliases: HashMap<String, SignatureCommandAlias>,
    /// Byte offset of the `interp alias` command token that established each
    /// [`Self::command_aliases`] entry, keyed the same way (by qualified
    /// alias name) — lets a consumer such as
    /// [`Self::offset_is_inside_any_definition_body`] tell an alias declared
    /// inside a proc/class body (conditional — exists only while that
    /// enclosing definition is running) apart from a top-level one
    /// (unconditional).
    pub alias_offsets: HashMap<String, u32>,
    /// Every `interp alias` that made each name, in source order;
    /// [`Self::alias_offsets`] has only the last (#3196).
    pub alias_history: HashMap<String, Vec<u32>>,
    /// Static `rename OLD NEW` records: `new_qname → old_qname`. `NEW`
    /// resolves to whatever `OLD` denoted (unchanged) — see
    /// [`super::state::Analyser::renamed_commands`] for why a dynamic
    /// rename is deliberately absent here. `OLD`'s own token is recorded
    /// as an ordinary [`SignatureCommandInvocation`] (`command_invocations`)
    /// instead of a dedicated span map here — it is a first-class reference
    /// to the command it names, exactly like `info body PROC` — so
    /// find-references / go-to-definition / rename reach it through the
    /// same path as any other reference, covering a deleting `rename OLD
    /// {}` too.
    pub renamed_commands: HashMap<String, String>,
    /// Byte offset of the `rename` command token that established each
    /// [`Self::renamed_commands`] entry, keyed the same way (by qualified
    /// `NEW` name) — the `rename` analogue of [`Self::alias_offsets`], for
    /// the same "declared inside a proc/class body" nested-link check.
    pub rename_offsets: HashMap<String, u32>,
    /// Object copies made by `oo::copy SRC DST` (registry
    /// `ObjectDispatchTransition::Copy`), keyed by the qualified `DST`
    /// command: the written `SRC` and the offset of the copying command. A
    /// copied class carries `SRC`'s methods as they stood at the copy, so an
    /// instance made through `DST` dispatches to `SRC`'s declarations.
    pub object_copies: HashMap<String, (String, u32)>,
    /// Static `namespace ensemble create -map {sub target …}` /
    /// `-subcommands {a b …}` records: outer key is the ensemble's own
    /// resolved, qualified invocable name (`::widget`) — the same identity
    /// `ensemble_namespaces`/ `Analyser::ensemble_namespaces` already uses;
    /// inner key is the subcommand exactly as written (`make`); inner value
    /// is the target's resolved qualified command name (`::widget::Make`).
    /// A nested table, not a flat `command_aliases`-shaped one, because an
    /// ensemble subcommand is never independently callable the way an alias
    /// name is (only the pair `widget make` dispatches), and two different
    /// ensembles may share a subcommand spelling. Lets `definition`/`hover`/
    /// `references` in `tcl-lsp-core` resolve `widget make` to `::widget::Make`
    /// the same way they already resolve an alias name
    /// to its target. Only ever populated from a *literal* `-map`/
    /// `-subcommands` list — a dynamic value (`-map $var`) leaves the
    /// ensemble's entry absent entirely, so a lookup against it correctly
    /// abstains rather than guessing.
    ///
    /// Each entry carries the **provenance** of its mapping
    /// ([`EnsembleSubcommandTarget::provenance`]) — `-map` binds
    /// an arbitrary key to a target, `-subcommands` derives the target from
    /// the name — because a consumer that rewrites the subcommand word
    /// (rename) is only correct for one of the two.
    pub ensemble_subcommand_targets: HashMap<String, HashMap<String, EnsembleSubcommandTarget>>,
    /// Every `namespace ensemble create|configure` that settles where an
    /// ensemble's subcommands come from, in source order. Folded for one call
    /// by [`super::ensemble_dispatch::DispatchTable`];
    /// [`Self::ensemble_subcommand_targets`] is the same log read at the end
    /// of the document.
    pub ensembles: Vec<EnsembleRecord>,
    /// Calls an ensemble of another document may dispatch.
    pub open_ensemble_dispatches: Vec<crate::signature_scan::types::OpenEnsembleDispatch>,
    /// Resolved command names of ensembles this file configured with
    /// `namespace ensemble … -prefixes 0`, which turns off the
    /// `Tcl_GetIndexFromObj` prefix matching every other ensemble has.
    ///
    /// Consulted by the abbreviation machinery (W145 and the formatter's
    /// expansion) so an abbreviation on such an ensemble is never reported
    /// ambiguous or rewritten, and by
    /// [`Self::resolve_ensemble_subcommand`] so navigation does not follow
    /// an abbreviation the ensemble would refuse.
    pub prefixless_ensembles: std::collections::HashSet<String>,
    /// How many `-parameters` each ensemble this file creates or configures
    /// takes before its subcommand word. `None` when that cannot be told.
    pub ensemble_parameters: HashMap<String, Option<u32>>,
    /// Namespace import records.
    pub namespace_imports: Vec<SignatureNamespaceImport>,
    /// Namespace `forget` records — the removal half of the import edge's
    /// ordered lifecycle log. See
    /// [`SignatureNamespaceForget`] for the oracle: an import installs an
    /// alias, `namespace forget` takes it away again, and a bare call after
    /// the forget is `invalid command name`. Consumed together with
    /// [`Self::namespace_imports`] by
    /// `tcl_lsp_core::namespace_import::alias_live_at`, under the same
    /// order gate ([`super::indirection::in_effect`]) the export snapshot
    /// and the `rename` / `interp alias` timeline already use.
    pub namespace_forgets: Vec<SignatureNamespaceForget>,
    /// Byte offset of the statement that **destroyed** each qualified command
    /// — `rename OLD {}` and `interp alias {} NAME {}`, the two forms that
    /// delete the command *object* rather than move it.
    ///
    /// A destruction is a lifecycle event on every `namespace import` edge
    /// pointing at the command: the alias holds the object, so destroying it
    /// kills the alias too (oracle tclsh 8.6.14 / 9.0.4 — with `::dst::p`
    /// imported from `::src::p`, `rename ::src::p {}` makes `::dst::p` an
    /// `invalid command name` and empties `info commands ::dst::*`).
    ///
    /// A **rename** is deliberately absent, which is why this is not
    /// [`super::state::Analyser::deleted_commands`] (whose "`OLD` is no
    /// longer callable under that name" meaning covers both forms, because
    /// that is what its W123 / arity consumers ask). `rename ::src::p
    /// ::src::pp` keeps `::dst::p` working and merely moves the origin
    /// (`namespace origin ::dst::p` → `::src::pp`) — the same
    /// rename-captures-object-identity rule
    /// [`super::indirection`] already models.
    ///
    /// Only straight-line (non-conditional) **load-level** destructions are
    /// recorded: one written inside a proc/class body runs at call time, when
    /// and if that definition is invoked, and a consumer that revoked an alias
    /// on it would drop a genuinely-live command
    /// ([`super::state::Analyser::publish_load_level_destructions`]).
    pub destroyed_commands: HashMap<String, u32>,
    /// Every load-level offset at which a qualified command name stopped
    /// being callable, in source order: `rename OLD {}`, `rename OLD NEW`
    /// (for `OLD`) and a destroying `interp alias {} NAME {}`. Unlike
    /// [`Self::destroyed_commands`] a name deleted, re-established and
    /// deleted again keeps both offsets, so a call between a deletion and
    /// the later re-establishment still finds the name gone (#973).
    pub retired_commands: HashMap<String, Vec<u32>>,
    /// Every namespace a load-level `namespace delete` destroyed, with the
    /// offset it ran at. Its commands go with it, and so do the imports of
    /// them in other namespaces.
    pub deleted_namespaces: Vec<(String, u32)>,
    /// Namespace `export` records — see [`SignatureNamespaceExport`] for why
    /// they exist (gating wildcard-import bareword resolution).
    pub namespace_exports: Vec<SignatureNamespaceExport>,
    /// Recorded `namespace path {…}` declarations, keyed by the declaring
    /// namespace's fully-qualified name (`::` for global).  Each entry is the
    /// path list *as written*; a relative entry roots against the declaring
    /// namespace.  Consumed by command resolution so a bare call reaches a proc
    /// on the namespace path before falling through to global.
    pub namespace_paths: HashMap<String, Vec<String>>,
    /// Namespace path writes used to resolve positioned factory and receiver calls.
    pub namespace_path_history: NamespacePathHistory,
    /// Spans of `namespace path` list words the analyser **could not** read
    /// statically — `namespace path $paths`, `namespace path "$ns ::a"` — in
    /// source order.
    ///
    /// [`Self::namespace_paths`] records only the resolvable declarations, so
    /// its absence cannot tell "this document declares no path" from "this
    /// document declares one whose entries are unknowable". A post-analysis
    /// consumer that must be exhaustive about namespace occurrences — the
    /// namespace rename tier, which rewrites each literal entry through the
    /// per-element [`NamespaceRef`] rows — needs the difference: an entry it
    /// cannot see is an entry it cannot rewrite.
    ///
    /// A *braced* word is not dynamic: braces suppress substitution, so
    /// `namespace path {::$ns ::a}` names a namespace literally called
    /// `::$ns` and is recorded as an ordinary literal path.
    pub namespace_path_computed: Vec<Span>,
    /// `auto_path` mutations (``lappend auto_path …`` / ``set auto_path …``).
    pub auto_path_entries: Vec<AutoPathEntry>,
    /// Namespace-qualified variable occurrences, in source order — see
    /// [`QualifiedVarRef`].  The cross-document variable reference set is
    /// built from these; an unqualified occurrence is never recorded.
    pub qualified_var_refs: Vec<QualifiedVarRef>,
    /// Words naming a **namespace**, in source order — see [`NamespaceRef`].
    /// Both the declaring `namespace eval` name tokens (`declares: true`) and
    /// every other spelling of the same namespace, so go-to-definition /
    /// hover / find-references treat a namespace as a first-class symbol.
    pub namespace_refs: Vec<NamespaceRef>,
    /// Variable-name argument words computed at run time, in source order —
    /// see [`DynamicVariableNameSite`].  The per-site provenance a
    /// post-analysis consumer needs to ask what a `$n` in a name position can
    /// actually spell.
    pub dynamic_variable_names: Vec<DynamicVariableNameSite>,
    /// Byte spans where command resolution is pinned to a namespace by
    /// runtime context rather than lexical nesting:
    /// `apply {{params} body ns}` runs `body` in `ns`, not the namespace
    /// the lambda is lexically written inside. Each entry is `(body_span,
    /// "::"-qualified namespace)`; consulted by `tcl-lsp-core`'s
    /// `innermost_namespace_at` *before* the ordinary lexical scope-chain
    /// walk, since the `Scope` subtree `handle_apply_command` builds for
    /// `ns` is rooted under freshly-constructed, `body_span`-less
    /// namespace wrapper nodes (`per_item::reconstruct_proc_scope`) that
    /// the walk's span-containment descent can never reach.
    pub namespace_overrides: Vec<(Span, String)>,
    /// Inline ``# stub: NAME ARGS BODY`` directive captures.
    pub stub_commands: Vec<StubCommandDef>,
    /// Inline ``# stub-expr: NAME ARGS`` directive captures.
    pub stub_expr_defs: Vec<StubExprDef>,
    /// `regexp` / `regsub` / `switch -regexp` literal patterns.
    pub regex_patterns: Vec<RegexPattern>,
    /// Per-line ``# noqa: CODE`` suppression map; the ``-1``
    /// sentinel carries top-of-file ``# tcl-lsp: disable=CODE``
    /// directives applying file-wide.
    pub suppressed_lines: HashMap<i32, std::collections::HashSet<String>>,
    /// Analysis result from a user-defined ``unknown`` proc, when
    /// one was seen.  ``None`` when the document didn't define
    /// one (the W123 emitter then runs unconditionally).
    pub unknown_proc_info: Option<UnknownProcInfo>,
    /// Instance-variable → class qualified-name map for `TclOO`
    /// objects.  Populated by a syntactic scan for
    /// ``set VAR [CLASS new …]`` / ``set VAR [CLASS create …]``
    /// and ``CLASS create VAR …`` patterns where ``CLASS`` is a
    /// user-defined class in [`Self::all_classes`].  Lets the
    /// LSP providers resolve ``$obj method`` call sites to the
    /// object's class.  Best-effort and not flow-sensitive — the
    /// last assignment wins, matching the global-by-var-name
    /// shape the W308 emitter already uses.
    pub instance_classes: HashMap<String, String>,
    /// Owner-attributed object-handle provenance from the compilation unit's
    /// VTA-lite lattice ([`crate::object_types::object_handle_facts`]) — the
    /// carrier the object-handle unification is built on.
    ///
    /// **Contract.** Best-effort, exactly like [`Self::instance_classes`]: an
    /// absent key means *no evidence was found in this document*, never *proof
    /// that the name holds no object*.  An empty value (the default) is what
    /// every CU-less analysis path produces, so a consumer must degrade to its
    /// pre-lattice behaviour rather than concluding anything from emptiness.
    ///
    /// **Which map to read.**  `by_scope` is keyed by the owning unit and is
    /// the *narrow* map: it never merges a `chart` in one proc with a `chart`
    /// in another.  That holds through the *propagation*, not just the keying —
    /// every variable read an edge resolves is resolved in the reading unit's
    /// own scope (or its class, for an instance variable), so one proc's
    /// binding can never reach another's same-named local and leave a false
    /// singleton behind.  `any_scope` is the union across every scope and is
    /// the *wide* map — deliberately imprecise, and unchanged.  So:
    ///
    /// | consumer | map | why |
    /// |---|---|---|
    /// | edits (rename), find-references | `by_scope` only | widening here rewrites an unrelated variable — a wrong edit, not a missed one |
    /// | navigation (definition, type-definition), hover | `by_scope`, then `any_scope` labelled as a guess | a wrong jump is recoverable; a missing one is not |
    /// | semantic tokens / highlighting | either | colour-only, so the union's imprecision is harmless |
    /// | "provably a *different* class, so refuse/skip" gates | `by_scope` singletons only | widening turns an abstention into a false certainty, which silences a refusal that protects the user |
    ///
    /// Populated once per analysis, from the same `CompilationUnit` the
    /// CFG/SSA diagnostics ride on (`analyser/diagnostics.rs`); no other
    /// producer writes it and the per-item incremental path inherits it from
    /// the shell, so there is nothing to merge per grafted body.
    pub object_handle_facts: crate::object_types::ObjectHandleFacts,
    /// Simple names of instance commands created by a `CLASS create NAME …`
    /// construct — both when `CLASS` is a known user class *and* when it is an
    /// unresolved (external-package) command whose `create NAME` idiom clearly
    /// binds a new object command.  A `create NAME` call names a command, so
    /// later `NAME method` dispatch — and `$var method` where `var` provably
    /// holds one of these names — must not be flagged as an unknown command
    /// (W123) or a stray non-literal command word (W307).
    pub created_instance_commands: std::collections::HashSet<String>,
    /// **Namespace-qualified** object-command bindings — one record per
    /// `CLASS create NAME` site whose `CLASS` resolves to a user class.
    ///
    /// `created_instance_commands` above keeps only the bare name as written,
    /// which is namespace-blind: `::a::Factory create rex` and `::b::Widget
    /// create rex` are two *different* commands (tclsh 9.0.4 / 8.6.16 both run
    /// `rex make` inside `::a` against `::a::rex` and inside `::b` against
    /// `::b::rex`, and both object commands coexist), but a bare-name set
    /// cannot tell them apart — so find-references and rename cross-linked the
    /// two, and a rename of one class's method would rewrite the other's call
    /// site.
    ///
    /// Each record carries the qualified command name, the creating class and
    /// the creation offset. The offset orders a creation against a procedure
    /// declaration at the same command name. The vector also preserves distinct
    /// creations by different classes at the same qualified name, which the
    /// rename safety gate treats as ambiguous.
    pub instance_command_bindings: Vec<InstanceCommandBinding>,
    /// Qualified names and creation offsets of the commands that a registry
    /// factory or an unknown class creates, which have no user class for
    /// [`Self::instance_command_bindings`].
    #[doc(hidden)]
    pub created_command_sites: std::collections::BTreeSet<(String, u32)>,
    /// Positions of straight-line procedure or alias installations that can
    /// destroy a class command previously occupying the same slot.
    #[doc(hidden)]
    pub command_replacements: HashMap<String, Vec<u32>>,
    /// Names dropped from [`Self::instance_classes`] because a *registry*
    /// object-factory binding (Tk widget path, tcllib naming factory) saw
    /// the same name bound to two different classes somewhere in the file
    /// — e.g. `.t` created as both a `ttk::treeview` and a `listbox` in two
    /// different procs. `instance_classes` itself stays last-write-wins for
    /// every other producer (its long-documented, best-effort contract);
    /// this set exists only so a consumer that needs a *sound* answer
    /// (`widget_command.rs`'s W001/E002/E003) can tell "no
    /// binding" apart from "binding, but two different ones, so
    /// unknowable" and abstain on the latter rather than trust whichever
    /// write happened to run last.  Populated only by
    /// `Analyser::record_registry_factory_instance`'s two registry-driven
    /// binding sites, not by the `TclOO` user-class paths in
    /// `record_instance_creation`.
    pub ambiguous_instance_names: std::collections::HashSet<String>,
    /// Per-object method declarations added by
    /// `oo::objdefine $obj { method … }` (or its inline form), keyed by the
    /// object variable's simple name (`$obj` / `${obj}` / bare `obj` all key
    /// as `obj`).  `TclOO` layers a per-object method *ahead* of the object's
    /// class methods, so `$obj m` navigation resolves the per-object override
    /// recorded here before falling back to the class.  The method **bodies**
    /// are walked into the scope tree at analysis time (so in-body diagnostics
    /// and variable/command resolution work); this map carries each
    /// declaration plus its `oo::objdefine` **site offset**, so a consumer
    /// keys the record by the receiver's *binding identity* — the scope
    /// declaring the variable — never by the textual tail alone (two
    /// unrelated locals both named `o` in different procs are different
    /// objects).
    pub object_methods: HashMap<String, Vec<ObjectMethodDef>>,
    /// Folded per-object member state, keyed like [`Self::object_methods`]
    /// (receiver variable simple name, plus the resolved object name when the
    /// receiver word folds to a constant), one entry per distinct receiver
    /// **binding** — see [`ObjectMemberState`].
    pub object_member_state: HashMap<String, Vec<ObjectMemberState>>,
    /// Call sites of unresolved (unknown) commands — `(span, bare name)`, the
    /// same set the W123 diagnostic is emitted for, but recorded **regardless of
    /// whether W123 is disabled** (only the *diagnostic* honours the toggle).
    /// Cross-file resolution keys its arity check off this, so disabling W123 does
    /// not also silence the cross-file arity error.  Empty when the W123 emitter's
    /// knowability gates fire (e.g. a dynamic `package require` / `unknown` proc).
    pub unresolved_command_sites: Vec<(Span, String)>,
    /// Call sites of commands disabled in the active dialect — `(span, name)`,
    /// the span the W002 diagnostic is raised at (the command head, or head
    /// through subcommand word) — that no same-document definition answers.
    /// Recorded **regardless of whether W002 is disabled**, so a cross-file
    /// consumer settles the call against the workspace and drops the W002 a
    /// sibling document's proc answers. Distinct from
    /// [`Self::unresolved_command_sites`], whose meaning is W123's.
    pub disabled_command_sites: Vec<(Span, String)>,
    /// Lexical regions whose body runs in a scoped command environment
    /// (`report::defstyle` style scripts, …).  The W123 unknown-command pass
    /// treats a bare head inside one of these regions as known when it resolves
    /// against the region's [`ScopedBodyRegion::env`]; the LSP hover /
    /// completion providers read them to surface the scoped command set.  Empty
    /// for documents with no scoped-body commands.
    pub scoped_command_regions: Vec<ScopedBodyRegion>,
    /// Names introduced by a scoped-body definer command whose environment sets
    /// `include_sibling_definitions` — keyed by the environment name.  A
    /// `report::defstyle simpletable …` records `"simpletable"` under
    /// `"report style definition"`, so a later style body calling `simpletable`
    /// resolves instead of drawing a W123.
    pub scoped_sibling_defs: HashMap<&'static str, std::collections::HashSet<String>>,
    /// Memoised class hierarchy — see [`HierarchyCache`].  Not part of the
    /// analysis output; built on first [`Self::class_hierarchy`] call.  The
    /// inner cache is opaque (its `OnceLock` is private), so this being
    /// `pub` only preserves functional-update construction
    /// (`..Default::default()`); it can't be populated from outside.
    pub hierarchy_cache: HierarchyCache,
    /// The dialect this document was analysed under (`"tcl9.0"`,
    /// `"tcl8.6"`, `"f5-irules"`, …) — whatever string the caller passed to
    /// [`super::Analyser::analyse`].  Carried on the result so downstream
    /// consumers (the LSP variable-resolution path, completion) can apply
    /// *version-dependent* semantics — e.g. the TIP 278 namespace-scope
    /// global fallback ([`Self::ns_var_global_fallback`]) — without
    /// re-detecting the dialect.  Empty for a default-constructed result.
    pub dialect: String,
    /// Session library-version overrides used for this analysis. Downstream
    /// providers use the same keyed BIG-IP/tool floors as diagnostics.
    pub library_versions: tcl_dialect::LibraryVersionOverrides,
}

/// The namespace of the qualified name `class_q`, empty for the global one.
fn namespace_of(class_q: &str) -> &str {
    class_q
        .rsplit_once("::")
        .map_or("", |(namespace, _)| namespace)
}

/// The qualified name `class_q` and every spelling of it without its leading
/// namespaces.
fn relative_spellings(class_q: &str) -> impl Iterator<Item = &str> {
    std::iter::once(class_q).chain(
        class_q
            .match_indices("::")
            .map(|(at, _)| &class_q[at + 2..]),
    )
}

impl AnalysisResult {
    /// The definition-body grammar governing `class_q`'s definer family.
    ///
    /// A registry metaclass (`oo::class`, `snit::type`) carries the grammar
    /// on its own spec.  A **user** metaclass has no spec, so the grammar is
    /// the registry metaclass at the root of its superclass chain — recorded
    /// on the factory when the metaclass was written, which is the only place
    /// it is provable.
    #[must_use]
    pub fn class_definer_grammar(
        &self,
        registry: &tcl_registry::CommandRegistry,
        class_q: &str,
    ) -> Option<&'static tcl_registry::definer::DefinitionBodyGrammar> {
        let grammar = |command: &str| registry.get(command).and_then(|spec| spec.definition_body);
        let class = self.all_classes.get(class_q)?;
        if let Some(found) = grammar(&class.metaclass) {
            return Some(found);
        }
        grammar(
            &self
                .metaclass_def(class_q)?
                .factory
                .as_ref()?
                .root_metaclass,
        )
    }

    /// The recorded `ClassDef` of `class_q`'s metaclass, when the metaclass
    /// is itself a class this document knows.
    ///
    /// Resolved through the shared owner-aware class-name resolver, so a
    /// bare metaclass word resolves exactly as a `superclass` word in the
    /// same position would — and abstains on an ambiguous tail rather than
    /// picking one.
    #[must_use]
    pub fn metaclass_def(&self, class_q: &str) -> Option<&ClassDef> {
        let class = self.all_classes.get(class_q)?;
        let tail_index = super::class_hierarchy::build_tail_index(self.all_classes.keys());
        let resolved = super::class_hierarchy::resolve_class_name(
            &class.metaclass,
            class_q,
            |candidate| self.all_classes.contains_key(candidate),
            &tail_index,
        )?;
        self.all_classes.get(&resolved)
    }

    /// The manufacturer descriptor `word` names on known class `class_q`'s
    /// command, when ordinary external dispatch reaches it. Family
    /// membership, visibility, and the class's own `self export` /
    /// `self unexport` changes are all data-driven; callers use the returned
    /// layout for name and constructor argument positions.
    ///
    /// `None` as well when the class object itself may answer `word` first
    /// ([`Self::class_object_may_answer`]): `Kid new` then runs that method,
    /// and nothing proves it returns a `Kid`.
    #[must_use]
    pub fn class_manufacturer_method(
        &self,
        registry: &tcl_registry::CommandRegistry,
        class_q: &str,
        word: &str,
    ) -> Option<&'static tcl_registry::definer::ManufacturerMethod> {
        let method = self
            .class_definer_grammar(registry, class_q)?
            .manufacturer(word)?;
        let Some(class) = self.all_classes.get(class_q) else {
            return (method.visibility == tcl_registry::definer::MemberVisibility::Exported)
                .then_some(method);
        };
        (!class.class_unexports.contains(word)
            && !self
                .object_states_of(class)
                .any(|state| state.unexports.contains(word))
            && (method.visibility == tcl_registry::definer::MemberVisibility::Exported
                || class.class_exports.contains(word))
            && !self.class_object_may_answer(class, word))
        .then_some(method)
    }

    /// Whether a method on `class`'s own object may take a `class word …`
    /// call before the family's manufacturer does. `TclOO` looks in the
    /// object's own methods, then its mixins and filters, then its class
    /// (the metaclass) chain. tclsh 8.6.18, 9.0.5 and 9.1.0 run `Actual`'s
    /// method from `[Kid new] greet` for each of these on `Kid`:
    ///
    /// ```tcl
    /// self method new {} { return [Actual new] }      ;# or an inherited classmethod
    /// oo::objdefine Kid method new {} { return [Actual new] }
    /// self mixin M        ;# M has `method new`
    /// self { method swap args { return [Actual new] }; filter swap }
    /// Meta create Kid {…} ;# Meta has `method new`, or a mixin or filter
    /// ```
    ///
    /// A `self method` on a superclass is not inherited and does not count.
    /// Mixins and filters are not read, so any class-side one counts, and so
    /// does any instance-side one in the metaclass's chain.
    #[must_use]
    pub fn class_object_may_answer(&self, class: &ClassDef, word: &str) -> bool {
        !class.class_filters.is_empty()
            || !class.class_object_relations.is_empty()
            || class.class_forwards.iter().any(|name| name == word)
            || self
                .object_states_of(class)
                .any(|state| self.object_state_may_answer(state, class, word))
            || self.class_chain_any(class, |provider, own| {
                provider
                    .class_methods
                    .get(word)
                    .is_some_and(|method| own || !method.is_self_method)
            })
            || self.object_methods_named(&class.qualified_name, word)
            || self
                .metaclass_def(&class.qualified_name)
                .is_some_and(|meta| {
                    self.metaclass_chain_declares_method(meta, word)
                        || self.class_chain_any(meta, |provider, _| {
                            !provider.mixins.is_empty() || !provider.filters.is_empty()
                        })
                })
    }

    /// Whether members of `class`'s object that `state` does not name may
    /// answer `word`.
    fn object_state_may_answer(
        &self,
        state: &ObjectMemberState,
        class: &ClassDef,
        word: &str,
    ) -> bool {
        let namespace = namespace_of(&class.qualified_name);
        state.members_unread && !self.known_mixins_lack(state, namespace, &[word])
    }

    /// Whether only mixins make `state` unread, and all their methods are
    /// known and none has or exports one of `words`. Their names are looked up from
    /// `namespace`.
    #[must_use]
    pub fn known_mixins_lack(
        &self,
        state: &ObjectMemberState,
        namespace: &str,
        words: &[&str],
    ) -> bool {
        let known = |name: &str, namespace: &str| -> Vec<&ClassDef> {
            crate::naming::bareword_resolution_candidates(namespace, name)
                .iter()
                .filter_map(|name| self.all_classes.get(name))
                .collect()
        };
        let lacks_words = |mixin: &ClassDef| {
            !self.class_chain_any(mixin, |provider, _| {
                let namespace = namespace_of(&provider.qualified_name);
                (words.iter()).any(|&word| {
                    provider.methods.contains_key(word) || provider.exports.contains(word)
                }) || provider.member_set_incomplete
                    || provider.inheritance_unknown
                    || provider.via_define
                    || !provider.mixins.is_empty()
                    || !provider.filters.is_empty()
                    || (provider.superclasses.iter()).any(|name| known(name, namespace).is_empty())
            })
        };
        !state.members_computed
            && !state.conditional
            && !self.all_classes.values().any(ClassDef::is_computed)
            && state.mixins.iter().all(|name| {
                let classes = known(name, namespace);
                !classes.is_empty() && classes.into_iter().all(lacks_words)
            })
    }

    /// The classes whose own object may answer one of their family's
    /// constructor words, so a `[C new]` typed by the class name alone proves
    /// nothing about its result.
    #[must_use]
    pub fn classes_answering_construction(
        &self,
        registry: &tcl_registry::CommandRegistry,
    ) -> HashSet<String> {
        // Reading a class's chain costs a walk over every class, so look for
        // anything that could answer first.
        let construction = |word: &str| registry.is_manufacturer_method(word);
        let possible = self.all_classes.values().any(|class| {
            !class.class_filters.is_empty()
                || !class.class_object_relations.is_empty()
                || class.class_methods.keys().any(|word| construction(word))
                || class.class_forwards.iter().any(|word| construction(word))
                || class.class_unexports.iter().any(|word| construction(word))
                || registry.get(&class.metaclass).is_none()
        }) || self
            .object_methods
            .values()
            .flatten()
            .any(|method| construction(&method.def.name))
            || self.object_member_state.values().flatten().any(|state| {
                state.members_unread || state.unexports.iter().any(|word| construction(word))
            });
        if !possible {
            return HashSet::new();
        }
        self.all_classes
            .iter()
            .filter(|(name, class)| {
                self.class_definer_grammar(registry, name)
                    .is_some_and(|grammar| {
                        grammar.manufacturers.iter().any(|method| {
                            self.class_object_may_answer(class, method.keyword)
                                || self.unknown_may_answer(class, grammar, method.keyword)
                        })
                    })
            })
            .map(|(name, _)| name.clone())
            .collect()
    }

    /// `class` with what this document's `oo::objdefine` does to the class
    /// object, for the readers of the record in other documents.
    #[must_use]
    pub fn class_with_object_state(&self, class: &ClassDef) -> ClassDef {
        let mut record = class.clone();
        for state in self.object_states_of(class) {
            record
                .class_unexports
                .extend(state.unexports.iter().cloned());
            // The members that were not read may come from a mixin.
            if state.members_unread {
                record
                    .class_object_relations
                    .push(class.qualified_name.clone());
            }
        }
        record
    }

    fn object_states_of<'a>(
        &'a self,
        class: &'a ClassDef,
    ) -> impl Iterator<Item = &'a ObjectMemberState> + 'a {
        relative_spellings(&class.qualified_name)
            .filter_map(|key| self.object_member_state.get(key))
            .flatten()
    }

    /// Whether an `unknown` method on `class`'s own object takes a call to its
    /// unexported constructor `word`.
    fn unknown_may_answer(
        &self,
        class: &ClassDef,
        grammar: &tcl_registry::definer::DefinitionBodyGrammar,
        word: &str,
    ) -> bool {
        let unexported = class.class_unexports.contains(word)
            || self
                .object_states_of(class)
                .any(|state| state.unexports.contains(word));
        unexported
            && grammar
                .unknown_dispatch_method
                .is_some_and(|unknown| self.class_object_may_answer(class, unknown))
    }

    /// Whether `method` is declared as an instance method anywhere in
    /// `meta`'s own superclass chain — the members a **class command**
    /// dispatch really finds, because a class is an instance of its
    /// metaclass.
    #[must_use]
    pub fn metaclass_chain_declares_method(&self, meta: &ClassDef, method: &str) -> bool {
        self.class_chain_any(meta, |class, _| class.methods.contains_key(method))
    }

    /// Whether `test` holds for `start` (with `true`) or any class in its
    /// recorded superclass chain (with `false`). Bounded by the recorded
    /// class count: every class is visited once.
    pub(super) fn class_chain_any(
        &self,
        start: &ClassDef,
        test: impl Fn(&ClassDef, bool) -> bool,
    ) -> bool {
        let tails = super::class_hierarchy::build_tail_index(self.all_classes.keys());
        self.class_chain_any_in(&tails, start, test)
    }

    /// [`Self::class_chain_any`] for a caller that asks about many classes and
    /// so builds the tail index once.
    pub(super) fn class_chain_any_in(
        &self,
        tail_index: &HashMap<String, Vec<String>>,
        start: &ClassDef,
        test: impl Fn(&ClassDef, bool) -> bool,
    ) -> bool {
        let mut visited: HashSet<&str> = HashSet::new();
        let mut queue: Vec<&ClassDef> = vec![start];
        while let Some(class) = queue.pop() {
            if !visited.insert(&class.qualified_name) {
                continue;
            }
            if test(class, class.qualified_name == start.qualified_name) {
                return true;
            }
            for parent in &class.superclasses {
                if let Some(resolved) = super::class_hierarchy::resolve_class_name(
                    parent,
                    &class.qualified_name,
                    |candidate| self.all_classes.contains_key(candidate),
                    tail_index,
                ) && let Some(def) = self.all_classes.get(&resolved)
                {
                    queue.push(def);
                }
            }
        }
        false
    }

    /// Whether an `oo::objdefine` record filed under `class_q` or one of its
    /// relative spellings declares `method`. A relative key may name another
    /// object, which only makes the caller abstain.
    fn object_methods_named(&self, class_q: &str, method: &str) -> bool {
        self.object_methods_filed_under(class_q)
            .any(|record| record.def.name == method)
    }

    /// The `oo::objdefine` records filed under `class_q` or one of its
    /// relative spellings.
    pub fn object_methods_filed_under<'a>(
        &'a self,
        class_q: &'a str,
    ) -> impl Iterator<Item = &'a ObjectMethodDef> + 'a {
        relative_spellings(class_q)
            .filter_map(|key| self.object_methods.get(key))
            .flatten()
    }

    /// Does this document configure the ensemble resolving to `ensemble`
    /// with `namespace ensemble … -prefixes 0`?
    ///
    /// [`Self::prefixless_ensembles`] is keyed by the ensemble's resolved
    /// command name, which callers hold in either spelling depending on how
    /// they got it, so both are tried here rather than at each call site.
    #[must_use]
    pub fn ensemble_refuses_prefixes(&self, ensemble: &str) -> bool {
        self.prefixless_ensembles.contains(ensemble)
            || self
                .prefixless_ensembles
                .contains(&format!("::{}", ensemble.trim_start_matches(':')))
    }

    /// The number of words `ensemble` takes before its subcommand, when it is
    /// known.
    #[must_use]
    pub fn parameters_of_ensemble(&self, ensemble: &str) -> Option<u32> {
        self.ensemble_parameters
            .get(ensemble)
            .copied()
            .unwrap_or(Some(0))
    }

    /// Record that `ensemble` takes `count` words before its subcommand. Two
    /// different counts leave it unknown.
    pub(super) fn record_ensemble_parameters(&mut self, ensemble: String, count: Option<u32>) {
        self.ensemble_parameters
            .entry(ensemble)
            .and_modify(|known| *known = known.filter(|_| *known == count))
            .or_insert(count);
    }

    /// Resolve `sub` against the subcommands recorded for the ensemble
    /// command `ensemble`, the way the ensemble itself would
    /// (`NsEnsembleImplementationCmd`): an exact name first, then — unless
    /// the ensemble was configured `-prefixes 0` — a **unique** prefix.
    ///
    /// The match rule is not re-derived here: it is
    /// [`tcl_cmd_core::ensemble::resolve_subcommand`], the owner the engines
    /// dispatch through, so navigation follows exactly the subcommand real
    /// Tcl would run. An *ambiguous* prefix resolves to nothing and the
    /// caller keeps abstaining — the ensemble would error there, so there is
    /// no target to point at.
    ///
    /// `None` when the ensemble is unknown to this document, its `-map` was
    /// dynamic (nothing is ever recorded for it), or `sub` matches nothing.
    #[must_use]
    pub fn resolve_ensemble_subcommand(
        &self,
        ensemble: &str,
        sub: &str,
    ) -> Option<&EnsembleSubcommandTarget> {
        if self.parameters_of_ensemble(ensemble) != Some(0) {
            return None;
        }
        let subs = self.ensemble_subcommand_targets.get(ensemble)?;
        if let Some(entry) = subs.get(sub) {
            return Some(entry); // the exact-name probe C does first
        }
        // The recorded map is unordered; the scan needs a stable candidate
        // order to call a prefix unique, and C's own table is sorted.
        let mut names: Vec<&str> = subs.keys().map(String::as_str).collect();
        names.sort_unstable();
        let index = tcl_cmd_core::ensemble::resolve_subcommand(
            &names,
            sub.as_bytes(),
            !self.ensemble_refuses_prefixes(ensemble),
        )?;
        subs.get(names[index])
    }

    /// Every **class factory** this document declares, keyed by qualified
    /// name — the slice a host merges into the workspace factory index it
    /// feeds back through
    /// [`Analyser::with_workspace_class_factories`](super::Analyser::with_workspace_class_factories).
    ///
    /// A document that declares no user metaclass — nearly all of them —
    /// contributes an empty map, so the merged index stays empty and every
    /// consuming walk behaves exactly as it did before.
    #[must_use]
    pub fn class_factories(&self) -> ClassFactoryIndex {
        self.all_classes
            .iter()
            .filter_map(|(qname, class)| Some((qname.clone(), class.factory.clone()?)))
            .collect()
    }

    /// The [`ClassHierarchy`](super::class_hierarchy::ClassHierarchy) for
    /// this result's classes, built once and cached.  Prefer this over
    /// calling [`build_class_hierarchy`](super::class_hierarchy::build_class_hierarchy)
    /// directly so hover / completion / definition / rename /
    /// type-hierarchy requests share one MRO computation rather than
    /// rebuilding (and re-cloning `all_classes`) each time.
    #[must_use]
    pub fn class_hierarchy(&self) -> &super::class_hierarchy::ClassHierarchy {
        self.hierarchy_cache
            .0
            .get_or_init(|| super::class_hierarchy::build_class_hierarchy(self.all_classes.clone()))
    }

    /// Whether this document's dialect keeps the TIP 278 namespace-scope
    /// global variable fallback (Tcl 8.x yes, 9.0+ no) — the registry's
    /// [`DialectProfile::namespace_var_global_fallback`](tcl_dialect::DialectProfile::namespace_var_global_fallback)
    /// applied to [`Self::dialect`]. An unresolved dialect answers `false`
    /// (the stricter 9.0 semantics).
    #[must_use]
    pub fn ns_var_global_fallback(&self) -> bool {
        tcl_dialect::DialectProfile::find(&self.dialect)
            .is_some_and(tcl_dialect::DialectProfile::namespace_var_global_fallback)
    }

    /// Whether byte offset `off` falls inside any recorded proc or class
    /// definition body — code there runs at *call* time, not load time, so
    /// anything it declares (a nested `proc`, a `rename`, an alias) exists
    /// only conditionally, when and if the enclosing definition is actually
    /// invoked. Shared by the analyser's own W123 gate
    /// (`registry_name_deleted_before`) and `tcl-lsp-core`'s call-target
    /// resolver (`resolve_called_proc`), so both agree on what "load-time"
    /// means for the same underlying question: a `proc ::set {...}` written
    /// inside another proc's body must not permanently outrank the real
    /// `set` builtin for every call site in the workspace, the same way a
    /// `rename ::set {}` written there must not permanently un-resolve it.
    #[must_use]
    pub fn offset_is_inside_any_definition_body(&self, off: u32) -> bool {
        self.all_procs
            .values()
            .map(|p| p.body_span)
            .chain(self.all_classes.values().map(|c| c.body_span))
            .any(|span| span.start() <= off && off < span.end())
    }

    /// Every declaration of `qualified` in this document, in source order —
    /// the definitions a later same-named `proc` displaced
    /// ([`Self::superseded_procs`]) followed by the winner
    /// ([`Self::all_procs`]).  One element for the overwhelmingly common
    /// single-declaration case.
    pub fn proc_declarations<'a>(
        &'a self,
        qualified: &str,
    ) -> impl DoubleEndedIterator<Item = &'a ProcDef> + 'a {
        self.superseded_procs
            .get(qualified)
            .map_or_default(Vec::as_slice)
            .iter()
            .chain(self.all_procs.get(qualified))
    }

    /// The definition of `qualified` a call at `call_off` actually reaches.
    ///
    /// Order-gated the same way every other command-table fact is
    /// ([`crate::analyser::indirection::in_effect`], which shares the rule):
    /// at load time the latest declaration written before the call wins, and
    /// a call *inside a definition body* additionally sees every declaration
    /// written outside that body, wherever it sits in the file, because the
    /// whole file loads — running every top-level `proc` — before any body
    /// runs.
    ///
    /// That load-before-body shortcut stops at the body's own edge.  A `proc`
    /// written as a statement *of the body now executing* is an ordinary
    /// statement of the running script, so it is gated by offset like any
    /// other, and — having run later than everything the file's load
    /// installed — it outranks them all.  Oracle (tclsh 8.6.14 and 9.0.4) for
    /// `proc outer {} { proc p {} {return one}; p; proc p {a} {…} }`: the bare
    /// `p` between the two returns `one`, and `p X` after them dispatches the
    /// one-parameter definition, while the counterpart
    /// `proc outer {} { later }` / `proc later {} {…}` — declared outside,
    /// after — resolves fine (`LATER`), which is what the shortcut exists for.
    ///
    /// A call that precedes *every* declaration reaches none of them, but the
    /// winner is still returned so a consumer that has its own order gate
    /// (go-to-definition's lenient "show me the declaration anyway") behaves
    /// exactly as it did before redefinitions were tracked.
    ///
    /// Oracle (tclsh 8.6.14 and 9.0.4) for `proc p {} {return first}` / `p` /
    /// `proc p {a} {…}` / `p x`: the first call returns `first`, the second
    /// dispatches the one-parameter definition, and a bare `p` after the
    /// redefinition fails `wrong # args: should be "p a"`.
    #[must_use]
    pub fn proc_def_in_effect_at(&self, qualified: &str, call_off: u32) -> Option<&ProcDef> {
        let winner = self.all_procs.get(qualified)?;
        let Some(earlier) = self.superseded_procs.get(qualified) else {
            return Some(winner);
        };
        let declarations = || earlier.iter().chain(std::iter::once(winner));
        let Some(body) = self.innermost_definition_body_span(call_off) else {
            // Load time: plain textual order.
            return declarations()
                .rfind(|def| def.name_span.start() < call_off)
                .or(Some(winner));
        };
        let in_this_body = |def: &&ProcDef| {
            let at = def.name_span.start();
            body.start() <= at && at < body.end()
        };
        // A declaration this body already executed beats everything the file's
        // load installed; failing that, the last declaration from outside.
        declarations()
            .rfind(|def| in_this_body(def) && def.name_span.start() < call_off)
            .or_else(|| {
                self.proc_def_for_test(qualified, self.enclosing_test_span(call_off)?)
                    .filter(|def| !in_this_body(def))
            })
            .or_else(|| declarations().rfind(|def| !in_this_body(def)))
            .or(Some(winner))
    }

    /// The test case that contains `off`.
    #[must_use]
    pub fn enclosing_test_span(&self, off: u32) -> Option<Span> {
        self.all_defined_symbols
            .iter()
            .filter(|symbol| symbol.kind == tcl_registry::DefinedSymbolKind::Test)
            .map(|symbol| symbol.full_span)
            .filter(|span| span.start() <= off && off < span.end())
            .min_by_key(|span| span.end() - span.start())
    }

    /// The declaration of `qualified` that a procedure or method body inside
    /// `test` reaches. A test runs where the file's load reaches it: its own
    /// declaration comes first, then the last one before it. One made by a
    /// later test does not exist yet.
    #[must_use]
    pub fn proc_def_for_test(&self, qualified: &str, test: Span) -> Option<&ProcDef> {
        let at = |def: &&ProcDef| def.name_span.start();
        self.proc_declarations(qualified)
            .rfind(|def| test.start() <= at(def) && at(def) < test.end())
            .or_else(|| {
                self.proc_declarations(qualified)
                    .rfind(|def| at(def) < test.start())
            })
            .or_else(|| {
                self.proc_declarations(qualified)
                    .rfind(|def| self.enclosing_test_span(at(def)).is_none())
            })
    }

    /// The factory-made procedure ([`Self::materialised_procs`]) that a call to
    /// `qualified` at `call_off` reaches: at load time the last one made before
    /// the call, in a procedure body the last one made.
    #[must_use]
    pub fn materialised_proc_at(&self, qualified: &str, call_off: u32) -> Option<&ProcDef> {
        let deferred = self.offset_is_inside_any_definition_body(call_off);
        self.materialised_procs
            .iter()
            .filter(|made| made.qualified_name == qualified)
            .rfind(|made| deferred || made.name_span.end() <= call_off)
    }

    /// The body span of the *innermost* recorded proc or class definition
    /// containing `off` — the body that is actually executing when the
    /// statement at `off` runs — or `None` at load-time (top level).
    ///
    /// The span form of [`Self::enclosing_definition_qualified_name`], for the
    /// order-gating rules that need to ask "is this other statement part of
    /// the *same* running body, or did it already run at load time?" —
    /// [`Self::proc_def_in_effect_at`] and
    /// [`crate::analyser::indirection::in_effect`].
    #[must_use]
    pub fn innermost_definition_body_span(&self, off: u32) -> Option<Span> {
        self.all_procs
            .values()
            .map(|p| p.body_span)
            .chain(self.all_classes.values().map(|c| c.body_span))
            .filter(|span| span.start() <= off && off < span.end())
            .min_by_key(|span| span.end() - span.start())
    }

    /// The qualified name of the *innermost* recorded proc or class
    /// definition whose body contains offset `off`, or `None` when `off`
    /// isn't inside any recorded definition body.  Bodies can nest (a
    /// `proc` written inside another proc's or a class's body), so this
    /// picks the smallest enclosing span rather than an arbitrary match —
    /// the definition whose body most tightly wraps `off` is the one that
    /// actually runs when the call at `off` executes.
    #[must_use]
    pub fn enclosing_definition_qualified_name(&self, off: u32) -> Option<&str> {
        self.all_procs
            .values()
            .map(|p| (p.qualified_name.as_str(), p.body_span))
            .chain(
                self.all_classes
                    .values()
                    .map(|c| (c.qualified_name.as_str(), c.body_span)),
            )
            .filter(|(_, span)| span.start() <= off && off < span.end())
            .min_by_key(|(_, span)| span.end() - span.start())
            .map(|(qn, _)| qn)
    }
}

/// `package provide NAME ?VERSION?` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageProvide {
    /// Provided package name.
    pub name: String,
    /// Version string when present.
    pub version: Option<String>,
    /// Span of the originating ``package`` token.
    pub range: Span,
    /// ``true`` when the call is inside a guarded branch (an
    /// ``if``/``elseif``/``else`` body, a ``catch`` script, or a
    /// ``try``/``on``/``trap``/``finally`` clause), matching
    /// [`SignaturePackageRequire::conditional`].
    ///
    /// The shim idiom makes this load-bearing: tcllib's
    /// ``doctools2idx/import_json.tcl`` writes ``package provide dict 1``
    /// inside ``if {[package vcompare …] < 0} { if {[catch {package
    /// require dict}]} { … } }`` — a fake ``dict`` package supplied only
    /// on an old interpreter.  Reading that as "this document provides
    /// ``dict``" would name the wrong file as a package's provider on
    /// every other interpreter.
    pub conditional: bool,
}

/// `package ifneeded NAME VERSION ?SCRIPT?` record.
///
/// The script argument is deliberately **not** kept.  It is evaluated later,
/// in the global namespace, by whichever `package require` first needs this
/// version, and it may do anything at all — `source` one file, `load` a shared
/// library, branch on the platform, or provide the package inline.  A consumer
/// asking "which statements does a `package require NAME` run?" therefore
/// cannot answer it from here; what this record supplies is the *fact that the
/// question is open*, which is exactly the abstention a package-derived load
/// order needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageIfneeded {
    /// Package the load script is registered for.
    pub name: String,
    /// Version the script is registered for.
    pub version: String,
    /// Span of the originating ``package`` token.
    pub range: Span,
}

/// One **namespace-qualified** variable occurrence — a read or a write whose
/// *written* name carries a `::` qualifier (`$::tomato::helper::TolEquals`,
/// `set app::colors::palette …`).
///
/// Recorded regardless of whether the named cell is declared in this document,
/// which is exactly what makes it useful: the declaring `namespace eval NS {
/// variable v }` routinely lives in a sibling file, so the occurrence resolves
/// to nothing locally and leaves no trace in the scope tree
/// ([`Scope::variables`] / [`VarDef::references`] only ever record a *resolved*
/// use).  The workspace index lifts these into the cross-document variable
/// reference set.
///
/// Deliberately **qualified-only**: an unqualified `$v` names whichever cell
/// the local scope chain supplies, which is a per-document question, so
/// indexing those would be whole-program variable indexing with no
/// statically-sound cross-file meaning.  A qualified name, by contrast, names
/// one cell in one namespace no matter where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualifiedVarRef {
    /// The `::`-rooted cell the occurrence names (`::tomato::helper::TolEquals`),
    /// resolved against the occurrence's own namespace for a relative
    /// qualifier (`app::colors::palette` at global scope → `::app::colors::palette`).
    pub qualified_name: String,
    /// Byte span of the name token as written.
    pub span: Span,
}

/// One occurrence of a word that **names a namespace** — every argument the
/// registry marks [`tcl_registry::ArgRole::NamespaceName`] (`namespace
/// children ::tomato`, `namespace exists ns`, `namespace delete ::a ::b`,
/// `namespace eval NS body`, `namespace inscope NS script`, `namespace upvar
/// NS v local`).
///
/// The namespace analogue of [`QualifiedVarRef`], and it exists for the same
/// reason: the declaring `namespace eval` block routinely lives elsewhere —
/// another block in the same file, or a sibling document — so the occurrence
/// leaves no trace in the scope tree, which only records a namespace as a
/// *container* ([`Scope`] with [`ScopeKind::Namespace`]) and never as a
/// referenceable symbol.
///
/// Unlike the variable table this one records **relative** names too, because
/// there is nothing per-document about them: a namespace word roots against
/// the command-resolution namespace in effect at the occurrence, and that
/// namespace is a lexical fact this document already knows. Pinned on tclsh
/// 9.0.4 and 8.6.16, byte-identically: inside `namespace eval ::outer`,
/// `namespace exists inner` answers `1` for `::outer::inner` while the same
/// words at global scope answer `0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamespaceRef {
    /// The `::`-rooted namespace the occurrence names, with a relative
    /// spelling already rooted against the occurrence's own namespace.
    pub qualified_name: String,
    /// Byte span of the name token as written.
    pub span: Span,
    /// `true` when this occurrence is also a **declaring** site — the name
    /// word of a [`tcl_registry::Traits::DECLARES_NAMESPACE`] command
    /// (`namespace eval`).  Go-to-definition answers with these; the
    /// reference set is everything else.
    pub declares: bool,
}

/// One variable-name argument whose word is **computed at run time** — a
/// registry [`tcl_registry::ArgRole::VarWrite`] / [`tcl_registry::ArgRole::VarRead`]
/// / [`tcl_registry::ArgRole::VarCell`] position holding a `$`/`[…]`
/// substitution (`set $n 2`, `variable $n`, `namespace upvar ::ns $n local`)
/// — together with what the analyser could prove about the value.
///
/// The proof is analyser *state*: `Scope::lookup_dominating_const_string`
/// knows, while the walk is in progress, that the `$n` in `set n other; set
/// $n 2` is `other` and can never be anything else at that site.  Nothing
/// per-site survived into [`AnalysisResult`], so a post-analysis consumer —
/// the namespace-variable rename gate, which has to be exhaustive about which
/// cells a document can name — had only the word's own text to reason from
/// and refused on every bare `$n`, which is a lone wildcard.
///
/// Recording the site is what lets that gate ask the *value* question as well
/// as the textual one.  Abstain-toward-refuse is unchanged: a site whose
/// resolution is [`None`] proves nothing, and a site the walk never reached
/// leaves no row at all, so a consumer that only *narrows* on a
/// [`Some`] resolution can never widen what it accepts.
///
/// A **brace-quoted** word is not here: `set {$n} 1` names the variable
/// literally called `$n` and substitutes nothing (tclsh 8.6.14: `set {$n} v;
/// info exists {$n}` -> 1 while `info exists n` -> 0), so it is not a dynamic
/// name at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicVariableNameSite {
    /// Byte span of the name word as written.
    pub span: Span,
    /// The name the word evaluates to when every substitution in it has a
    /// value that **dominates** this site — the straight-line constant
    /// `Scope::lookup_dominating_const_string` proves.
    ///
    /// [`None`] when it does not: a branch-dependent binding, a parameter, a
    /// command substitution, or any variable the constant lattice does not
    /// track.  A consumer must treat `None` as "could be anything".
    pub resolved: Option<String>,
    /// `true` when the position **writes** the named variable
    /// ([`tcl_registry::ArgRole::VarWrite`]), `false` when it reads it or
    /// only links it ([`tcl_registry::ArgRole::VarCell`]).
    pub writes: bool,
}

/// One named object-command creation, namespace-qualified.
///
/// See [`AnalysisResult::instance_command_bindings`] for why the bare-name
/// set it accompanies is not enough.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceCommandBinding {
    /// The object command's `::`-rooted qualified name — the creation site's
    /// own namespace applied to `NAME` as written (an already-qualified
    /// `NAME` is used as written).
    pub qualified_name: String,
    /// The `::`-rooted qualified name of the class whose `create` bound it.
    pub class_q: String,
    /// Byte offset of the command that created the instance.
    pub creation_offset: u32,
    /// Continuing past this creation requires it to complete successfully.
    pub definite: bool,
}

/// Which `auto_path` mutation wrote an [`AutoPathEntry`].
///
/// The two forms differ in **arity**, so a consumer must not read them alike
/// (verified against `tclsh8.6` / `tclsh9.0`):
///
/// | Written | `llength $auto_path` gains |
/// |---------|----------------------------|
/// | `lappend auto_path a b` | 2 — one element per argument *word* |
/// | `lappend auto_path {p q}` | 1 — the word `p q`, spaces and all |
/// | `set auto_path {/o/p1 /o/p2}` | 2 — the right-hand side is a *list* |
/// | `set auto_path {/o/a {/o/w s} /o/b}` | 3 — the braced element stays one |
///
/// [`crate::auto_path_eval::evaluate_auto_path_entry`] is the consumer that
/// applies the distinction; it is the only supported way to turn one of these
/// records into directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoPathForm {
    /// `lappend auto_path WORD …` — one record per argument word, and that
    /// word is exactly one directory however many spaces it contains.
    Append,
    /// `set auto_path LIST` — one record holding the *whole* right-hand side,
    /// which is a Tcl list and may therefore name several directories.
    Assign,
}

/// `auto_path` mutation record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoPathEntry {
    /// Raw path text as written.  One directory for [`AutoPathForm::Append`];
    /// a Tcl *list* of them for [`AutoPathForm::Assign`].
    pub raw_path: String,
    /// Span of the path argument.
    pub range: Span,
    /// Which mutation wrote this record — see [`AutoPathForm`].
    pub form: AutoPathForm,
}

/// One parameter declared inside a ``# tcl-lsp: stub NAME {ARGS}``
/// brace block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubArgDef {
    /// Argument name as written.  Optional markers (``?…?``) are
    /// stripped before storage.
    pub name: String,
    /// Argument role — one of ``body`` / ``expr`` / ``var`` /
    /// ``var_read`` / ``name`` / ``pattern`` / ``channel`` /
    /// ``value`` (the default when no ``:role`` annotation is
    /// supplied).
    pub role: String,
    /// ``true`` when the source token is wrapped in ``?…?``.
    pub optional: bool,
}

bitflags::bitflags! {
    /// Trailing ``?-flag…?`` flags on a ``# tcl-lsp: stub`` line:
    /// ``barrier`` / ``loop`` / ``pure`` / ``mutator`` / ``unsafe``
    /// / ``scope_alias`` / ``extension``, packed into a single byte
    /// because they're an enum-set of orthogonal flags.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct StubFlags: u8 {
        /// ``-barrier`` — command creates a dynamic barrier.
        const BARRIER     = 1 << 0;
        /// ``-loop`` — command has a loop body.
        const LOOP        = 1 << 1;
        /// ``-pure`` — command is side-effect-free.
        const PURE        = 1 << 2;
        /// ``-mutator`` — command mutates state.
        const MUTATOR     = 1 << 3;
        /// ``-unsafe`` — command is unsafe.
        const UNSAFE      = 1 << 4;
        /// ``-scope_alias`` — command creates a scope alias
        /// (``upvar``-like).
        const SCOPE_ALIAS = 1 << 5;
        /// ``-extension`` — a native extension registers the command, so
        /// nothing is known of it: the declaration starts at the registry's
        /// conservative default on every axis
        /// ([`tcl_registry::extension_default`]) and the other flags narrow it
        /// one axis each.
        const EXTENSION   = 1 << 6;
    }
}

/// Inline `# stub: NAME ARGS BODY` directive capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubCommandDef {
    /// Stub command name.
    pub name: String,
    /// Parsed parameter list from the ``{ARGS}`` brace block
    /// (empty when the block is ``{}``).
    pub args: Vec<StubArgDef>,
    /// Span of the comment line carrying the directive.
    pub range: Span,
    /// Trailing flag set (``-barrier`` / ``-loop`` / ``-pure``
    /// / ``-mutator`` / ``-unsafe`` / ``-scope_alias`` /
    /// ``-extension``).
    pub flags: StubFlags,
    /// The frame effect ``-frame own|none|caller`` states, in the registry's
    /// vocabulary ([`tcl_registry::model::DeclaredFrameEffect`]); unstated
    /// without one.
    pub frame: tcl_registry::model::DeclaredFrameEffect,
    /// `true` when this declaration came from a workspace sidecar rather than
    /// the analysed document. Such declarations participate in resolution but
    /// cannot produce source-positioned shadow diagnostics.
    pub from_sidecar: bool,
}

impl StubCommandDef {
    /// Ingest this directive as a provenance-tagged
    /// [`tcl_registry::model::DeclaredCommand`].
    ///
    /// The source span stays here — the directive keeps it for diagnostic
    /// emitters — and each argument's role word is canonicalised through
    /// the registry's own [`tcl_registry::model::role_for_word`], so a
    /// declared argument and a catalogue argument are the same fact.
    ///
    /// [`Self::from_sidecar`] chooses the §6.4 provenance label: a workspace
    /// `.tcl.stubs` file is [`Provenance::WorkspaceUntrusted`], an inline
    /// block in the analysed buffer is [`Provenance::Document`].
    ///
    /// The trailing flags land on the fields a catalogue command states the
    /// same facts on ([`Self::declared_traits`],
    /// [`Self::declared_side_effects`]), so every consumer that reads those
    /// fields through [`tcl_registry::model::DocumentCommandSurface`] sees a
    /// stubbed command the way it sees a catalogued one.
    ///
    /// A declaration flagged ``-extension`` starts from the conservative
    /// default for a command native code registers
    /// ([`tcl_registry::model::DeclaredCommand::extension`]), and the facts the
    /// other flags state narrow it, each on its own axis
    /// ([`tcl_registry::model::DeclaredCommand::narrowed_by`]); an unflagged
    /// declaration starts from nothing, as it always has.
    ///
    /// [`Provenance::WorkspaceUntrusted`]: tcl_dialect::model::Provenance::WorkspaceUntrusted
    /// [`Provenance::Document`]: tcl_dialect::model::Provenance::Document
    #[must_use]
    pub fn to_declared_command(&self) -> tcl_registry::model::DeclaredCommand {
        use tcl_dialect::model::Provenance;
        use tcl_registry::model::{DeclaredArgument, DeclaredCommand, role_for_word};
        let arguments = self
            .args
            .iter()
            .map(|a| DeclaredArgument {
                name: a.name.clone(),
                role: role_for_word(&a.role),
                optional: a.optional,
            })
            .collect();
        let provenance = if self.from_sidecar {
            Provenance::WorkspaceUntrusted
        } else {
            Provenance::Document
        };
        if self.flags.contains(StubFlags::EXTENSION) {
            return DeclaredCommand::extension(self.name.clone(), arguments, provenance)
                .narrowed_by(self.declared_traits(), self.declared_side_effects())
                .with_frame_effect(self.frame);
        }
        DeclaredCommand::new(self.name.clone(), arguments, provenance)
            .with_traits(self.declared_traits())
            .with_side_effects(self.declared_side_effects())
            .with_frame_effect(self.frame)
    }

    /// The traits the flags state, each on the field its catalogue
    /// counterpart uses: `-barrier` is [`Traits::CREATES_DYNAMIC_BARRIER`],
    /// `-loop` [`Traits::HAS_LOOP_BODY`], `-pure` [`Traits::PURE`], `-unsafe`
    /// [`Traits::UNSAFE`] with [`Traits::SAFE_INTERP_HIDDEN`] (as `exec`
    /// states them), `-scope_alias` [`Traits::CREATES_SCOPE_ALIAS`], and
    /// `-mutator` [`Traits::READS_BEFORE_WRITE`] — the read half of a
    /// read-modify-write, which `lset` states beside the effect
    /// [`Self::declared_side_effects`] gives.
    ///
    /// [`Traits::CREATES_DYNAMIC_BARRIER`]: tcl_registry::Traits::CREATES_DYNAMIC_BARRIER
    /// [`Traits::HAS_LOOP_BODY`]: tcl_registry::Traits::HAS_LOOP_BODY
    /// [`Traits::PURE`]: tcl_registry::Traits::PURE
    /// [`Traits::UNSAFE`]: tcl_registry::Traits::UNSAFE
    /// [`Traits::SAFE_INTERP_HIDDEN`]: tcl_registry::Traits::SAFE_INTERP_HIDDEN
    /// [`Traits::CREATES_SCOPE_ALIAS`]: tcl_registry::Traits::CREATES_SCOPE_ALIAS
    /// [`Traits::READS_BEFORE_WRITE`]: tcl_registry::Traits::READS_BEFORE_WRITE
    #[must_use]
    pub fn declared_traits(&self) -> tcl_registry::Traits {
        use tcl_registry::Traits;
        const FIELDS: [(StubFlags, Traits); 6] = [
            (StubFlags::BARRIER, Traits::CREATES_DYNAMIC_BARRIER),
            (StubFlags::LOOP, Traits::HAS_LOOP_BODY),
            (StubFlags::PURE, Traits::PURE),
            (
                StubFlags::UNSAFE,
                Traits::UNSAFE.union(Traits::SAFE_INTERP_HIDDEN),
            ),
            (StubFlags::SCOPE_ALIAS, Traits::CREATES_SCOPE_ALIAS),
            (StubFlags::MUTATOR, Traits::READS_BEFORE_WRITE),
        ];
        FIELDS
            .iter()
            .filter(|(flag, _)| self.flags.contains(*flag))
            .fold(Traits::empty(), |traits, (_, field)| traits.union(*field))
    }

    /// The side effects the flags state: `-mutator` reads and writes a
    /// variable — the [`SideEffectTarget::Variable`] effect `lset` and
    /// `lappend` declare for the target they mutate.
    ///
    /// [`SideEffectTarget::Variable`]: tcl_registry::side_effects::SideEffectTarget::Variable
    #[must_use]
    pub fn declared_side_effects(&self) -> Vec<tcl_registry::side_effects::SideEffect> {
        use tcl_registry::side_effects::{SideEffect, SideEffectTarget};
        if !self.flags.contains(StubFlags::MUTATOR) {
            return Vec::new();
        }
        vec![SideEffect {
            target: SideEffectTarget::Variable,
            reads: true,
            writes: true,
            ..SideEffect::DEFAULT
        }]
    }
}

/// Ingest [`StubCommandDef`] records as the document's
/// [`tcl_registry::model::DeclaredSurface`].
///
/// Declarations are ingested in order and a later one of the same
/// name replaces an earlier one, which is both the directive's documented
/// "last one wins" rule and what makes an inline block override a
/// workspace sidecar (the caller ingests sidecar declarations first).
#[must_use]
pub fn build_declared_surface<'a>(
    defs: impl IntoIterator<Item = &'a StubCommandDef>,
) -> tcl_registry::model::DeclaredSurface {
    let mut surface = tcl_registry::model::DeclaredSurface::new();
    for def in defs {
        surface.declare(def.to_declared_command());
    }
    surface
}

/// Inline `# stub-expr: NAME ARGS` directive capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StubExprDef {
    /// Stub expression-function name.
    pub name: String,
    /// Either ``"function"`` (``stub expr-func``) or
    /// ``"operator"`` (``stub expr-op``).
    pub kind: String,
    /// Number of arguments (functions) or operands (operators).
    /// Defaults to 1 for functions and 2 for operators when the
    /// trailing arity word is absent.
    pub arity: u32,
    /// Span of the comment line carrying the directive.
    pub range: Span,
    /// See [`StubCommandDef::from_sidecar`].
    pub from_sidecar: bool,
}

/// `regexp` / `regsub` / `switch -regexp` literal-pattern record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexPattern {
    /// Span of the literal pattern token in source.
    pub range: Span,
    /// Raw pattern text.
    pub pattern: String,
    /// Originating command name (``"regexp"`` / ``"regsub"`` /
    /// ``"switch"``).
    pub command: String,
}

impl Default for Scope {
    fn default() -> Self {
        Self::global()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_member_key_disambiguates_method_and_classmethod() {
        assert_eq!(
            class_member_key("::Bar", "get", false),
            "::Bar::method::get"
        );
        assert_eq!(
            class_member_key("::Bar", "get", true),
            "::Bar::classmethod::get"
        );
        // Same class, same member name, different map — must not collide.
        assert_ne!(
            class_member_key("::Bar", "get", false),
            class_member_key("::Bar", "get", true)
        );
    }

    #[test]
    fn scope_default_is_global() {
        let s = Scope::default();
        assert_eq!(s.kind, ScopeKind::Global);
        assert_eq!(s.name, "::");
        assert!(s.variables.is_empty());
        assert!(s.procs.is_empty());
        assert!(s.classes.is_empty());
        assert!(s.children.is_empty());
    }

    #[test]
    fn analysis_result_default_is_empty() {
        let r = AnalysisResult::default();
        assert_eq!(r.global_scope.kind, ScopeKind::Global);
        assert!(r.all_procs.is_empty());
        assert!(r.all_classes.is_empty());
        assert!(r.all_variables.is_empty());
        assert!(r.diagnostics.is_empty());
        assert!(r.command_invocations.is_empty());
        assert!(r.package_requires.is_empty());
        assert!(r.source_targets.is_empty());
        assert!(r.command_aliases.is_empty());
        assert!(r.namespace_imports.is_empty());
        assert!(r.unknown_proc_info.is_none());
    }

    #[test]
    fn class_def_default_has_oo_class_metaclass() {
        // ``metaclass`` is the only non-trivial default the rest of
        // the analyser depends on.
        let c = ClassDef::default();
        assert_eq!(c.metaclass, "oo::class");
        // …and it is a stand-in, not an observation.
        assert_eq!(c.metaclass_provenance, MetaclassProvenance::StandIn);
        assert!(c.constructors.is_empty());
        assert!(c.destructor.is_none());
        assert!(c.variables.is_empty());
        assert!(c.properties.is_empty());
        assert!(c.filters.is_empty());
        assert!(c.exports.is_empty());
        assert!(c.unexports.is_empty());
        assert!(c.doc.is_empty());
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn string_set(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn method(name: &str, params: &[&str]) -> MethodDef {
        MethodDef {
            name: name.to_owned(),
            params: params
                .iter()
                .map(|p| crate::signature_scan::types::ParamDef {
                    name: (*p).to_owned(),
                    has_default: false,
                    default_value: None,
                })
                .collect(),
            params_computed: false,
            name_span: Span::new(0, 0),
            body_span: Span::new(0, 0),
            kind: "method".to_owned(),
            is_self_method: false,
            visibility: "public".to_owned(),
            doc: String::new(),
            forward_target: None,
        }
    }

    /// The pair this join sees: a computed-name creation and the
    /// `oo::define` stub that extends it, the stub having run second.
    fn creation_and_stub(creation: ClassDef, stub: ClassDef) -> (ClassDef, ClassDef) {
        (
            creation,
            ClassDef {
                via_define: true,
                ..stub
            },
        )
    }

    #[test]
    fn absorb_declarations_lets_the_later_definition_set_visibility() {
        // `export` / `unexport`
        // are one bit per member, not two sets: on 8.6.16 and 9.0.4,
        // `oo::class create E1 { method m {} {}; export m }` then
        // `oo::define E1 { unexport m }` leaves `info class methods E1`
        // empty while `-private` still lists `m`, and `[E1 new] m` raises
        // `unknown method "m"`. The reverse order re-exports it. A union
        // would leave `m` in both sets, and workspace dispatch reads an
        // `exports` entry as decisive.
        let (mut creation, stub) = creation_and_stub(
            ClassDef {
                exports: string_set(&["m"]),
                class_exports: string_set(&["cm"]),
                ..ClassDef::default()
            },
            ClassDef {
                unexports: string_set(&["m"]),
                class_unexports: string_set(&["cm"]),
                ..ClassDef::default()
            },
        );
        creation.absorb_declarations(&stub);
        assert!(
            creation.exports.is_empty() && creation.unexports == string_set(&["m"]),
            "the later `unexport m` must clear the earlier `export m`; \
             exports={:?} unexports={:?}",
            creation.exports,
            creation.unexports
        );
        assert!(
            creation.class_exports.is_empty() && creation.class_unexports == string_set(&["cm"]),
            "the class-object side takes the identical update"
        );

        // Reverse: the creation unexports, the later define re-exports.
        let (mut creation, stub) = creation_and_stub(
            ClassDef {
                unexports: string_set(&["m"]),
                ..ClassDef::default()
            },
            ClassDef {
                exports: string_set(&["m"]),
                ..ClassDef::default()
            },
        );
        creation.absorb_declarations(&stub);
        assert!(
            creation.unexports.is_empty() && creation.exports == string_set(&["m"]),
            "the later `export m` must clear the earlier `unexport m`"
        );

        // …and with the stub as the *winner* of the join, the creation it
        // absorbs ran first, so the stub's own bit stands.
        let mut stub = ClassDef {
            via_define: true,
            unexports: string_set(&["m"]),
            ..ClassDef::default()
        };
        stub.absorb_declarations(&ClassDef {
            exports: string_set(&["m", "untouched"]),
            ..ClassDef::default()
        });
        assert!(
            stub.unexports == string_set(&["m"]) && stub.exports == string_set(&["untouched"]),
            "the stub ran second whichever side won the join; \
             exports={:?} unexports={:?}",
            stub.exports,
            stub.unexports
        );
    }

    #[test]
    fn absorb_declarations_replaces_mixins_but_appends_variables_and_filters() {
        // The ordered slots are
        // *not* uniform, which is why each was measured rather than
        // assumed. On 8.6.16 and 9.0.4, a class created with
        // `mixin ::FH ::A; filter f; variable x` and then
        // `oo::define … { mixin ::FH ::B; filter g; variable y }` reports
        // mixins `::FH ::B` (replaced — `mixin -append` is the additive
        // form), filters `f g` and variables `x y` (both appended).
        let (mut creation, stub) = creation_and_stub(
            ClassDef {
                mixins: strings(&["::FH", "::A"]),
                filters: strings(&["f"]),
                class_filters: strings(&["cf"]),
                variables: strings(&["x"]),
                ..ClassDef::default()
            },
            ClassDef {
                mixins: strings(&["::FH", "::B"]),
                filters: strings(&["g"]),
                class_filters: strings(&["cg"]),
                variables: strings(&["y"]),
                ..ClassDef::default()
            },
        );
        creation.absorb_declarations(&stub);
        assert_eq!(creation.mixins, strings(&["::FH", "::B"]), "mixin replaces");
        assert_eq!(creation.filters, strings(&["f", "g"]), "filter appends");
        assert_eq!(creation.class_filters, strings(&["cf", "cg"]));
        assert_eq!(creation.variables, strings(&["x", "y"]), "variable appends");

        // Appends keep run order when the *stub* won the join, and never
        // duplicate a name the slot already carries (`variable x` twice
        // leaves one `x` on both interpreters).
        let mut stub = ClassDef {
            via_define: true,
            filters: strings(&["g"]),
            variables: strings(&["x", "y"]),
            ..ClassDef::default()
        };
        stub.absorb_declarations(&ClassDef {
            filters: strings(&["f"]),
            variables: strings(&["x"]),
            ..ClassDef::default()
        });
        assert_eq!(stub.filters, strings(&["f", "g"]), "earlier filter first");
        assert_eq!(
            stub.variables,
            strings(&["x", "y"]),
            "declared twice, kept once"
        );

        // A slot the later definition never sets keeps the earlier list.
        let (mut creation, stub) = creation_and_stub(
            ClassDef {
                mixins: strings(&["::A"]),
                ..ClassDef::default()
            },
            ClassDef::default(),
        );
        creation.absorb_declarations(&stub);
        assert_eq!(creation.mixins, strings(&["::A"]));
    }

    #[test]
    fn absorb_declarations_applies_a_later_retraction_to_the_member_table() {
        // A stub records
        // `deletemethod m` as a tombstone because it has no table to remove
        // from; the join is where the ordering is known, and compiler-side
        // consumers of `all_classes` never run the workspace fold. On
        // 8.6.16 and 9.0.4, `oo::class create D1 { method m …; method keep … }`
        // then `oo::define D1 { deletemethod m }` reports `info class
        // methods D1` = `keep`, and `[D1 new] m` raises `unknown method`.
        let (mut creation, stub) = creation_and_stub(
            ClassDef {
                methods: [
                    ("m".to_owned(), method("m", &[])),
                    ("keep".to_owned(), method("keep", &[])),
                ]
                .into_iter()
                .collect(),
                ..ClassDef::default()
            },
            ClassDef {
                retracted_members: vec![MemberRetractionRecord::deletion(
                    "m".to_owned(),
                    MemberSide::Instance,
                )],
                ..ClassDef::default()
            },
        );
        creation.absorb_declarations(&stub);
        assert_eq!(
            creation
                .methods
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["keep"],
            "the retracted member must leave the joined table"
        );
        assert_eq!(
            creation.retracted_members.len(),
            1,
            "the tombstone still rides along for the cross-file consumer"
        );

        // A move re-homes the member under its arrival name, taking the
        // destination word as its declaration site — `renamemethod m n`
        // leaves `n` alone in the table on both interpreters.
        let (mut creation, stub) = creation_and_stub(
            ClassDef {
                methods: [("m".to_owned(), method("m", &["a"]))]
                    .into_iter()
                    .collect(),
                ..ClassDef::default()
            },
            ClassDef {
                retracted_members: vec![MemberRetractionRecord {
                    member: "m".to_owned(),
                    side: MemberSide::Instance,
                    arrival: Some("n".to_owned()),
                    arrival_span: Some(Span::new(40, 41)),
                }],
                ..ClassDef::default()
            },
        );
        creation.absorb_declarations(&stub);
        let moved = creation
            .methods
            .get("n")
            .expect("the moved member arrives under its new name");
        assert!(
            !creation.methods.contains_key("m"),
            "the source name is gone"
        );
        assert_eq!(moved.params.len(), 1, "the moved member keeps its body");
        assert_eq!(moved.name, "n");
        assert_eq!(moved.name_span, Span::new(40, 41));

        // The reverse order retracts nothing: a `deletemethod` the creation
        // body itself ran already emptied its own table, and the stub's
        // members were declared afterwards.
        let mut stub = ClassDef {
            via_define: true,
            methods: [("m".to_owned(), method("m", &[]))].into_iter().collect(),
            ..ClassDef::default()
        };
        stub.absorb_declarations(&ClassDef {
            retracted_members: vec![MemberRetractionRecord::deletion(
                "m".to_owned(),
                MemberSide::Instance,
            )],
            ..ClassDef::default()
        });
        assert!(
            stub.methods.contains_key("m"),
            "an earlier retraction must not remove a later declaration"
        );
    }

    #[test]
    fn absorb_declarations_unions_the_remaining_tables() {
        // The rules with no ordering component: keyed tables union with the
        // later record winning a collision, whole-body singletons follow
        // the replace rule, and `doc` fills only where absent.
        let mut into = ClassDef {
            linked_members: [("shared".to_owned(), "::mine".to_owned())]
                .into_iter()
                .collect(),
            doc: "mine".to_owned(),
            ..ClassDef::default()
        };
        let other = ClassDef {
            linked_members: [
                ("shared".to_owned(), "::theirs".to_owned()),
                ("only-theirs".to_owned(), "::theirs".to_owned()),
            ]
            .into_iter()
            .collect(),
            doc: "theirs".to_owned(),
            ..ClassDef::default()
        };
        into.absorb_declarations(&other);
        // Neither side is a stub, so this record keeps the colliding key.
        assert_eq!(
            into.linked_members.get("shared").map(String::as_str),
            Some("::mine")
        );
        assert_eq!(
            into.linked_members.get("only-theirs").map(String::as_str),
            Some("::theirs")
        );
        assert_eq!(into.doc, "mine");

        // …and with `other` the stub, the colliding key goes to it.
        let mut into = ClassDef {
            linked_members: [("shared".to_owned(), "::mine".to_owned())]
                .into_iter()
                .collect(),
            ..ClassDef::default()
        };
        into.absorb_declarations(&ClassDef {
            via_define: true,
            ..other
        });
        assert_eq!(
            into.linked_members.get("shared").map(String::as_str),
            Some("::theirs")
        );
        // A record with no doc of its own takes the other's.
        assert_eq!(into.doc, "theirs");
    }
}
