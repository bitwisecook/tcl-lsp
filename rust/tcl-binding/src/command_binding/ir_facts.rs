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

//! The facts binding attaches to the IR, and the IR operations that read them.
//!
//! `tcl-ir` keeps one slot per IR node ([`tcl_ir::Facts`]); this module says
//! what fills each for [`BindingReceipts`], and the extension traits here hold
//! the operations over a node that read binding's records.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_core_types::ProcedureId;
use tcl_lexer::{LexerConfig, Span};
use tcl_source::words::{Provenance, SourceSite};

use super::ir::{CommandBindingSite, CommandTokens, Module, Procedure, ProcedureBodyKind, Script};
use crate::command_binding::cfg::BlockId;
use crate::signature_scan::receipts::BindingReceipts;

/// Binding's answer for one command invocation ([`tcl_ir::Facts::Invocation`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct InvocationBinding {
    /// Proved immediate caller-frame script semantics, retaining runtime argv.
    pub evaluated_body: Option<Box<crate::execution_region::EvaluatedBodyRegion>>,
    /// Point-specific dispatch alternatives after source argument evaluation.
    ///
    /// `None` is an unqueried compatibility snapshot. An explicitly uncertain
    /// answer must never be replaced with a written-head catalogue lookup.
    pub source_binding: Option<super::SourceInvocationBinding>,
    /// Exact nested dispatch proofs keyed by the nested command head's source offset.
    pub nested_bindings: std::sync::Arc<Vec<(u32, super::SourceInvocationBinding)>>,
    /// Bindings at reached reads during original argument evaluation or the
    /// selected native expression. Temporal owners distinguish those phases;
    /// executed script bodies are excluded. Reads can differ within one word.
    /// A missing record supplies no proof of the cell read.
    pub variable_accesses: Vec<super::SourceVariableAccess>,
    /// Actual hosted source/context for conditional taint metadata only.
    /// This grants no handler, store, effects, Normal or native compiler facts.
    pub hosted_taint_context:
        Option<std::sync::Arc<crate::registry_invocation::HostedSourceTaintContext>>,
}

impl tcl_ir::Rebase for InvocationBinding {
    fn rebase(&mut self, delta: i64) {
        for (offset, _) in std::sync::Arc::make_mut(&mut self.nested_bindings) {
            *offset = u32::try_from((i64::from(*offset) + delta).max(0)).unwrap_or(u32::MAX);
        }
        for access in &mut self.variable_accesses {
            tcl_ir::rebase::rebase_span(&mut access.source.span, delta);
        }
    }
}

/// Binding's per-script records ([`tcl_ir::Facts::Script`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ScriptFacts {
    /// Original function occurrences, with reached proofs or conditional
    /// topology retaining an unmet actual binding-validation obligation.
    pub implicit_math_invocations: Vec<super::SourceMathInvocation>,
    /// Successful native expression preparation, before reached operand effects.
    pub expression_preparations: Vec<super::SourceExpressionPreparation>,
    /// Rejection proved at this chunk's actual native compilation entry.
    /// An inventory of possible failures cannot populate this field.
    pub native_compilation_failure: Option<Box<super::SourceNativeCompilationFailure>>,
    /// Target-neutral chunk admission, preserving unresolved compiler paths.
    pub native_compilation_admission:
        Option<Arc<crate::native_compilation_admission::NativeCompilationAdmission>>,
}

