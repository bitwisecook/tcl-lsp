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

//! Top-level diagnostic aggregator.
//!
//! Runs every per-pass diagnostic source (SCCP constant-branch,
//! GVN redundancies, shimmer warnings, taint warnings, optimiser
//! suggestions) against a [`CompilationUnit`] and returns a
//! single flat list of diagnostics ready for the LSP.
//!
//! Hosts the [`Diagnostic`] supertype and the [`run_all_checks`] entry
//! point that calls every analysis pass — SCCP, GVN, shimmer (S100–S103),
//! and taint (T100–T101) — and collects results into a flat list.

use tcl_lexer::Span;
use tcl_registry::facts::FactView;

use crate::issued::Issued;
use tcl_analysis::sccp::{BranchFactKind, ConstantBranch};
use tcl_compiler::compilation_unit::{CompilationUnit, FunctionUnit};
use tcl_compiler::gvn::{
    find_loop_invariants_for_function, find_partial_redundancies_for_function,
    find_redundancies_for_function,
};
use tcl_compiler::irules_checks::{
    IrulesCheckWarning, find_conditional_collection_source_pairing_advice,
    find_generic_static_name_warnings, find_hoistable_set_warnings,
};
use tcl_compiler::path_concat::PathConcatWarning;
use tcl_compiler::shimmer::{
    SharingWarning, ShimmerWarning, ThunkingWarning, find_byte_array_warnings_with_context,
    find_sharing_warnings_with_context, find_shimmer_warnings_with_context,
    find_thunking_warnings_with_context,
};
use tcl_compiler::taint::{
    TaintWarning, find_destructive_file_warnings_for_module_function,
    find_path_concat_warnings_for_module_function,
    find_setter_constraint_warnings_for_module_function, is_irules_dialect,
};
use tcl_compiler::uri_split::find_uri_split_suggestions;
use tcl_model::diagnostic::{Category, CodeFix, FixSafety, Producer};

mod payload;
#[cfg(test)]
mod payload_contract_tests;

pub use payload::{CheckPayload, CheckPayloadKind};

// Unified diagnostic envelope

pub use tcl_core_types::DiagCode;
/// Severity of a compiler diagnostic — the shared [`tcl_core_types::Severity`].
pub use tcl_core_types::Severity;

/// Exact source and command-store inputs retained by a diagnostic issuer.
/// This is source currency, not a reached command, cell or edit permission.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DiagnosticSourceContext {
    image: tcl_lexer::SourceImage,
    config: tcl_lexer::LexerConfig,
    registry: tcl_registry::RegistrySnapshot,
    input: tcl_model::input::ResolvedAnalysisInput,
    authoring_purpose: DiagnosticSourceAuthoringPurpose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum DiagnosticSourceAuthoringPurpose {
    OrdinarySourceSubject,
    ConditionalSourceNoAction,
    ConditionalSourceSingleAction,
}

/// What an editor may build from a diagnostic's retained subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContextActionTier {
    /// Any action the subject's own checks allow, including fix-all.
    Ordinary,
    /// Conditional advice: at most one action, never preferred, never in fix-all.
    SingleNotPreferred,
    /// No action.
    None,
}

impl DiagnosticSourceContext {
    /// Eligibility for a retained authoring subject, independently of every
    /// action's further source/intent checks. Conditional source advice grants none.
    #[must_use]
    pub fn allows_context_action_subject(&self) -> bool {
        self.authoring_purpose == DiagnosticSourceAuthoringPurpose::OrdinarySourceSubject
    }

    /// The action tier of the retained subject. Conditional collection advice
    /// (IRULE1005, IRULE1006) keeps a single, not-preferred bootstrap action.
    #[must_use]
    pub const fn context_action_tier(&self) -> ContextActionTier {
        match self.authoring_purpose {
            DiagnosticSourceAuthoringPurpose::OrdinarySourceSubject => ContextActionTier::Ordinary,
            DiagnosticSourceAuthoringPurpose::ConditionalSourceSingleAction => {
                ContextActionTier::SingleNotPreferred
            }
            DiagnosticSourceAuthoringPurpose::ConditionalSourceNoAction => ContextActionTier::None,
        }
    }

    fn for_unit(cu: &CompilationUnit, registry: FactView<'_>) -> Option<Self> {
        if cu.ir_module.registry_snapshot.as_ref()?.semantic_key()
            != registry.snapshot().semantic_key()
        {
            return None;
        }
        let input = tcl_binding::registry_invocation::InvocationMetadataContext::for_module(
            registry,
            &cu.ir_module,
        )?
        .source_analysis_input()?;
        Some(Self {
            image: cu.ir_module.source.clone(),
            config: cu.ir_module.lexer_config,
            registry: registry.snapshot(),
            input: input.clone(),
            authoring_purpose: DiagnosticSourceAuthoringPurpose::OrdinarySourceSubject,
        })
    }

