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

//! Retained metadata for source lattice projection, independently of execution.

use crate::compilation_unit::FunctionUnit;
use std::collections::HashMap;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_binding::registry_invocation::InvocationMetadataContext;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_dialect::DialectProfile;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;

mod authored_body;

/// Original invocation geometry retained by the diagnostic that selected a sink.
/// It supplies source correspondence, independently of rendered sink labels,
/// execution, runtime binding identity or permission to rewrite an evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TaintSinkSource {
    words: Vec<tcl_lexer::NativeWord>,
    input: ResolvedAnalysisInput,
}

impl TaintSinkSource {
    pub(super) fn for_original_invocation(
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        source: TaintSourceContext<'_>,
    ) -> Option<Self> {
        let input = source.metadata?.source_analysis_input()?;
        let binding = tokens.source_binding()?;
        let config = binding.original_lexer_config_for_tokens(tokens)?;
        if config != input.lexer_config() || config != source.config {
            return None;
        }
        let metadata = binding.original_invocation_metadata_for_module(
            tokens,
            source.module?,
            input.borrowed_context_registry().commands().facts(),
        )?;
        if metadata.source_analysis_input() != Some(input) {
            return None;
        }
        let image = binding.original_argument_source_image(tokens)?;
        let (segment, original) = binding.original_recorded_command()?;
        if original.words() != tokens.words() {
            return None;
        }
        let words = tcl_binding::registry_invocation::original_native_compiler_words(
            image,
            tokens.words(),
            segment.argv.first()?.span.start(),
            config,
        )?;
        Some(Self {
            words,
            input: input.clone(),
        })
    }

    /// Compare the current caller's genuine whole vector and complete input.
    /// Arbitrary spelling, a nearby span or a label cannot reconstruct this subject.
    #[must_use]
    pub fn matches_original_words(
        &self,
        words: &[tcl_lexer::NativeWord],
        input: &ResolvedAnalysisInput,
    ) -> bool {
        &self.input == input && self.words == words
    }

    /// The retained original whole words, without a dispatch or edit grant.
    #[must_use]
    pub fn original_words(&self) -> &[tcl_lexer::NativeWord] {
        &self.words
    }
}

/// Source policy accompanying each projection. Actual missing or mismatched
/// input remains unavailable; only explicitly standalone callers use a label.
#[derive(Clone, Copy)]
pub(crate) struct TaintSourceContext<'a> {
    pub(super) metadata: Option<InvocationMetadataContext<'a>>,
    pub(super) config: LexerConfig,
    pub(super) dialect: Option<&'static DialectProfile>,
    standalone: bool,
    module: Option<&'a tcl_binding::command_binding::ir::Module>,
    body_id: Option<tcl_binding::command_binding::ir::ProcedureId>,
    module_owner: Option<&'a tcl_binding::command_binding::RetainedSourceModuleBindings>,
    authored_body: Option<authored_body::AuthoredBodyTaintContext<'a>>,
    solved: Option<&'a crate::taint_interproc::InterprocTaintResult>,
    /// The innermost replayed script that holds the function.
    replayed: Option<&'a ReplayedScript<'a>>,
}

/// A script that is being read again, inside any others.
pub(super) struct ReplayedScript<'a> {
    source: &'a str,
    seeds: &'a HashMap<String, super::TaintLattice>,
    outer: Option<&'a Self>,
    depth: u32,
}

impl<'a> ReplayedScript<'a> {
    /// `None` when an enclosing replay already reads `source` with the same
    /// values, so that reading it once more finds nothing new.
    pub(super) fn within(
        outer: Option<&'a Self>,
        source: &'a str,
        seeds: &'a HashMap<String, super::TaintLattice>,
    ) -> Option<Self> {
        let mut enclosing = outer;
        while let Some(replay) = enclosing {
            if replay.source == source && replay.seeds == seeds {
                return None;
            }
            enclosing = replay.outer;
        }
        Some(Self {
            source,
            seeds,
            outer,
            depth: outer.map_or(1, |outer| outer.depth + 1),
        })
    }
}

pub(crate) type ProcedureSummaries = std::collections::HashMap<
    tcl_binding::command_binding::ir::ProcedureId,
    crate::taint_interproc::ProcTaintSummary,