/// Binding's per-function records ([`tcl_ir::Facts::Function`]).
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionFacts {
    /// Actual availability owner from this CFG construction request. Missing
    /// supplied input remains unavailable, independently of source names.
    pub metadata_context: crate::registry_invocation::OwnedInvocationMetadataContext,
    /// Original function occurrences across flattened source instances;
    /// conditional topology retains independent actual validation obligations.
    pub implicit_math_invocations: Vec<super::SourceMathInvocation>,
    /// Preparation witnesses from the actual expression-entry source instances.
    pub expression_preparations: Vec<super::SourceExpressionPreparation>,
    /// Dependencies consumed by successful transforms, retained even when the
    /// expression which supplied them has been replaced or removed.
    pub required_math_invocations: Vec<super::SourceMathInvocation>,
    /// Whole-expression preparation consumed by a successful transform.
    pub required_expression_preparations: Vec<super::SourceExpressionPreparation>,
    /// Genuine hidden procedure MAY effects retained by their actual call source.
    pub source_may_calls: HashMap<(usize, u32), Vec<super::OriginalSourceCallMayWrites>>,
    /// A proved compiler rejection precedes every executable body instruction.
    pub native_compilation_failure: Option<Box<super::SourceNativeCompilationFailure>>,
    /// Target-neutral chunk admission, preserving unresolved compiler paths.
    pub native_compilation_admission:
        Option<std::sync::Arc<crate::native_compilation_admission::NativeCompilationAdmission>>,
    /// Caller-frame injection this function is *subject to*: a callee whose
    /// [frame-effect summary](crate::cfg_builder::upvar_info::UpvarInfo)
    /// says it writes or reads names in **this** frame that no static
    /// analysis can enumerate (`helper $x` where `helper` runs
    /// `uplevel 1 $body`, or `argparse`'s definition-list injection).
    ///
    /// Recorded here, on the CFG, because it is the CFG builder — the one
    /// stage holding the module-wide proc summaries — that can see it, while
    /// the consumers ([`crate::dynamic_names::dynamic_name_barrier`] and
    /// everything downstream of it) run per function with only the CFG in
    /// hand.  Cleared for any CFG built without an upvar context.
    pub caller_frame_barrier: crate::dynamic_names::DynamicNameBarrier,
    /// [`Self::caller_frame_barrier`] split by the block whose statement
    /// raised it, so a consumer that knows which blocks run can discount a
    /// block that never does ([`Self::caller_frame_barrier_in`]).
    pub caller_frame_barriers: HashMap<BlockId, crate::dynamic_names::DynamicNameBarrier>,
    /// The part of [`Self::caller_frame_barrier`] no block owns.
    pub caller_frame_barrier_unplaced: crate::dynamic_names::DynamicNameBarrier,
    /// Each call that, read as it is spelled, writes names in this frame that
    /// no analysis can enumerate: its block and where its text ends. A call the source walk lost
    /// the identity of raises [`Self::caller_frame_barrier`] and not this one,
    /// which only advice may read.
    pub authored_frame_writes: HashSet<(BlockId, u32)>,
    /// Such a call that no block owns.
    pub authored_frame_writes_unplaced: bool,
    /// Where each call starts whose words always fail before the command runs
    /// (`list $unset`), so that it touches no name.
    pub calls_that_never_run: HashSet<u32>,
}

impl Default for FunctionFacts {
    fn default() -> Self {
        Self {
            metadata_context:
                crate::registry_invocation::OwnedInvocationMetadataContext::Standalone,
            implicit_math_invocations: Vec::new(),
            expression_preparations: Vec::new(),
            required_math_invocations: Vec::new(),
            required_expression_preparations: Vec::new(),
            source_may_calls: HashMap::new(),
            native_compilation_failure: None,
            native_compilation_admission: None,
            caller_frame_barrier: crate::dynamic_names::DynamicNameBarrier::default(),
            caller_frame_barriers: HashMap::new(),
            caller_frame_barrier_unplaced: crate::dynamic_names::DynamicNameBarrier::default(),
            authored_frame_writes: HashSet::new(),
            authored_frame_writes_unplaced: false,
            calls_that_never_run: HashSet::new(),
        }
    }
}

impl FunctionFacts {
    /// Preserve dependencies consumed by a successful transform separately
    /// from the source-call inventory. This does not establish new call proof.
    pub fn retain_math_invocations(&mut self, requirements: &[super::SourceMathInvocation]) {
        for requirement in requirements {
            if !self.required_math_invocations.contains(requirement) {
                self.required_math_invocations.push(requirement.clone());
            }
        }
    }

    /// Retain whole-expression entry proofs independently of reached calls.
    pub fn retain_expression_preparations(
        &mut self,
        requirements: &[super::SourceExpressionPreparation],
    ) {
        for requirement in requirements {
            if !self.required_expression_preparations.contains(requirement) {
                self.required_expression_preparations
                    .push(requirement.clone());
            }
        }
    }

    /// Move the source offsets kept beside the statements they belong to.
    pub fn rebase_offsets(&mut self, delta: i64) {
        let moved = |offset: u32| {
            let mut span = tcl_lexer::Span::new(offset, offset);
            tcl_ir::rebase::rebase_span(&mut span, delta);
            span.start()
        };
        self.calls_that_never_run = self
            .calls_that_never_run
            .iter()
            .map(|&start| moved(start))
            .collect();
        self.authored_frame_writes = self
            .authored_frame_writes
            .iter()
            .map(|&(block, end)| (block, moved(end)))
            .collect();
    }

    /// [`Self::caller_frame_barrier`] over the blocks `executable` admits,
    /// with the part no block owns.
    #[must_use]
    pub fn caller_frame_barrier_in(
        &self,
        executable: impl Fn(&BlockId) -> bool,
    ) -> crate::dynamic_names::DynamicNameBarrier {
        self.caller_frame_barriers
            .iter()
            .filter(|(id, _)| executable(id))
            .fold(self.caller_frame_barrier_unplaced, |barrier, (_, own)| {
                barrier.union(*own)
            })
    }
}