    /// Whole original image, including the source channel.
    #[must_use]
    pub const fn image(&self) -> &tcl_lexer::SourceImage {
        &self.image
    }
    /// Every actual lexer configuration axis.
    #[must_use]
    pub const fn lexer_config(&self) -> tcl_lexer::LexerConfig {
        self.config
    }
    /// Complete actual availability and source policies used by the issuer.
    /// This retained input supplies currency only, not an execution grant.
    #[must_use]
    pub const fn analysis_input(&self) -> &tcl_model::input::ResolvedAnalysisInput {
        &self.input
    }
    /// Immutable command store used by the diagnostic producer.
    #[must_use]
    pub const fn registry(&self) -> &tcl_registry::RegistrySnapshot {
        &self.registry
    }
}

/// Structured taint producer fields, independent of the rendered message.
/// The variable is a taint-analysis subject, not a native lookup key. Consumers
/// select a source read independently before proposing a replacement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TaintDiagnosticSubject {
    variable: String,
    sink_command: String,
    source_sink: Option<tcl_compiler::taint::TaintSinkSource>,
}

impl TaintDiagnosticSubject {
    /// Subject with no retained source sink invocation.
    #[must_use]
    pub fn new(variable: String, sink_command: String) -> Self {
        Self {
            variable,
            sink_command,
            source_sink: None,
        }
    }

    /// Taint-analysis subject used for source advice and presentation.
    #[must_use]
    pub fn variable(&self) -> &str {
        &self.variable
    }
    /// Original source invocation retained by the actual warning producer.
    #[must_use]
    pub fn source_sink(&self) -> Option<&tcl_compiler::taint::TaintSinkSource> {
        self.source_sink.as_ref()
    }
    /// Sink selected by the producer; never extracted from diagnostic prose.
    #[must_use]
    pub fn sink_command(&self) -> &str {
        &self.sink_command
    }
}

/// What a compiler check keeps beside a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CheckEvidence {
    /// Exact issuer inputs for a context-driven source action, when retained.
    pub source_context: Option<DiagnosticSourceContext>,
    /// Typed family payload; the message is rendered from it.
    pub payload: CheckPayload,
}

/// A diagnostic emitted by the compiler-checks pipeline: a
/// [`tcl_model::diagnostic::Diagnostic`] from
/// [`Producer::CompilerCheck`] with its [`CheckEvidence`].
pub type Diagnostic = Issued<CheckEvidence>;

/// One check's findings before they become a [`Diagnostic`].
struct CheckFields {
    span: Span,
    code: DiagCode,
    category: Category,
    severity: Severity,
    message: String,
    fixes: Vec<CodeFix>,
    /// A same-span rewrite; it becomes the last fix, titled with the
    /// message and classified [`FixSafety::RequiresReview`], because the
    /// check never proved more.
    replacement: Option<String>,
    payload: CheckPayload,
}

impl CheckFields {
    fn issue(self) -> Diagnostic {
        let mut fixes = self.fixes;
        if let Some(replacement) = self.replacement {
            fixes.push(CodeFix::review(
                self.span,
                replacement,
                self.message.clone(),
            ));
        }
        Issued {
            diagnostic: tcl_model::diagnostic::Diagnostic {
                code: self.code,
                span: self.span,
                severity: self.severity,
                message: self.message,
                fixes,
                producer: Producer::CompilerCheck(self.category),
            },
            evidence: CheckEvidence {
                source_context: None,
                payload: self.payload,
            },
        }
    }
}

impl Diagnostic {
    /// Taint fields of a taint-family diagnostic.
    #[must_use]
    pub fn taint_subject(&self) -> Option<&TaintDiagnosticSubject> {
        match &self.evidence.payload {
            CheckPayload::Taint(subject) => Some(subject),
            _ => None,
        }
    }

    fn from_constant_branch(cb: &ConstantBranch) -> Self {
        CheckFields {
            // Use the branch terminator's span when available so
            // editors / CLIs can highlight the condition that was
            // folded, rather than the start of the file.
            span: cb.span.unwrap_or_else(|| Span::new(0, 0)),
            code: DiagCode::O100,
            category: Category::Sccp,
            severity: Severity::Hint,
            message: format!(
                "condition in block {} is {} on normal completion — target `{}`",
                cb.block, cb.value, cb.taken_target
            ),
            replacement: None,
            fixes: Vec::new(),
            payload: CheckPayload::ConstantBranch { value: cb.value },
        }
        .issue()
    }