>;

impl<'a> TaintSourceContext<'a> {
    /// Whether the document defines a procedure whose simple name is `name`.
    pub(super) fn defines_command(self, name: &str) -> bool {
        self.module.is_some_and(|module| {
            module
                .procedures
                .values()
                .any(|procedure| tcl_syntax::naming::key_tail(&procedure.name) == name)
        })
    }

    pub(crate) const fn metadata_context(self) -> Option<InvocationMetadataContext<'a>> {
        self.metadata
    }

    pub(crate) const fn dialect(self) -> Option<&'static DialectProfile> {
        self.dialect
    }

    pub(crate) const fn lexer_config(self) -> LexerConfig {
        self.config
    }

    /// Retained entry for classifying an incoming physical global address.
    /// Availability and standalone source policy cannot supply this origin.
    pub(super) fn incoming_native_global_context(
        self,
    ) -> Option<(
        &'a tcl_runtime_api::NativeCompilationEntry,
        &'static DialectProfile,
    )> {
        let input = self.metadata?.source_analysis_input()?;
        let module = self.module?;
        if module.source_entry().unknown_entry {
            return None;
        }
        let entry = module.source_entry().native_entry.as_deref()?;
        let profile = input.unit_profile();
        (entry.profile == profile.cache_key()).then_some((entry, profile))
    }

    pub(crate) fn for_input(
        registry: FactView<'_>,
        input: Option<&'a ResolvedAnalysisInput>,
        config: LexerConfig,
    ) -> Self {
        Self {
            metadata: input.and_then(|input| {
                InvocationMetadataContext::for_source_input(
                    registry,
                    input,
                    config,
                    Some(input.unit_profile()),
                )
            }),
            config,
            dialect: input.map(ResolvedAnalysisInput::unit_profile),
            standalone: false,
            module: None,
            body_id: None,
            module_owner: None,
            authored_body: None,
            solved: None,
            replayed: None,
        }
    }

    /// Reborrow explicit standalone compatibility only for this actual CU's
    /// current top-level graph and individually retained source carriers.
    /// Supplied or withdrawn metadata never selects this compatibility path.
    pub(crate) fn for_unit_function(
        registry: FactView<'_>,
        unit: &'a crate::compilation_unit::CompilationUnit,
        function: &'a FunctionUnit,
    ) -> Self {
        let source = Self::for_module_function(registry, &unit.ir_module, function);
        let module = &unit.ir_module;
        if function.body_id.is_some()
            || !module.source_entry().metadata_context.is_standalone()
            || !function.cfg.facts.metadata_context.is_standalone()
            || module.dialect_profile != registry.profile()
            || !crate::ssa_source_view::current_authored_analysis_function(unit, function, registry)
            || !function.has_original_semantic_value_owner()
            || function
                .semantic_value_projection
                .retained_registry()
                .is_none_or(|held| {
                    held.snapshot().semantic_key() != registry.snapshot().semantic_key()
                })
            || !original_unit_source_graph(function, source.module_owner)
        {
            return source;
        }
        let Some(selection) = module
            .source_entry()
            .metadata_context
            .metadata_context(registry)
        else {
            return source;
        };
        Self {
            metadata: selection.context(),
            standalone: true,
            ..source
        }
    }

    /// Current authored bodies select only their separate MAY diagnostic purpose.
    /// Supplied/withdrawn contexts retain their general constructor's refusal.
    pub(crate) fn for_unit_may(
        registry: FactView<'_>,
        unit: &'a crate::compilation_unit::CompilationUnit,
        function: &'a FunctionUnit,
    ) -> Self {
        let source = Self::for_unit_function(registry, unit, function);
        if source.metadata.is_some() || source.standalone {
            return source;
        }
        let Some(body) = authored_body::AuthoredBodyTaintContext::capture(unit, function, registry)
        else {
            return source;
        };
        Self {
            authored_body: Some(body),
            module: Some(&unit.ir_module),
            module_owner: unit.ir_module.facts.retained_source_bindings.as_deref(),
            ..source
        }
    }

    pub(super) fn authored_body_formal(
        self,
        ssa: &tcl_lowering::ssa::SsaFunction,
        name: &str,
    ) -> bool {
        self.authored_body
            .is_some_and(|body| body.has_formal(ssa, name))
    }

    pub(super) const fn has_authored_body(self) -> bool {
        self.authored_body.is_some()
    }

    pub(super) fn authored_body_sink(
        self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        registry: FactView<'_>,
    ) -> Option<tcl_binding::registry_invocation::AuthoredSourceTaintInvocation> {
        self.authored_body?.sink_invocation(tokens, registry)
    }

    pub(crate) fn formals_for_unit_body(
        unit: &'a crate::compilation_unit::CompilationUnit,
        body: tcl_binding::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<tcl_binding::signature_scan::formal_parameters::SourceProcedureFormalTopology> {
        use tcl_binding::signature_scan::formal_parameters::SourceProcedureFormalTopology;
        if unit
            .ir_module
            .facts
            .original_authored_declaration_body_units
            .contains_key(&body)
        {
            let function = unit.function_for_body(Some(body))?;
            if Self::for_module_function(registry, &unit.ir_module, function)
                .metadata
                .is_some()
            {
                return unit
                    .ir_module
                    .original_source_formal_topology(body, registry);
            }
            return Some(SourceProcedureFormalTopology::Authored(
                authored_body::AuthoredBodyTaintContext::capture(unit, function, registry)?
                    .formals()?,
            ));
        }
        unit.ir_module
            .original_source_formal_topology(body, registry)
    }

    pub(crate) fn for_module(
        registry: FactView<'_>,
        module: &'a tcl_binding::command_binding::ir::Module,
    ) -> Self {
        let module_owner = module
            .facts
            .retained_source_bindings
            .as_deref()
            .filter(|owner| owner.matches_module(module, registry));
        Self {
            metadata: module_owner
                .and_then(|_| InvocationMetadataContext::for_module(registry, module)),
            config: module.lexer_config,
            dialect: module.dialect_profile,
            standalone: false,
            module: module_owner.map(|_| module),
            body_id: None,
            module_owner,
            authored_body: None,
            solved: None,
            replayed: None,
        }
    }

    pub(crate) fn for_function(registry: FactView<'_>, function: &'a FunctionUnit) -> Self {
        Self::for_input(
            registry,
            function.source_metadata_input(),
            function.source_lexer_config(),
        )
    }

    pub(crate) fn for_module_function(
        registry: FactView<'_>,
        module: &'a tcl_binding::command_binding::ir::Module,
        function: &'a FunctionUnit,
    ) -> Self {
        let source = Self::for_module(registry, module);
        Self {
            metadata: source
                .metadata
                .and_then(|_| function.invocation_metadata_context_for_module(registry, module)),
            module: source.module,
            body_id: function.body_id,
            module_owner: source.module_owner,
            ..Self::for_function(registry, function)
        }
    }

    /// Independently requested scalar analysis; never a missing-input fallback.
    pub(crate) fn standalone(
        registry: FactView<'_>,
        dialect: Option<&'static DialectProfile>,
    ) -> Self {
        let dialect = dialect.or_else(|| registry.profile());
        Self {
            metadata: dialect
                .map(tcl_registry::model::semantic::SemanticContext::for_profile)
                .map(InvocationMetadataContext::from),
            config: LexerConfig::for_profile(dialect),
            dialect,
            standalone: true,
            module: None,
            body_id: None,
            module_owner: None,
            authored_body: None,
            solved: None,
            replayed: None,
        }
    }

    /// Attach the return summaries the supplied taints were solved under.
    pub(crate) const fn with_solved_taints(
        self,
        solved: Option<&'a crate::taint_interproc::InterprocTaintResult>,
    ) -> Self {
        Self { solved, ..self }
    }

    pub(super) const fn within_replay(self, replayed: Option<&'a ReplayedScript<'a>>) -> Self {
        Self { replayed, ..self }
    }

    pub(super) const fn replayed(self) -> Option<&'a ReplayedScript<'a>> {
        self.replayed
    }

    /// How many replayed scripts hold the function.
    pub(super) const fn script_depth(self) -> u32 {
        match self.replayed {
            Some(replay) => replay.depth,
            None => 0,
        }
    }

    pub(crate) fn procedure_summaries(self) -> Option<&'a ProcedureSummaries> {
        Some(&self.solved?.summaries)
    }

    /// Whether some body stores input under the name that `reference` reads,
    /// in a global that it links by a computed name.
    pub(super) fn reads_linked_input(self, reference: &str) -> bool {
        let name = super::linked_globals::access_name(reference);
        self.solved
            .is_some_and(|solved| solved.linked_input.contains(name))
    }

    pub(crate) fn instance_classes(self) -> Option<&'a super::LocalInstanceClasses> {
        self.solved?.instance_classes.get(&self.body_id)
    }

    pub(crate) const fn module(self) -> Option<&'a tcl_binding::command_binding::ir::Module> {
        self.module
    }
    pub(crate) const fn body_id(self) -> Option<tcl_binding::command_binding::ir::ProcedureId> {
        self.body_id
    }
    pub(crate) fn procedure_ids(
        self,
        tokens: &tcl_binding::command_binding::ir::CommandTokens,
        word: &str,
        registry: FactView<'_>,
    ) -> Option<Vec<tcl_binding::command_binding::ir::ProcedureId>> {
        tcl_binding::native::original_source_procedure_ids_for_word_for_module(
            tokens,
            word,
            self.module?,
            registry,
        )
    }

    pub(super) const fn module_owner(
        self,
    ) -> Option<&'a tcl_binding::command_binding::RetainedSourceModuleBindings> {
        self.module_owner
    }

    pub(super) const fn allows_nominal_metadata(self) -> bool {
        self.standalone
    }
}