/// Binding's per-module records ([`tcl_ir::Facts::Module`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModuleFacts {
    /// Execution entry and selected provider provenance shared by source,
    /// CFG, and invocation consumers. It is part of the module cache input.
    pub source_entry: super::SourceAnalysisEntry,
    /// Original source interpretation shared by lowering and command-effect queries.
    /// Its owner checks source, grammar, entry, frame and registry before reuse.
    pub retained_source_bindings: Option<std::sync::Arc<super::RetainedSourceModuleBindings>>,
    /// Possible future callers, separate from actual normal document entry.
    /// This inventory only retracts caller assumptions; it grants no execution.
    pub future_call_sites: Vec<super::SourceFutureCallSite>,
    /// Native-name source headers and read-flow cards retain original bodies
    /// without implementation allocation, publication or an entered frame.
    pub original_native_declaration_body_units:
        std::collections::BTreeMap<ProcedureId, std::sync::Arc<super::OriginalNativeProcedureBody>>,
    /// Original Logical source cards retain analysis-only bodies without a
    /// successful command allocation, namespace publication or entered frame.
    pub original_logical_declaration_body_units: std::collections::BTreeMap<
        ProcedureId,
        std::sync::Arc<super::OriginalLogicalProcedureBody>,
    >,
    /// Standalone source declaration cards retain their actual original
    /// grammar and body without publication, physical frame or Native entry.
    pub original_authored_declaration_body_units: std::collections::BTreeMap<
        ProcedureId,
        std::sync::Arc<crate::registry_invocation::OriginalAuthoredProcedureBody>,
    >,
    /// Hosted source declarations retain their actual rule-loader owner,
    /// independently of Native callable publication or Logical source scopes.
    pub original_hosted_declaration_body_units:
        std::collections::BTreeMap<ProcedureId, std::sync::Arc<super::OriginalHostedProcedureBody>>,
    /// Original body metadata for exact procedure implementations, including
    /// retired incarnations. This does not select a callable or grant entry,
    /// completion, compilation or an executable replacement.
    pub procedure_implementation_bodies: std::sync::Arc<[super::SourceInstalledProcedureBody]>,
    /// Issued definition-script source coordinates, independent of runtime frames.
    pub original_definition_scripts: std::collections::BTreeMap<
        ProcedureId,
        std::sync::Arc<super::definition_script::OriginalDefinitionScriptSource>,
    >,
    /// Explicit byte target namespace retained by the original source driver.
    /// This supplies artifact geometry, never a live namespace incarnation.
    pub original_byte_source_namespace:
        Option<std::sync::Arc<super::byte_source_namespace::OriginalByteSourceNamespace>>,
}

/// A method body's entered receiver state and counted formal topology
/// ([`tcl_ir::Facts::Method`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MethodFacts {
    /// Actual unanimous entered receiver state, independent of lexical class labels.
    pub original_receiver_context:
        Option<Arc<super::original_receiver_body_context::OriginalReceiverBodyContext>>,
    /// Original counted `ParamList` producer; it grants no entered activation.
    pub original_parameters: Option<Arc<super::formal_topology::OriginalFormalTopology>>,
    /// The body as it is lowered when each written command head names what it
    /// names in the global namespace. The object that runs the method selects
    /// its namespace, so a consumer uses this body only with a proof that no
    /// such namespace replaces one of its heads.
    pub global_command_body: Option<Arc<GlobalCommandBody>>,
}

/// A method body lowered with its command heads in the global namespace.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalCommandBody {
    /// The lowered body, at the method's own source offsets.
    pub script: super::ir::Script,
    /// The module of the one procedure that the body was lowered as. Its
    /// source holds the body where the method's source does, and it alone owns
    /// the bindings of the body's commands.
    pub module: Box<super::ir::Module>,
    /// Where the body starts. The statements before it link the object state.
    pub start: u32,
    /// The names linked to object state when the body starts, and those the
    /// body itself declares.
    pub instance_vars: std::collections::HashSet<String>,
}

impl tcl_ir::Facts for BindingReceipts {
    type Invocation = InvocationBinding;
    type Script = ScriptFacts;
    type Function = FunctionFacts;
    type Module = ModuleFacts;
    type Method = MethodFacts;
    type VariableContext = crate::var_resolve::ResolveContext;

    fn evaluated_command_word(invocation: &InvocationBinding) -> Option<&str> {
        invocation
            .source_binding
            .as_ref()
            .and_then(super::SourceInvocationBinding::evaluated_command_word)
    }

    fn evaluated_body_scripts(invocation: &InvocationBinding) -> Vec<&Script> {
        invocation
            .evaluated_body
            .as_deref()
            .filter(|region| region.valid())
            .map_or_else(Vec::new, |region| {
                region.phases.iter().map(|phase| &phase.script).collect()
            })
    }