    fn from_shimmer(w: &ShimmerWarning) -> Self {
        CheckFields {
            span: w.span,
            code: w.code,
            category: Category::Shimmer,
            severity: w.code.shimmer_taint_severity(),
            message: w.message.clone(),
            replacement: None,
            fixes: Vec::new(),
            payload: CheckPayload::Representation {
                variable: w.variable.clone(),
                from_type: w.from_type,
                to_type: w.to_type,
                command: w.command.clone(),
                in_loop: w.in_loop,
            },
        }
        .issue()
    }

    fn from_thunking(w: &ThunkingWarning) -> Self {
        CheckFields {
            span: w.span,
            code: w.code,
            category: Category::Shimmer,
            severity: w.code.shimmer_taint_severity(),
            message: w.message.clone(),
            replacement: None,
            fixes: Vec::new(),
            payload: CheckPayload::Oscillation {
                variable: w.variable.clone(),
                first_type: w.type_a,
                second_type: w.type_b,
            },
        }
        .issue()
    }

    fn from_sharing(w: &SharingWarning) -> Self {
        CheckFields {
            span: w.span,
            code: w.code,
            category: Category::Shimmer,
            severity: w.code.shimmer_taint_severity(),
            message: w.message.clone(),
            replacement: None,
            fixes: Vec::new(),
            payload: CheckPayload::SharedCopy {
                variable: w.variable.clone(),
                shared_with: w.shared_with.clone(),
                command: w.command.clone(),
            },
        }
        .issue()
    }

    fn from_taint(w: &TaintWarning) -> Self {
        CheckFields {
            span: w.span,
            code: w.code,
            category: Category::Taint,
            severity: w.code.shimmer_taint_severity(),
            message: w.message.clone(),
            replacement: w.replacement.clone(),
            fixes: w.fixes.clone(),
            payload: CheckPayload::Taint(TaintDiagnosticSubject {
                variable: w.variable.clone(),
                sink_command: w.sink_command.clone(),
                source_sink: w.source_sink.clone(),
            }),
        }
        .issue()
    }

    fn from_conditional_collection_source_pairing(
        advice: &tcl_compiler::irules_checks::ConditionalCollectionSourcePairingAdvice<'_>,
        pairing: &tcl_compiler::irules_checks::ConditionalCollectionSourcePairing,
    ) -> Option<Self> {
        let (unit, registry) = advice.diagnostic_source_owner_for(pairing)?;
        let mut diagnostic = Self::from_conditional_irule_source(
            unit,
            registry,
            pairing.span(),
            pairing.code(),
            pairing.message(),
            pairing.payload(),
        )?;
        if matches!(pairing.code(), DiagCode::Irule1005 | DiagCode::Irule1006)
            && let Some(context) = diagnostic.evidence.source_context.as_mut()
        {
            context.authoring_purpose =
                DiagnosticSourceAuthoringPurpose::ConditionalSourceSingleAction;
        }
        Some(diagnostic)
    }

    fn from_conditional_irule_source_flow(
        advice: &tcl_compiler::irules_checks::ConditionalIruleSourceFlowAdvice<'_>,
        finding: &tcl_compiler::irules_checks::ConditionalIruleSourceFlowFinding,
    ) -> Option<Self> {
        let (unit, registry) = advice.diagnostic_source_owner_for(finding)?;
        Self::from_conditional_irule_source(
            unit,
            registry,
            finding.span(),
            finding.code(),
            finding.message(),
            finding.payload(),
        )
    }

    fn from_conditional_irule_source(
        unit: &CompilationUnit,
        registry: FactView<'_>,
        span: Span,
        code: DiagCode,
        message: &str,
        payload: &tcl_compiler::irules_checks::IrulesCheckPayload,
    ) -> Option<Self> {
        let mut context = DiagnosticSourceContext::for_unit(unit, registry)?;
        context.authoring_purpose = DiagnosticSourceAuthoringPurpose::ConditionalSourceNoAction;
        let mut diagnostic = CheckFields {
            span,
            code,
            category: Category::Irules,
            severity: Severity::Warning,
            message: message.to_owned(),
            replacement: None,
            fixes: Vec::new(),
            payload: CheckPayload::Irules(payload.clone()),
        }
        .issue();
        diagnostic.evidence.source_context = Some(context);
        Some(diagnostic)
    }