/// Check the current graph against every retained source point, including
/// synthetic operations. Missing or foreign original carriers remain absent.
fn original_unit_source_graph(
    function: &FunctionUnit,
    owner: Option<&tcl_binding::command_binding::RetainedSourceModuleBindings>,
) -> bool {
    let Some(owner) = owner else {
        return false;
    };
    let Some(points) = function.ssa.point_contexts.as_ref() else {
        return false;
    };
    if !function.ssa.has_current_source_cfg_topology(&function.cfg)
        || function.ssa.blocks.len() != function.cfg.blocks.len()
        || function.ssa.blocks.iter().any(|(block, ssa)| {
            function.cfg.blocks.get(block).is_none_or(|cfg| {
                ssa.statements.len() != cfg.statements.len()
                    || ssa
                        .statements
                        .iter()
                        .zip(&cfg.statements)
                        .any(|(ssa, cfg)| &ssa.statement != cfg)
            })
        })
    {
        return false;
    }
    let inventory = points.source_token_inventory();
    if function.cfg.blocks.iter().any(|(&block, cfg)| {
        cfg.statements.iter().enumerate().any(|(index, statement)| {
            statement.synthetic_marker().is_none() && !inventory.contains_key(&(block, index))
        })
    }) {
        return false;
    }
    !inventory.is_empty()
        && inventory.iter().all(|(&(block, index), tokens)| {
            function.cfg.source_input_tokens_at(block, index) == Some(tokens)
                && owner.owns_original_tokens(tokens)
        })
}

/// Independently reusable source-lattice inputs. The retained context owns
/// metadata selection; argument and result obligations remain separate.
#[derive(Clone, Copy)]
pub(crate) struct TaintPropagationInputs<'a> {
    pub(crate) registry: FactView<'a>,
    pub(crate) rendered_props: Option<
        &'a std::collections::HashMap<
            tcl_lowering::ssa::ValueKey,
            crate::rendered_properties::RenderedValueProps,
        >,
    >,
    pub(crate) interproc: Option<&'a crate::interprocedural::InterproceduralAnalysis>,
    pub(crate) source: TaintSourceContext<'a>,
    pub(crate) param_taints: Option<&'a HashMap<String, super::TaintLattice>>,
    pub(crate) taint_summaries: Option<
        &'a std::collections::HashMap<
            tcl_binding::command_binding::ir::ProcedureId,
            crate::taint_interproc::ProcTaintSummary,
        >,
    >,
    pub(crate) instance_classes: &'a super::LocalInstanceClasses,
    /// What the unit stores in each namespace variable, once that is known.
    pub(crate) shared_stores: Option<&'a super::SharedStores>,
}