    fn evaluated_body_scripts_mut(invocation: &mut InvocationBinding) -> Vec<&mut Script> {
        invocation
            .evaluated_body
            .as_deref_mut()
            .filter(|region| region.valid())
            .map_or_else(Vec::new, |region| {
                region
                    .phases
                    .iter_mut()
                    .map(|phase| &mut phase.script)
                    .collect()
            })
    }

    fn invocation_source_is_derived(invocation: &InvocationBinding) -> bool {
        invocation
            .source_binding
            .as_ref()
            .and_then(|binding| binding.source_origin())
            .is_some_and(|origin| {
                matches!(
                    origin.kind(),
                    tcl_names::origin::SourceOriginKind::Derived { .. }
                )
            })
    }

    fn invocation_lexer_config(
        invocation: &InvocationBinding,
        fallback: LexerConfig,
    ) -> LexerConfig {
        invocation
            .source_binding
            .as_ref()
            .and_then(|binding| binding.variable_context.invocation_dialect)
            .map_or(fallback, |native| {
                fallback.with_grammar(native.lexer_grammar)
            })
    }

    fn module_lexer_config(module: &ModuleFacts, config: LexerConfig) -> LexerConfig {
        module.source_entry.options().native_lexer_config(config)
    }

    fn module_invocation_dialect(
        module: &ModuleFacts,
    ) -> Option<tcl_native_model::InvocationDialect> {
        module.source_entry.invocation_dialect
    }

    fn module_retains_original_body(module: &ModuleFacts, id: ProcedureId) -> bool {
        module
            .original_native_declaration_body_units
            .contains_key(&id)
            || module
                .original_logical_declaration_body_units
                .contains_key(&id)
            || module
                .original_hosted_declaration_body_units
                .contains_key(&id)
            || module
                .original_authored_declaration_body_units
                .contains_key(&id)
    }
}

/// The operations over a command's tokens that read binding's records.
pub trait CommandTokensBinding: Sized {
    /// Relocate physical cells in retained source proofs; lexical spans and command allocations remain source-owned.
    fn relocate_variable_proofs(
        &mut self,
        relocation: &crate::var_resolve::VariableProofRelocation,
    );

    /// Refresh actual source ownership while preserving the lowered word layout.
    /// Synthetic iteration inputs contain a selected argv projection, rather
    /// than the original command's entire argument vector. Source restoration
    /// must neither replace that projection nor make it execute again.
    fn restore_source_proofs(&mut self, original: &Self);

    /// Attach proved script semantics without changing invocation tokens.
    #[must_use]
    fn with_evaluated_body(self, region: crate::execution_region::EvaluatedBodyRegion) -> Self;

    /// Retain the shared command owner's answer, including explicit uncertainty.
    #[must_use]
    fn with_source_binding(self, binding: crate::command_binding::SourceInvocationBinding) -> Self;

    /// Resolve a retained read by its exact source reference and spelling.
    /// The invocation context is sampled later and cannot replace this query.
    #[must_use]
    fn variable_access_at(
        &self,
        source: &SourceSite,
        spelling: &str,
    ) -> Option<&crate::command_binding::SourceVariableAccess>;

    /// Query a unique original read site without interpreting a compatibility
    /// spelling. Conflicting records at that exact site remain unresolved.
    #[must_use]
    fn variable_access_for_site(
        &self,
        source: &SourceSite,
    ) -> Option<&crate::command_binding::SourceVariableAccess>;

    /// The nested proofs for writing; a list still shared with another
    /// command's tokens is copied first.
    fn nested_bindings_mut(
        &mut self,
    ) -> &mut Vec<(u32, crate::command_binding::SourceInvocationBinding)>;

    /// Inherit exact nested dispatch proofs from the owning source invocation.
    /// A missing or non-source nested site stays explicitly unknown when the
    /// parent was queried; it never recovers meaning from a written head.
    fn inherit_nested_bindings(&mut self, parent: &Self);

    /// The shared command owner's answer for this invocation, if retained.
    #[must_use]
    fn source_binding(&self) -> Option<&super::SourceInvocationBinding>;

    /// The nested dispatch proofs, keyed by each nested head's source offset.
    #[must_use]
    fn nested_bindings(&self) -> &[(u32, super::SourceInvocationBinding)];

    /// Whether this snapshot explicitly declines a unique registry target.
    ///
    /// This is distinct from an old snapshot that has never been queried.
    #[must_use]
    fn has_unproved_source_binding(&self) -> bool;

    /// Return an attached execution plan only when its routing is complete.
    ///
    /// Consumers use this fact to avoid recovering script effects a second time.
    #[must_use]
    fn evaluated_body(&self) -> Option<&crate::execution_region::EvaluatedBodyRegion>;
}