    fn from_irules_check(w: &IrulesCheckWarning) -> Self {
        CheckFields {
            span: w.span,
            code: w.code,
            category: Category::Irules,
            // IRULE1007/1008 (collect-without-release / release-without-
            // collect) are hard connection-state errors; IRULE4004 is
            // informational. Everything else is a Warning.
            severity: match w.code.as_str() {
                "IRULE1007" | "IRULE1008" => Severity::Error,
                "IRULE4004" => Severity::Info,
                _ => Severity::Warning,
            },
            message: w.message.clone(),
            replacement: w.replacement.clone(),
            fixes: w.fixes.clone(),
            payload: CheckPayload::Irules(w.payload.clone()),
        }
        .issue()
    }

    fn from_redundant(r: &tcl_compiler::gvn::RedundantComputation) -> Self {
        CheckFields {
            span: r.span,
            code: r.code,
            category: Category::Gvn,
            severity: Severity::Suggestion,
            message: r.message.clone(),
            replacement: None,
            fixes: Vec::new(),
            payload: CheckPayload::Redundancy {
                first_span: r.first_span,
                expression: r.expression_text.clone(),
            },
        }
        .issue()
    }

    fn from_path_concat(w: &PathConcatWarning) -> Self {
        // The `[file join …]` replacement is only built when `w.span` is
        // the value word's own token range (see
        // `find_path_concat_warnings`), so lifting it into a same-span
        // fix replaces exactly the concatenated value.
        let fixes = w.replacement.as_ref().map_or_else(Vec::new, |r| {
            vec![CodeFix {
                span: w.span,
                new_text: r.clone(),
                description: "Rewrite with `file join`".to_string(),
                // W201: `file join` normalises separators and absolute-path
                // segments, so the joined result is not always the concatenated
                // string it replaces.
                safety: FixSafety::RequiresReview,
            }]
        });
        CheckFields {
            span: w.span,
            code: w.code,
            category: Category::Taint,
            // W201 (path concatenation) is a Hint, not a Warning.
            severity: match w.code.as_str() {
                "W201" => Severity::Hint,
                _ => Severity::Warning,
            },
            message: w.message.clone(),
            replacement: w.replacement.clone(),
            fixes,
            payload: CheckPayload::PathConcatenation {
                variable: w.variable.clone(),
            },
        }
        .issue()
    }
}

// Entry point

/// Absolutise a per-function diagnostic's span — and its fixes' spans,
/// which live in the same coordinate space — by adding the unit's
/// `base_offset`.  The per-function checks read spans from `fu.cfg`/`fu.ssa`/
/// `fu.sccp`, which are relative to that offset (0 for a real-position build,
/// the body offset for a memoised offset-0 unit, Approach B).
fn shift(fu: &FunctionUnit, mut d: Diagnostic) -> Diagnostic {
    d.span = fu.abs_span(d.span);
    for fix in &mut d.fixes {
        fix.span = fu.abs_span(fix.span);
    }
    d
}

/// Compiler diagnostics and availability of required taint replays.
#[derive(Debug, Clone)]
pub struct CompilerCheckReport {
    /// Diagnostics produced by the requested checks.
    pub diagnostics: Vec<Diagnostic>,
    /// Command-head replay status for the checked functions; stored callbacks are a separate whole-unit query.
    pub taint_replays: tcl_compiler::taint::TaintReplayAnalysis,
}

