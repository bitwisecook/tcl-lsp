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

//! Procedure declaration records: the formal parameters, how the body uses
//! them, the count metadata a declaration header supports, and [`ProcDef`],
//! generic over the [`Receipts`] its binding producer issues.

use std::collections::HashMap;
use tcl_dialect::ParameterGrammar;
use tcl_lexer::Span;
use tcl_registry::Arity;

use crate::receipts::{FormalCountReceipt, Receipts, SourceCommandReceipt};

/// A single Tcl proc parameter declaration.
///
/// The `default_value`
/// is the literal text following the parameter name inside a braced
/// `{name default}` form — whitespace before it is stripped, whitespace
/// inside the default text is preserved.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParamDef {
    /// Parameter name as written in the proc declaration.
    pub name: String,
    /// `true` when the parameter has a default value.
    pub has_default: bool,
    /// The default-value text when [`Self::has_default`] is `true`.
    pub default_value: Option<String>,
}

/// Reporting provenance of body-free count metadata, never a source capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormalCountOrigin {
    /// No count restriction can be asserted.
    Unknown,
    /// Projected from an authentic original formal topology.
    OriginalSource,
    /// Projected from explicit authored declaration metadata.
    Authored,
    /// Unanimous descriptive count from a current Logical declaration header.
    LogicalSource,
}

/// Stable declaration header metadata, independent of source-image/body bytes.
/// This cannot recreate formals, bind an argv, select a command or enter a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceFormalCountProjection {
    arity: Arity,
    origin: SourceFormalCountOrigin,
    grammar: Option<ParameterGrammar>,
}

impl SourceFormalCountProjection {
    /// Count metadata with its reporting origin and formal grammar.
    #[must_use]
    pub const fn new(
        arity: Arity,
        origin: SourceFormalCountOrigin,
        grammar: Option<ParameterGrammar>,
    ) -> Self {
        Self {
            arity,
            origin,
            grammar,
        }
    }

    /// No count restriction: any argument count, unknown origin.
    #[must_use]
    pub const fn unknown() -> Self {
        Self::new(Arity::any(), SourceFormalCountOrigin::Unknown, None)
    }

    /// Inclusive descriptive count bounds; unknown contracts remain open.
    #[must_use]
    pub const fn arity(self) -> Arity {
        self.arity
    }
    /// The retained count producer's reporting classification.
    #[must_use]
    pub const fn origin(self) -> SourceFormalCountOrigin {
        self.origin
    }
    /// Independently selected or explicitly authored formal grammar.
    #[must_use]
    pub const fn parameter_grammar(self) -> Option<ParameterGrammar> {
        self.grammar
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
    /// One use of the parameter's value as a whole script, with the frame
    /// and timing that use runs it in. A parameter carries one entry per
    /// distinct use; [`ScriptParameter::of_uses`] reduces them to the
    /// formal's contract.
    Script(ScriptParameter),
}

/// The frame a script parameter's argument runs in, from the caller's view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScriptParameterFrame {
    /// `N` frames above the procedure: `Caller(1)` is the calling frame
    /// (`uplevel 1 $p`, `uplevel $p`).
    Caller(u32),
    /// The procedure's own frame, where the caller's locals do not exist
    /// (`eval $p`, `catch $p`, `if 1 $p`).
    Own,
    /// The global frame (`uplevel #0 $p`, `after 0 $p`).
    Global,
    /// A run-time level, a namespace, or uses that disagree.
    Unknown,
}

/// When a script parameter's argument runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScriptParameterTiming {
    /// Before the procedure returns.
    Now,
    /// Later, from the event loop (`after`, `chan event`).
    Deferred,
}

/// A procedure formal whose value the body runs as a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptParameter {
    /// Frame the script runs in.
    pub frame: ScriptParameterFrame,
    /// When it runs.
    pub timing: ScriptParameterTiming,
}

impl ScriptParameter {
    /// A use whose frame is not known, so a call site abstains.
    pub const UNKNOWN: Self = Self {
        frame: ScriptParameterFrame::Unknown,
        timing: ScriptParameterTiming::Now,
    };

    /// The contract of one use, from the registry's description of the
    /// command the parameter reaches. The registry counts frames from the
    /// procedure's own activation.
    #[must_use]
    pub fn from_registry(
        context: Option<tcl_registry::evaluation_context::ScriptArgumentContext>,
    ) -> Self {
        use tcl_registry::evaluation_context::ScriptFrame;
        let Some(context) = context else {
            return Self::UNKNOWN;
        };
        let timing = match context.timing {
            tcl_registry::ScriptTiming::SameInvocation => ScriptParameterTiming::Now,
            tcl_registry::ScriptTiming::Deferred => ScriptParameterTiming::Deferred,
            tcl_registry::ScriptTiming::ReferenceOnly => return Self::UNKNOWN,
        };
        let frame = match context.frame {
            ScriptFrame::Relative(0) => ScriptParameterFrame::Own,
            ScriptFrame::Relative(level) => ScriptParameterFrame::Caller(level),
            ScriptFrame::Global => ScriptParameterFrame::Global,
            ScriptFrame::Unknown => ScriptParameterFrame::Unknown,
        };
        Self { frame, timing }
    }