impl CommandTokensBinding for CommandTokens {
    /// Relocate physical cells in retained source proofs; lexical spans and command allocations remain source-owned.
    fn relocate_variable_proofs(
        &mut self,
        relocation: &crate::var_resolve::VariableProofRelocation,
    ) {
        if let Some(binding) = &mut self.facts.source_binding {
            binding.relocate_variable_proofs(relocation);
        }
        for (_, binding) in self.nested_bindings_mut() {
            binding.relocate_variable_proofs(relocation);
        }
        for access in &mut self.facts.variable_accesses {
            *access = access.relocated_variables(relocation);
        }
    }

    /// Refresh actual source ownership while preserving the lowered word layout.
    /// Synthetic iteration inputs contain a selected argv projection, rather
    /// than the original command's entire argument vector. Source restoration
    /// must neither replace that projection nor make it execute again.
    fn restore_source_proofs(&mut self, original: &Self) {
        self.facts
            .hosted_taint_context
            .clone_from(&original.facts.hosted_taint_context);
        self.facts
            .source_binding
            .clone_from(&original.facts.source_binding);
        self.facts
            .nested_bindings
            .clone_from(&original.facts.nested_bindings);
        self.facts
            .variable_accesses
            .clone_from(&original.facts.variable_accesses);
    }

    /// Attach proved script semantics without changing invocation tokens.
    fn with_evaluated_body(mut self, region: crate::execution_region::EvaluatedBodyRegion) -> Self {
        self.facts.evaluated_body = region.valid().then(|| Box::new(region));
        self
    }

    /// Retain the shared command owner's answer, including explicit uncertainty.
    fn with_source_binding(
        mut self,
        binding: crate::command_binding::SourceInvocationBinding,
    ) -> Self {
        self.facts.source_binding = Some(binding);
        self
    }

    /// Resolve a retained read by its exact source reference and spelling.
    /// The invocation context is sampled later and cannot replace this query.
    fn variable_access_at(
        &self,
        source: &SourceSite,
        spelling: &str,
    ) -> Option<&crate::command_binding::SourceVariableAccess> {
        crate::command_binding::SourceVariableAccess::find_at_source(
            &self.facts.variable_accesses,
            source,
            spelling,
        )
    }

    /// Query a unique original read site without interpreting a compatibility
    /// spelling. Conflicting records at that exact site remain unresolved.
    fn variable_access_for_site(
        &self,
        source: &SourceSite,
    ) -> Option<&crate::command_binding::SourceVariableAccess> {
        crate::command_binding::SourceVariableAccess::find_at_site(
            &self.facts.variable_accesses,
            source,
        )
    }

    /// The nested proofs for writing; a list still shared with another
    /// command's tokens is copied first.
    fn nested_bindings_mut(
        &mut self,
    ) -> &mut Vec<(u32, crate::command_binding::SourceInvocationBinding)> {
        std::sync::Arc::make_mut(&mut self.facts.nested_bindings)
    }

    /// Inherit exact nested dispatch proofs from the owning source invocation.
    /// A missing or non-source nested site stays explicitly unknown when the
    /// parent was queried; it never recovers meaning from a written head.
    fn inherit_nested_bindings(&mut self, parent: &Self) {
        self.facts
            .hosted_taint_context
            .clone_from(&parent.facts.hosted_taint_context);
        self.facts
            .nested_bindings
            .clone_from(&parent.facts.nested_bindings);
        self.facts
            .variable_accesses
            .clone_from(&parent.facts.variable_accesses);
        if parent.facts.source_binding.is_none() {
            return;
        }
        let offset = self
            .words()
            .first()
            .filter(|word| word.source().provenance == Provenance::Source)
            .map(|word| word.source().span.start());
        self.facts.source_binding = Some(
            offset
                .and_then(|offset| {
                    parent
                        .facts
                        .nested_bindings
                        .iter()
                        .find(|(site, _)| *site == offset)
                        .map(|(_, binding)| binding.clone())
                })
                .unwrap_or_else(crate::command_binding::SourceInvocationBinding::unknown),
        );
    }

    /// Whether this snapshot explicitly declines a unique registry target.
    ///
    /// This is distinct from an old snapshot that has never been queried.
    fn source_binding(&self) -> Option<&super::SourceInvocationBinding> {
        self.facts.source_binding.as_ref()
    }

    fn nested_bindings(&self) -> &[(u32, super::SourceInvocationBinding)] {
        &self.facts.nested_bindings
    }

    fn has_unproved_source_binding(&self) -> bool {
        self.facts.source_binding.as_ref().is_some_and(|binding| {
            binding
                .proved_execution_target()
                .is_none_or(|target| !target.registry_backed)
        })
    }