/// Run every check against a compilation unit and return a
/// flat list of diagnostics.
///
/// Order of the returned diagnostics is stable but not guaranteed
/// across releases — consumers that care about ordering sort on
/// `(span.start(), code)` themselves.
#[must_use]
pub fn run_all_checks(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> Vec<Diagnostic> {
    run_all_checks_with_generic_patterns(cu, registry, dialect, None)
}

/// Like [`run_all_checks`] but with explicit IRULE4002 generic-name patterns
/// (`None` → default set, `Some(&[])` → disabled, `Some(custom)` → replace).
/// Used by the no-salsa-input fallback so user `genericVariablePatterns`
/// configuration is honoured even off the memoised path.
#[must_use]
pub fn run_all_checks_with_generic_patterns(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    generic_patterns: Option<&[String]>,
) -> Vec<Diagnostic> {
    let solved = tcl_compiler::taint_interproc::solve_interprocedural_taints(cu, registry, dialect);
    run_all_checks_with_solved_and_patterns(cu, registry, dialect, &solved, generic_patterns)
}

/// Preserve diagnostics and required replay availability independently.
#[must_use]
pub fn compiler_check_report_with_generic_patterns(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    generic_patterns: Option<&[String]>,
) -> CompilerCheckReport {
    let solved = tcl_compiler::taint_interproc::solve_interprocedural_taints(cu, registry, dialect);
    compiler_check_report_with_solved_and_patterns(cu, registry, dialect, &solved, generic_patterns)
}

/// Like [`run_all_checks`] but consumes a pre-computed interprocedural taint
/// solve, so a caller can supply a memoised one instead of
/// re-solving the whole module on every edit — that solve is ~95% of this pass.
#[must_use]
pub fn run_all_checks_with_solved(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    solved: &tcl_compiler::taint_interproc::InterprocTaintResult,
) -> Vec<Diagnostic> {
    run_all_checks_with_solved_and_patterns(cu, registry, dialect, solved, None)
}

/// Like [`run_all_checks_with_solved`] but with explicit IRULE4002 generic-name
/// patterns (see [`run_all_checks_with_generic_patterns`]).
#[must_use]
pub fn run_all_checks_with_solved_and_patterns(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    solved: &tcl_compiler::taint_interproc::InterprocTaintResult,
    generic_patterns: Option<&[String]>,
) -> Vec<Diagnostic> {
    compiler_check_report_with_solved_and_patterns(cu, registry, dialect, solved, generic_patterns)
        .diagnostics
}

/// Preserve diagnostics and required replay availability independently.
#[must_use]
pub fn compiler_check_report_with_solved_and_patterns(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    solved: &tcl_compiler::taint_interproc::InterprocTaintResult,
    generic_patterns: Option<&[String]>,
) -> CompilerCheckReport {
    let mut out: Vec<Diagnostic> = Vec::new();

    // Per-function non-taint checks (SCCP constant branches, GVN redundancies,
    // shimmer / thunking / byte-array), computed on each procedure — **and**,
    // via `analysable_body_function_units`, every `TclOO` method body and
    // synthetic body unit (`apply` lambda, `namespace eval` body) too, so the
    // whole family this folds in (SCCP constant branches, GVN redundancies and
    // the shimmer half alike) reaches those places as well (no separate
    // widening loop needed here: unlike `tcl-lsp-db::proc_taint_solve`'s
    // memoised path, which still iterates the proc-only `analysable_functions`
    // and so keeps its own explicit `function_nontaint_checks` top-up pass over
    // methods/body units) — rebased to its offset. Factored into
    // [`function_nontaint_checks`] so
    // the LSP db can memoise it per procedure on the offset-0 `FnLatticeKey`
    // An unedited procedure's checks are a cache hit
    // instead of recomputed over the whole unit every edit.
    for fu in cu.analysable_body_function_units() {
        for d in
            function_nontaint_checks(fu, registry, dialect, cu.method_instance_vars(fu.body_id))
        {
            out.push(shift(fu, d));
        }
    }

    // Taint (per-function, reading the interprocedural `solved`) + iRules
    // module-level checks — the half that is not per-function-pure.
    let taint_replays =
        push_taint_and_module_checks(cu, registry, dialect, solved, generic_patterns, &mut out);

    retain_diagnostic_source_context(cu, registry, &mut out);
    // Deterministic ordering (producers emit in `HashMap`-iteration order);
    // see [`sort_diagnostics`].
    sort_diagnostics(&mut out);

    CompilerCheckReport {
        diagnostics: out,
        taint_replays,
    }
}

/// Every per-function **non-taint** check for one procedure, returned at the
/// procedure's **offset-0** spans (the caller rebases — `shift` for a built
/// unit, or `+ body_offset` for the LSP db's offset-0 memo): SCCP constant
/// branches, GVN full / partial / loop redundancies, and the intrep-shimmer
/// family (shimmer S100/S101, thunking S102, shared-value copy S103,
/// byte-array S110).
///
/// These read only the `FunctionUnit`, so the LSP db wraps this in a salsa query
/// keyed on the offset-0 `FnLatticeKey` — an unedited
/// procedure's checks are a cache hit.  The S110 `*::payload` byte-command set is
/// dialect-gated (empty outside iRules).
#[must_use]
pub fn function_nontaint_checks<S: std::hash::BuildHasher>(
    fu: &FunctionUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    instance_vars: Option<&std::collections::HashSet<String, S>>,
) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for cb in fu
        .diagnostic_value_facts()
        .constant_branches()
        .iter()
        .filter(|cb| cb.kind != BranchFactKind::Selected)
    {
        out.push(Diagnostic::from_constant_branch(cb));
    }
    for r in find_redundancies_for_function(registry, fu, dialect) {
        out.push(Diagnostic::from_redundant(&r));
    }
    for r in find_partial_redundancies_for_function(registry, fu, dialect) {
        out.push(Diagnostic::from_redundant(&r));
    }
    for r in find_loop_invariants_for_function(registry, fu, dialect) {
        out.push(Diagnostic::from_redundant(&r));
    }
    out.extend(shimmer_family_checks(fu, registry, dialect, instance_vars));
    out
}