    /// The formal's contract from every use the body makes of it: one
    /// agreed frame and timing, or [`Self::UNKNOWN`] when uses disagree.
    #[must_use]
    pub fn of_uses(uses: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut uses = uses.into_iter();
        let first = uses.next()?;
        Some(if uses.all(|other| other == first) {
            first
        } else {
            Self::UNKNOWN
        })
    }

    /// Whether a call site can place the argument's script.
    #[must_use]
    pub const fn is_known(self) -> bool {
        !matches!(self.frame, ScriptParameterFrame::Unknown)
    }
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
            ProcArgTrait::Script(_) => "script",
        }
    }
}

/// Proc definition record.
///
/// Reuses the [`ParamDef`] type the signature scanner uses — same
/// param shape, same parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcDef<R: Receipts> {
    /// Exact authored publication geometry, independent of this declaration's report.
    pub source_name: Option<R::Command>,
    /// Proc name as written (no namespace qualifiers).
    pub name: String,
    /// Fully-qualified proc name with leading ``::``.
    pub qualified_name: String,
    /// Parameter list in declaration order.
    ///
    /// Empty *and* [`Self::params_computed`] set means "unknown", not
    /// "none" — see that field.
    pub params: Vec<ParamDef>,
    /// Original formal count owner or explicit authored metadata. Display
    /// parameter labels cannot recreate an original binding/count recipe.
    pub formal_count: R::FormalCount,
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
    /// Source span of the proc-name token.
    pub name_span: Span,
    /// Body geometry retained by this declaration's producer.
    /// Token-based declarations can retain group geometry; finite source
    /// reports can retain the complete delimited word. This is not a uniform
    /// delimiter-free content span. Content readers and editors must use the
    /// matching original body word's canonical content span.
    pub body_span: Span,
    /// Doc-comment text harvested from the line(s) above the
    /// ``proc`` statement, or empty when none was found.
    pub doc: String,
    /// Inferred parameter usage traits, keyed by parameter
    /// name.  Populated by ``infer_param_traits`` after the
    /// body walk.  Empty when no traits inferred (parameter
    /// unused, or proc body wasn't statically scannable).
    ///
    /// These are conditional May source-usage reports. They retain no actual
    /// alias, variable cell, quiet observer, entered frame, Native/Normal or
    /// completion grant. Consumers independently select the original callee,
    /// formals and caller-source template before navigation or display. This
    /// analyser type is separate from the IR-produced `ProcArgTrait` the
    /// optimiser's summaries use.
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
    /// the analyser's caller-frame `upvar` inference.
    /// A symbolic source recipe only: conditional formal reads and unknown
    /// observer/caller applicability cannot establish an entered caller alias.
    pub caller_frame_params: std::collections::HashSet<String>,
    /// **Literal** caller-frame names this proc binds in its immediate
    /// caller's frame — spelled in the proc's *own* body (`upvar 1 name
    /// name`), so no call-site argument word carries them.
    /// `name → written-through-alias`: `true` means
    /// the conditional callee template writes through the alias, `false` that
    /// it only reads through it. This proves no actual caller cell or completed
    /// write. Navigation requires a separate original call/allocation/frame
    /// receipt. Populated by
    /// the analyser's caller-frame literal inference; empty when
    /// the body binds none.
    /// Readonly source usage, never a successful caller store or physical cell.
    pub caller_frame_literals: std::collections::HashMap<String, bool>,
    /// Formals the body runs as a whole script, with the frame and timing it
    /// runs them in (`uplevel 1 $p` is [`ScriptParameterFrame::Caller`]`(1)`,
    /// `eval $p` [`ScriptParameterFrame::Own`], `uplevel #0 $p` and `after 0
    /// $p` [`ScriptParameterFrame::Global`]). Inferred by the same pass as
    /// [`Self::param_traits`]; a formal whose uses disagree carries
    /// [`ScriptParameter::UNKNOWN`].
    pub script_parameters: std::collections::HashMap<String, ScriptParameter>,
}

impl<R: Receipts> ProcDef<R> {
    /// Callable source spelling only when both publication and lookup round-trip.
    #[must_use]
    pub fn source_spelling(&self) -> Option<String> {
        self.source_name.as_ref()?.source_spelling()
    }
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
    /// computing an arity from `params`
    /// directly, so the abstention cannot be forgotten at one call site.
    #[must_use]
    pub fn arity(&self) -> tcl_registry::Arity {
        self.formal_count_projection().arity()
    }

    /// Stable descriptive header count, without source bytes or runtime grants.
    #[must_use]
    pub fn formal_count_projection(&self) -> SourceFormalCountProjection {
        self.formal_count
            .projection(&self.params, self.params_computed)
    }
}