    /// Return an attached execution plan only when its routing is complete.
    ///
    /// Consumers use this fact to avoid recovering script effects a second time.
    fn evaluated_body(&self) -> Option<&crate::execution_region::EvaluatedBodyRegion> {
        self.facts
            .evaluated_body
            .as_deref()
            .filter(|region| region.valid())
    }
}

/// The module operations that read binding's records.
pub trait ModuleBinding {
    /// The analysis entry binding selected for this module.
    #[must_use]
    fn source_entry(&self) -> &super::SourceAnalysisEntry;

    /// Selected original procedure formal topology for one Module-owned body.
    /// This is source argument structure only and grants no activation/frame.
    fn original_source_formal_topology(
        &self,
        body_id: ProcedureId,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<crate::signature_scan::formal_parameters::SourceProcedureFormalTopology>;

    /// Original procedure syntax under this Module issuer, including retained
    /// declaration bodies. Lambdas and installed-only units are separate purposes.
    fn original_source_procedure_bodies(&self) -> impl Iterator<Item = (&ProcedureId, &Procedure)>;

    /// Bodies available for compiling a definition-time runtime entry. Original
    /// Native cards retain source syntax only: the allocating invocation still
    /// performs publication, and direct-call/frame authority is independent.
    fn native_source_procedure_bodies_for_compilation(
        &self,
    ) -> impl Iterator<Item = (&ProcedureId, &Procedure)>;

    /// Select only the exact allocating source instruction before validating
    /// its retained Native body, so unrelated bodies need no deep comparison.
    fn native_source_procedure_bodies_for_compilation_at_declaration<'a>(
        &'a self,
        site: &'a tcl_names::command::CommandAllocationSite,
        span: Span,
    ) -> impl Iterator<Item = (&'a ProcedureId, &'a Procedure)>;

    /// Every body with an issued summary coordinate: the original source
    /// procedures and the recovered procedure bodies.
    fn summary_procedure_bodies(&self) -> impl Iterator<Item = (&ProcedureId, &Procedure)>;

    /// The recovered body a procedure target's exact implementation
    /// allocation selects. An allocation shared by more than one body declines.
    fn recovered_procedure_for_target(
        &self,
        target: &super::SourceCommandTarget,
    ) -> Option<(ProcedureId, &Procedure)>;

    /// Report an original body's source label after its actual issued ID and
    /// retained Module source owner agree. Equal labels retain separate IDs;
    /// this projection selects no callable, binding, namespace or Native entry.
    fn original_procedure_report_label(
        &self,
        body: ProcedureId,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<&str>;

    /// Conditional source allocation lookup; no callable publication or Native
    /// entry follows from an original declaration retained only for analysis.
    fn original_source_procedure_for_target(
        &self,
        target: &super::SourceCommandTarget,
    ) -> Option<(ProcedureId, &Procedure)>;

    /// The source procedure a target's exact implementation allocation selects:
    /// an original source body when one matches, else a recovered body.
    fn source_procedure_for_target(
        &self,
        target: &super::SourceCommandTarget,
    ) -> Option<(ProcedureId, &Procedure)>;

    /// Native parameter activation grammar. Unknown execution axes abstain;
    /// assistance list syntax cannot select a procedure's binding protocol.
    fn parameter_grammar(&self) -> Option<tcl_dialect::ParameterGrammar>;
}

impl ModuleBinding for Module {
    fn source_entry(&self) -> &super::SourceAnalysisEntry {
        &self.facts.source_entry
    }