/// The intrep-shimmer diagnostic family alone for one function body: use-site
/// / expression / phi shimmer (S100/S101), loop-oscillation thunking (S102),
/// shared-value copy-on-write (S103), and byte-array corruption (S110).
///
/// Uses the function's actual retained availability and lexical configuration.
/// Missing, foreign or mismatched metadata declines the entire family.
/// Callers can supply procedures, `TclOO` methods and synthetic body units;
/// [`CompilationUnit::analysable_functions`] visits top level and procedures.
/// Byte payload layouts follow the retained source profile, independently of
/// the compatibility dialect argument. Availability supplies no Native handler.
#[must_use]
pub fn shimmer_family_checks<S: std::hash::BuildHasher>(
    fu: &FunctionUnit,
    registry: FactView<'_>,
    _dialect: Option<&'static tcl_dialect::DialectProfile>,
    instance_vars: Option<&std::collections::HashSet<String, S>>,
) -> Vec<Diagnostic> {
    let Some(context) = tcl_compiler::shimmer::ShimmerContext::for_function(fu, registry) else {
        return Vec::new();
    };
    let mut out: Vec<Diagnostic> = Vec::new();
    for w in find_shimmer_warnings_with_context(&fu.cfg, &fu.ssa, &fu.types, &fu.sccp, context) {
        out.push(Diagnostic::from_shimmer(&w));
    }
    for w in find_thunking_warnings_with_context(
        &fu.cfg,
        &fu.ssa,
        &fu.types,
        &fu.sccp.executable_blocks,
        context,
        instance_vars,
    ) {
        out.push(Diagnostic::from_thunking(&w));
    }
    for w in find_sharing_warnings_with_context(
        &fu.cfg,
        &fu.ssa,
        &fu.def_use,
        &fu.sccp.executable_blocks,
        context,
        instance_vars,
    ) {
        out.push(Diagnostic::from_sharing(&w));
    }
    let payload_layouts = if is_irules_dialect(
        fu.source_metadata_input()
            .map(tcl_model::input::ResolvedAnalysisInput::unit_profile),
    ) {
        registry.byte_array_payload_layouts()
    } else {
        std::collections::HashMap::new()
    };
    for w in
        find_byte_array_warnings_with_context(&fu.cfg, &fu.ssa, &fu.sccp, context, &payload_layouts)
    {
        out.push(Diagnostic::from_shimmer(&w));
    }
    out
}