    fn original_source_formal_topology(
        &self,
        body_id: ProcedureId,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<crate::signature_scan::formal_parameters::SourceProcedureFormalTopology> {
        self.facts
            .retained_source_bindings
            .as_ref()?
            .original_procedure_formals_for_module(self, body_id, registry)
    }

    fn original_source_procedure_bodies(&self) -> impl Iterator<Item = (&ProcedureId, &Procedure)> {
        self.procedures
            .iter()
            .filter(|(id, _)| self.procedure_ids.owns(**id))
            .chain(
                self.original_declaration_body_units
                    .iter()
                    .filter_map(|(id, allocation)| {
                        let procedure = self.body_units.get(id)?;
                        (self.procedure_ids.owns(*id)
                            && procedure.body_kind == ProcedureBodyKind::OriginalDeclaration
                            && procedure.declaration_site.as_ref() == Some(&allocation.site)
                            && allocation.matches_source_declaration_image(
                                &self.source,
                                allocation.site.offset,
                            ))
                        .then_some((id, procedure))
                    }),
            )
            .chain(
                self.facts
                    .original_native_declaration_body_units
                    .iter()
                    .filter_map(|(id, card)| {
                        let procedure = self.body_units.get(id)?;
                        (self.procedure_ids.owns(*id) && card.matches_procedure(self, procedure))
                            .then_some((id, procedure))
                    }),
            )
            .chain(
                self.facts
                    .original_logical_declaration_body_units
                    .iter()
                    .filter_map(|(id, card)| {
                        let procedure = self.body_units.get(id)?;
                        (self.procedure_ids.owns(*id) && card.matches_procedure(self, procedure))
                            .then_some((id, procedure))
                    }),
            )
            .chain(
                self.facts
                    .original_authored_declaration_body_units
                    .iter()
                    .filter_map(|(id, card)| {
                        let procedure = self.body_units.get(id)?;
                        (self.procedure_ids.owns(*id) && card.matches_procedure(self, procedure))
                            .then_some((id, procedure))
                    }),
            )
            .chain(
                self.facts
                    .original_hosted_declaration_body_units
                    .iter()
                    .filter_map(|(id, card)| {
                        let procedure = self.body_units.get(id)?;
                        (self.procedure_ids.owns(*id)
                            && card.matches_procedure(self, procedure, self.resolved_registry()))
                        .then_some((id, procedure))
                    }),
            )
    }

    fn native_source_procedure_bodies_for_compilation(
        &self,
    ) -> impl Iterator<Item = (&ProcedureId, &Procedure)> {
        self.procedures
            .iter()
            .filter(|(id, _)| self.procedure_ids.owns(**id))
            .chain(
                self.facts
                    .original_native_declaration_body_units
                    .iter()
                    .filter_map(|(id, card)| {
                        let procedure = self.body_units.get(id)?;
                        (self.procedure_ids.owns(*id) && card.matches_procedure(self, procedure))
                            .then_some((id, procedure))
                    }),
            )
    }

    fn native_source_procedure_bodies_for_compilation_at_declaration<'a>(
        &'a self,
        site: &'a tcl_names::command::CommandAllocationSite,
        span: Span,
    ) -> impl Iterator<Item = (&'a ProcedureId, &'a Procedure)> {
        self.procedures
            .at_declaration(site)
            .filter(move |(id, procedure)| self.procedure_ids.owns(**id) && procedure.span == span)
            .chain(
                self.facts
                    .original_native_declaration_body_units
                    .iter()
                    .filter_map(move |(id, card)| {
                        let procedure = self.body_units.get(id)?;
                        (procedure.declaration_site.as_ref() == Some(site)
                            && card.source_declaration_span() == Some(span)
                            && self.procedure_ids.owns(*id)
                            && card.matches_procedure(self, procedure))
                        .then_some((id, procedure))
                    }),
            )
    }

    fn summary_procedure_bodies(&self) -> impl Iterator<Item = (&ProcedureId, &Procedure)> {
        self.original_source_procedure_bodies()
            .chain(self.recovered_procedure_bodies())
    }

    fn recovered_procedure_for_target(
        &self,
        target: &super::SourceCommandTarget,
    ) -> Option<(ProcedureId, &Procedure)> {
        if target.registry_backed || target.kind != tcl_names::command::BindingKind::Proc {
            return None;
        }
        let allocation = target.implementation_allocation.as_ref()?;
        let mut matching = self.recovered_procedure_bodies().filter(|(id, _)| {
            self.installed_procedure_body_units
                .get(id)
                .or_else(|| self.original_declaration_body_units.get(id))
                == Some(allocation)
        });
        let (id, procedure) = matching.next()?;
        matching.next().is_none().then_some((*id, procedure))
    }

    fn original_procedure_report_label(
        &self,
        body: ProcedureId,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<&str> {
        self.procedure_ids.owns(body).then_some(())?;
        let retained = self.facts.retained_source_bindings.as_ref()?;
        retained.positioned_for_module(self, registry)?;
        let mut matches = self
            .original_source_procedure_bodies()
            .filter(|(id, _)| **id == body);
        let (_, procedure) = matches.next()?;
        matches.next().is_none().then_some(())?;
        retained
            .matches_original_procedure_summary(body, procedure)
            .then_some(())?;
        if let Some(card) = self
            .facts
            .original_authored_declaration_body_units
            .get(&body)
        {
            return card.reporting_label(self, procedure);
        }
        Some(&procedure.qualified_name)
    }

    fn original_source_procedure_for_target(
        &self,
        target: &super::SourceCommandTarget,
    ) -> Option<(ProcedureId, &Procedure)> {
        if target.registry_backed || target.kind != tcl_names::command::BindingKind::Proc {
            return None;
        }
        let allocation = target.implementation_allocation.as_ref()?;
        let mut matching = self
            .original_source_procedure_bodies()
            .filter(|(_, procedure)| {
                procedure.declaration_site.as_ref() == Some(&allocation.site)
                    && allocation
                        .matches_source_declaration_image(&self.source, allocation.site.offset)
                    && target
                        .matches_authored_implementation_image(&self.source, allocation.site.offset)
            });
        let (id, procedure) = matching.next()?;
        self.procedure_ids.owns(*id).then_some(())?;
        matching.next().is_none().then_some((*id, procedure))
    }

    fn source_procedure_for_target(
        &self,
        target: &super::SourceCommandTarget,
    ) -> Option<(ProcedureId, &Procedure)> {
        if target.registry_backed || target.kind != tcl_names::command::BindingKind::Proc {
            return None;
        }
        let allocation = target.implementation_allocation.as_ref()?;
        let (id, procedure) = self.source_procedure_for_allocation(allocation)?;
        target
            .matches_authored_implementation_image(&self.source, procedure.span.start())
            .then_some((id, procedure))
    }

    fn parameter_grammar(&self) -> Option<tcl_dialect::ParameterGrammar> {
        if self.facts.source_entry.native_entry.is_some() {
            return self
                .facts
                .source_entry
                .options()
                .logical_invocation_dialect()?
                .parameter_grammar();
        }
        self.facts.source_entry.invocation_dialect.map_or_else(
            || {
                self.resolved_profile().and_then(|profile| {
                    tcl_native_model::InvocationDialect::of_profile(profile).parameter_grammar()
                })
            },
            tcl_native_model::InvocationDialect::parameter_grammar,
        )
    }
}

/// The binding-site operation that reads binding's variable proofs.
pub trait CommandBindingSiteBinding {
    /// Relocate physical variable proof while retaining the consumed dispatch and lexical site.
    fn relocate_variable_proofs(
        &mut self,
        relocation: &crate::var_resolve::VariableProofRelocation,
    );
}

impl CommandBindingSiteBinding for CommandBindingSite {
    fn relocate_variable_proofs(
        &mut self,
        relocation: &crate::var_resolve::VariableProofRelocation,
    ) {
        if let Some(context) = &self.variable_context {
            self.variable_context = Some(Arc::new(context.relocated(relocation)));
        }
        if let Some(frame) = &self.variable_frame {
            self.variable_frame = Some(relocation.frame(frame));
        }
        if let Some(tokens) = &mut self.source_tokens {
            tokens.relocate_variable_proofs(relocation);
        }
    }
}

/// The `when` body's conditional connection entry, which binding resolves.
pub trait IrulesEventBodyBinding {
    /// The event's conditional entry, when `body` is this event's body
    /// lowered again under `config` and `registry` at its own offset.
    fn conditional_lattice_entry(
        &self,
        body: &super::ir::Script,
        config: LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<crate::var_resolve::ResolveContext>;

    /// The event's conditional connection entry.
    fn conditional_entry(&self) -> crate::var_resolve::ResolveContext;
}

impl IrulesEventBodyBinding for super::ir::SourceIrulesEventBody {
    fn conditional_lattice_entry(
        &self,
        body: &super::ir::Script,
        config: LexerConfig,
        registry: tcl_registry::facts::FactView<'_>,
    ) -> Option<crate::var_resolve::ResolveContext> {
        if config != self.lexer_config().nested().normalized()
            || *self.registry_key() != registry.snapshot().semantic_key()
        {
            return None;
        }
        let mut expected = self.body().clone();
        tcl_ir::rebase::rebase_script(&mut expected, -i64::from(self.declaration().start()));
        (expected == *body).then(|| self.conditional_entry())
    }

    fn conditional_entry(&self) -> crate::var_resolve::ResolveContext {
        crate::var_resolve::event_resolve_context(self.event())
    }
}

/// Method lookup by a binding receiver entry.
pub trait MethodInventoryBinding {
    /// The unique method a receiver entry's declaration, body and formals select.
    fn for_original_entry(
        &self,
        entry: &super::SourceReceiverMethodEntry,
    ) -> Option<(ProcedureId, &super::ir::MethodDef)>;
}

impl MethodInventoryBinding for super::ir::MethodInventory {
    fn for_original_entry(
        &self,
        entry: &super::SourceReceiverMethodEntry,
    ) -> Option<(ProcedureId, &super::ir::MethodDef)> {
        if entry.is_native_class_delegate() {
            return None;
        }
        let kind = match entry.receiver() {
            super::SourceMethodReceiver::Instance => tcl_ir::MethodKind::Method,
            super::SourceMethodReceiver::Class => tcl_ir::MethodKind::ClassMethod,
        };
        let mut matches = self.iter().filter(|(_, method)| {
            method.kind == kind
                && method
                    .span
                    .is_some_and(|span| span.start() == entry.declaration().offset)
                && method.body.executed_source.as_deref() == Some(entry.body())
                && method
                    .params
                    .iter()
                    .map(String::as_str)
                    .eq(entry.formals().iter().map(|(name, _)| name.as_str()))
        });
        let (id, method) = matches.next()?;
        matches.next().is_none().then_some((*id, method))
    }
}