/// Append the taint-family warnings (per function, reading the interprocedural
/// `solved` taints) and the iRules module-level flow checks — the half of
/// [`run_all_checks_with_solved`] that is *not* per-function-pure (taint already
/// arrives pre-solved), so the per-procedure cache does not memoise it.
pub fn push_taint_and_module_checks(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    solved: &tcl_compiler::taint_interproc::InterprocTaintResult,
    generic_patterns: Option<&[String]>,
    out: &mut Vec<Diagnostic>,
) -> tcl_compiler::taint::TaintReplayAnalysis {
    let first = out.len();
    push_conditional_source_representations(cu, registry, out);
    let mut taint_replays = tcl_compiler::taint::TaintReplayAnalysis::Analysed {
        unavailable: Vec::new(),
    };
    // The interprocedural solve produces colour-aware return summaries and
    // parameter entry taints; its `top_taints` / `proc_taints` supersede the bare
    // per-function `fu.taints` for the warning families so a tainted argument
    // flowing into a callee parameter and then a sink is reported (cross-proc
    // entry-taint).
    // `trace add variable` / `trace variable` lets a runtime callback rewrite
    // a variable's value in ways static analysis can't see; a name traced
    // anywhere in the module is conservatively treated as tainted everywhere
    // — see `taint::apply_module_variable_traces`.
    let module_traces = tcl_analysis::trace_facts::ModuleTraceFacts {
        traced_variables: &cu.ir_module.traced_variables,
        has_dynamic_variable_trace: cu.ir_module.has_dynamic_variable_trace,
        deferred_writes: &cu.ir_module.deferred_writes,
    };
    // `analysable_body_function_units` (not `analysable_functions`) so a sink
    // inside a TclOO method body — or an `apply` lambda / `namespace eval`
    // body — is still checked; see its doc comment.
    for fu in cu.analysable_body_function_units() {
        let taints = tcl_compiler::taint::apply_module_variable_traces(
            solved.taints_for_function(cu, fu).clone(),
            &fu.ssa,
            module_traces,
        );
        if let Some(shadowed) =
            tcl_compiler::taint::shadowed_builtin_names_for_module_function(fu, cu, registry)
        {
            let report = tcl_compiler::taint::taint_warning_report_for_module_function(
                fu,
                &taints,
                &fu.sccp.executable_blocks,
                registry,
                (&cu.ir_module, Some(solved)),
                &shadowed,
                module_traces,
            );
            taint_replays.merge(report.replays);
            for warning in report.warnings {
                out.push(shift(fu, Diagnostic::from_taint(&warning)));
            }
        } else {
            taint_replays.merge(tcl_compiler::taint::TaintReplayAnalysis::unavailable());
        }
        // Conditional setter metadata follows the actual source owner.
        for w in find_setter_constraint_warnings_for_module_function(
            fu,
            &cu.ir_module,
            registry,
            &taints,
        ) {
            out.push(shift(fu, Diagnostic::from_taint(&w)));
        }
        if is_irules_dialect(dialect) {
            // IRULE3103 — `*::uri` getter + manual decomposition.
            for w in find_uri_split_suggestions(
                &fu.cfg,
                &fu.ssa,
                Some(&fu.sccp.values),
                &fu.sccp.executable_blocks,
                registry,
                dialect,
            ) {
                out.push(shift(fu, Diagnostic::from_taint(&w)));
            }
        }
        for w in find_path_concat_warnings_for_module_function(fu, &cu.ir_module, registry, &taints)
        {
            out.push(shift(fu, Diagnostic::from_path_concat(&w)));
        }
        // W313: destructive `file` ops on a variable/tainted path.
        for w in
            find_destructive_file_warnings_for_module_function(fu, &cu.ir_module, registry, &taints)
        {
            out.push(shift(fu, Diagnostic::from_taint(&w)));
        }
    }

    // iRules-dialect non-taint (module-level / control-flow) checks.
    push_irules_flow_checks(cu, registry, dialect, generic_patterns, out);
    retain_diagnostic_source_context(cu, registry, &mut out[first..]);
    taint_replays
}

fn push_conditional_source_representations(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    out: &mut Vec<Diagnostic>,
) {
    for warning in tcl_compiler::shimmer::conditional_source_shimmer_warnings(cu, registry) {
        append_conditional_source_diagnostic(cu, registry, out, Diagnostic::from_shimmer(&warning));
    }
    for warning in tcl_compiler::shimmer::conditional_source_thunking_warnings(cu, registry) {
        append_conditional_source_diagnostic(
            cu,
            registry,
            out,
            Diagnostic::from_thunking(&warning),
        );
    }
}

fn append_conditional_source_diagnostic(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    out: &mut Vec<Diagnostic>,
    mut diagnostic: Diagnostic,
) {
    if out
        .iter()
        .any(|existing| existing.code == diagnostic.code && existing.span == diagnostic.span)
    {
        return;
    }
    let Some(mut context) = DiagnosticSourceContext::for_unit(cu, registry) else {
        return;
    };
    context.authoring_purpose = DiagnosticSourceAuthoringPurpose::ConditionalSourceNoAction;
    diagnostic.evidence.source_context = Some(context);
    out.push(diagnostic);
}

/// Attach complete original issuer inputs after diagnostics have their final
/// whole-document spans. A foreign command store supplies no source currency.
/// This retains provenance, independently of every diagnostic's fix permission.
pub fn retain_diagnostic_source_context(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    diagnostics: &mut [Diagnostic],
) {
    // Implementation contract: naming.editor.original-diagnostic-edit-currency
    // docs/design/analysis/name-resolution-proofs/original-diagnostic-edit-currency.md
    let context = DiagnosticSourceContext::for_unit(cu, registry);
    for diagnostic in diagnostics {
        let purpose = diagnostic.evidence.source_context.as_ref().map_or(
            DiagnosticSourceAuthoringPurpose::OrdinarySourceSubject,
            |current| current.authoring_purpose,
        );
        let previous = diagnostic.evidence.source_context.take();
        diagnostic.evidence.source_context = context
            .clone()
            .map(|mut current| {
                current.authoring_purpose = purpose;
                current
            })
            .or_else(|| {
                // Preserve a withheld authoring purpose with its original issuer;
                // an unavailable currency refresh must never reset it to Ordinary.
                previous.filter(|previous| {
                    previous.authoring_purpose
                        != DiagnosticSourceAuthoringPurpose::OrdinarySourceSubject
                })
            });
    }
}

/// Append the iRules-dialect module-level checks (IRULE5002/5004 +
/// IRULE1005-1008/1201/1202/4004).
///
/// Each helper is dialect-gated internally (returns empty for non-iRules
/// dialects), so calling them unconditionally is correct.  Split out of
/// [`run_all_checks`] to keep that aggregator within the line budget.
///
/// The unnormalised-getter warning (IRULE3102) is deliberately *not*
/// aggregated here: the analyser's per-command emitter
/// (`analyser::irules_event_checks`) owns it for the LSP/CLI stream — it
/// anchors on the getter word itself and reaches nested `[…]`
/// substitutions through the nested-segment dispatch.  Emitting the
/// CFG-side scan (`find_unnormalised_getter_warnings`, still used by the
/// compiler explorer's own view) here as well double-reported every site
/// with a second, wider span.
fn push_irules_flow_checks(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    generic_patterns: Option<&[String]>,
    out: &mut Vec<Diagnostic>,
) {
    // Every iRules security/flow check receives the resolved availability
    // fact, so an aliased spelling cannot be treated differently by a later
    // pass.
    let dialect = dialect.map(tcl_dialect::DialectProfile::surface_query);
    if let Some(advice) = find_conditional_collection_source_pairing_advice(cu, registry, dialect) {
        if let Some(flow) = advice.conditional_source_flow() {
            for finding in flow.findings() {
                if let Some(diagnostic) =
                    Diagnostic::from_conditional_irule_source_flow(&flow, finding)
                {
                    out.push(diagnostic);
                }
            }
        }
        for pairing in advice.pairings() {
            if let Some(diagnostic) =
                Diagnostic::from_conditional_collection_source_pairing(&advice, pairing)
            {
                out.push(diagnostic);
            }
        }
    }
    for w in find_hoistable_set_warnings(cu, dialect) {
        out.push(Diagnostic::from_irules_check(&w));
    }
    for w in find_generic_static_name_warnings(cu, dialect, generic_patterns) {
        out.push(Diagnostic::from_irules_check(&w));
    }
}

/// The first diagnostic whose payload is not its code's contract family.
fn out_of_contract(diagnostics: &[Diagnostic]) -> Option<(DiagCode, &CheckPayload)> {
    diagnostics
        .iter()
        .find(|diagnostic| {
            !CheckPayload::CODES.contains(&diagnostic.code)
                || !diagnostic.evidence.payload.accepts(diagnostic.code)
        })
        .map(|diagnostic| (diagnostic.code, &diagnostic.evidence.payload))
}

/// Impose a deterministic total order on diagnostics.
///
/// See [`run_all_checks`] — the per-pass producers emit in `HashMap`-iteration
/// order, so a stable sort on `(span, code, category, severity, message,
/// fix texts)` is what makes the output byte-identical between the memoised
/// per-procedure build and the whole-module build.
pub fn sort_diagnostics(out: &mut [Diagnostic]) {
    fn key(
        d: &Diagnostic,
    ) -> (
        u32,
        u32,
        &DiagCode,
        Option<&'static str>,
        &'static str,
        &str,
    ) {
        (
            d.span.start(),
            d.span.end(),
            &d.code,
            d.producer.category().map(Category::as_str),
            d.severity.as_str(),
            &d.message,
        )
    }
    debug_assert!(
        out_of_contract(out).is_none(),
        "compiler-check payload outside its code's family: {:?}",
        out_of_contract(out)
    );
    out.sort_by(|a, b| {
        key(a).cmp(&key(b)).then_with(|| {
            a.fixes
                .iter()
                .map(|fix| fix.new_text.as_str())
                .cmp(b.fixes.iter().map(|fix| fix.new_text.as_str()))
        })
    });
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn diagnostic_from_redundant_preserves_code() {
        let r = tcl_compiler::gvn::RedundantComputation::new(
            Span::new(0, 5),
            Span::new(10, 15),
            "llength $x",
            DiagCode::O105,
            "msg",
        );
        let d = Diagnostic::from_redundant(&r);
        assert_eq!(d.code, DiagCode::O105);
        assert_eq!(d.producer, Producer::CompilerCheck(Category::Gvn));
    }
}
