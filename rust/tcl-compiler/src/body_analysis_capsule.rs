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

//! Retained compilation owners for per-body analysis and source edits.

use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tcl_binding::command_binding::ir;
use tcl_registry::facts::FactView;

use crate::compilation_unit::{CompilationUnit, FunctionUnit};
use crate::optimiser::Optimisation;
use tcl_binding::command_binding::ir::{Procedure, ProcedureId};
use tcl_binding::command_binding::ir_facts::ModuleBinding;

mod readonly_authored_coverage;

/// Carry each Installed lowering that readonly authored coverage pairs with
/// a readonly authored body unit in that unit. C Tcl creates one command per
/// evaluated `proc`, so the pair is one analysis unit; the Installed lowering
/// keeps its own body ID, function, prepared CFG and Source SSA summary.
pub(crate) fn carry_readonly_authored_lowerings(
    unit: &mut CompilationUnit,
    registry: FactView<'_>,
) {
    if let Some(coverage) =
        readonly_authored_coverage::ReadonlyAuthoredCoverage::pairs(unit, registry)
    {
        coverage.carry(unit);
    }
}

/// One actual body and its complete immutable compilation inputs.
#[derive(Debug, Clone)]
pub struct BodyAnalysisCapsule {
    unit: Arc<CompilationUnit>,
    body: ProcedureId,
    registry: tcl_registry::RegistrySnapshot,
    neutral: Option<Arc<ClosedBodyProjection>>,
}

#[derive(Debug, Clone)]
struct ClosedBodyProjection {
    declaration: NeutralDeclaration,
    body: ir::Script,
    function: FunctionUnit,
    summary: Option<crate::interprocedural::ProcSummary>,
    instance_classes: Option<tcl_model::class_factories::InstanceClassState>,
    tainted_global_writes: Option<std::collections::HashSet<String>>,
    analytical: Option<tcl_binding::command_binding::AnalyticalBodyCorrespondence>,
    module_facts: BodyModuleFacts,
    original_semantic_facts: tcl_analysis::semantic_analysis::SemanticAnalysisBundle,
}

impl PartialEq for ClosedBodyProjection {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            declaration,
            body,
            function,
            summary,
            instance_classes,
            tainted_global_writes,
            analytical,
            module_facts,
            original_semantic_facts,
        } = self;
        declaration == &other.declaration
            && body == &other.body
            && function == &other.function
            && summary == &other.summary
            && instance_classes == &other.instance_classes
            && tainted_global_writes == &other.tainted_global_writes
            && analytical == &other.analytical
            && module_facts == &other.module_facts
            && (original_semantic_facts == &other.original_semantic_facts
                || analytical
                    .as_ref()
                    .zip(other.analytical.as_ref())
                    .is_some_and(|(source, target)| {
                        original_semantic_facts.matches_rebound_source(
                            &other.original_semantic_facts,
                            source,
                            target,
                        )
                    }))
    }
}

fn validate_body_request_input(
    request: &crate::compilation_unit::LatticeRequest<'_>,
) -> Option<()> {
    let actual_input = request.module.source_metadata_input.as_ref()?;
    let supplied_input = request.source_metadata_input?;
    if (supplied_input != actual_input && supplied_input != &actual_input.for_nested_source())
        || request.lexer_config.nested().normalized()
            != supplied_input.lexer_config().nested().normalized()
    {
        return None;
    }
    Some(())
}

fn original_neutral_declaration(
    procedure: &ir::Procedure,
    native_card: Option<&tcl_binding::command_binding::OriginalNativeProcedureBody>,
) -> Option<NeutralDeclaration> {
    Some(NeutralDeclaration {
        publication: if native_card.is_some() {
            None
        } else {
            Some(procedure.publication.clone()?)
        },
        native_source_slot: native_card.map(|card| {
            (
                card.original_name_input().policy(),
                card.source_slot().clone(),
            )
        }),
        authored_source_slot: None,
        namespace: procedure.body.namespace_context.as_deref()?.clone(),
        written_name: procedure.name.clone(),
        display: procedure.qualified_name.clone(),
        parameters: procedure.params.clone(),
        parameters_text: procedure.params_raw.clone(),
        body_text: procedure.body_source.clone()?,
        kind: procedure.body_kind,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct NeutralDeclaration {
    publication: Option<tcl_binding::signature_scan::scope::SignatureSourceCommand>,
    native_source_slot: Option<(
        tcl_syntax::naming::NamePolicyProtocol,
        tcl_core_types::ByteCommandSlot,
    )>,
    authored_source_slot: Option<tcl_core_types::ByteCommandSlot>,
    namespace: tcl_names::namespace::SourceNamespaceKey,
    written_name: String,
    display: String,
    parameters: Vec<String>,
    parameters_text: String,
    body_text: String,
    kind: ir::ProcedureBodyKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BodyModuleFacts {
    mutations: tcl_binding::command_binding::ModuleCommandMutations,
    redefined: std::collections::HashSet<String>,
    namespace_imports: Vec<(String, String)>,
    namespace_exports: Vec<(String, String)>,
    traced_commands: std::collections::BTreeSet<String>,
    dynamic_trace: bool,
    traced_variables: std::collections::BTreeSet<String>,
    dynamic_variable_trace: bool,
    deferred_writes: ir::DeferredWrites,
    declared_frame_effects: ir::DeclaredFrameEffects,
    oo_evidence: ir::OoDefinitionEvidence,
}

impl BodyModuleFacts {
    fn retain(unit: &CompilationUnit) -> Self {
        let module = &unit.ir_module;
        Self {
            mutations: unit.command_mutations.clone(),
            redefined: module.redefined_procedures.clone(),
            namespace_imports: module.namespace_imports.clone(),
            namespace_exports: module.namespace_exports.clone(),
            traced_commands: module.traced_commands.clone(),
            dynamic_trace: module.has_dynamic_trace,
            traced_variables: module.traced_variables.clone(),
            dynamic_variable_trace: module.has_dynamic_variable_trace,
            deferred_writes: module.deferred_writes.clone(),
            declared_frame_effects: module.declared_frame_effects.clone(),
            oo_evidence: module.oo_evidence,
        }
    }
}

impl BodyAnalysisCapsule {
    /// Retain a source-corresponding body without deriving an identity from its name.
    #[must_use]
    pub fn retain(
        unit: Arc<CompilationUnit>,
        body: ProcedureId,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let module = &unit.ir_module;
        if !module.procedure_ids.owns(body) {
            return None;
        }
        let procedure = unit.original_procedure_for_body(body)?;
        let function = unit.function_for_body(Some(body))?;
        let retained = module.facts.retained_source_bindings.as_deref()?;
        retained.positioned_for_module(module, registry)?;
        if function.body_id != Some(body)
            || unit.original_procedure_cfg_for_body(body) != Some(&function.cfg)
            || module.source.try_text().ok()? != unit.source
            || procedure.declaration_site.is_none()
            || !retained.matches_original_procedure_summary(body, procedure)
            || !module
                .original_source_procedure_bodies()
                .any(|(id, owned)| *id == body && std::ptr::eq(owned, procedure))
        {
            return None;
        }
        let neutral = native_closed_projection(&unit, body, registry)
            .or_else(|| analytical_closed_projection(&unit, body, registry))
            .map(Arc::new);
        Some(Self {
            unit,
            body,
            registry: registry.snapshot(),
            neutral,
        })
    }

    /// The complete retained compilation unit, including original world and input owners.
    #[must_use]
    pub fn unit(&self) -> &CompilationUnit {
        &self.unit
    }

    /// Exact immutable Registry used to validate this retained source owner.
    #[must_use]
    pub fn registry_snapshot(&self) -> &tcl_registry::RegistrySnapshot {
        &self.registry
    }

    /// The Module-issued body coordinate retained by this capsule.
    #[must_use]
    pub const fn body_id(&self) -> ProcedureId {
        self.body
    }

    /// Whether original Native closure and injective source relocation certify reuse.
    /// The certificate supplies analysis data equivalence, never Native execution.
    #[must_use]
    pub fn has_closed_native_correspondence(&self) -> bool {
        match &self.neutral {
            Some(projection) => projection.analytical.is_none(),
            None => false,
        }
    }

    /// Independently checked registry-only analysis dependencies exclude document summaries.
    #[must_use]
    pub const fn has_closed_analysis_correspondence(&self) -> bool {
        self.neutral.is_some()
    }

    /// Independently certified readonly source analysis, retaining its complete
    /// captured module mutation and trace dependencies. This supplies neither
    /// runtime quietness nor execution, handler, frame or Native authority.
    #[must_use]
    pub fn has_closed_readonly_source_correspondence(&self) -> bool {
        self.neutral.as_ref().is_some_and(|projection| {
            projection.analytical.is_some()
                && (projection.declaration.native_source_slot.is_some()
                    || projection.declaration.authored_source_slot.is_some())
        })
    }

    /// The exact retained source declaration.
    #[must_use]
    pub fn procedure(&self) -> &Procedure {
        self.unit
            .original_procedure_for_body(self.body)
            .expect("retained capsule declaration")
    }

    /// The actual analysis belonging to the retained declaration.
    #[must_use]
    pub fn function(&self) -> &FunctionUnit {
        self.unit
            .function_for_body(Some(self.body))
            .expect("retained capsule function")
    }

    /// Actual retained worker context for this current source-prepared capsule.
    /// This memo-purpose dependency cannot issue a result or an edit; result
    /// reborrows independently authenticate the same context.
    #[must_use]
    pub fn original_optimiser_analysis_context(
        &self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Option<tcl_analysis::value_transfer::AnalysisContextKey> {
        if self.registry != registry.snapshot() {
            return None;
        }
        self.unit
            .original_optimiser_prepared_unit(registry, dialect)
            .map(|owner| owner.origin().analysis_context().clone())
    }

    /// Body-local reporting payload from one actual whole-unit worker run.
    /// This compatibility projection carries no collection or edit permission.
    #[must_use]
    pub fn original_body_optimisations(
        &self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Vec<Optimisation> {
        self.original_body_optimiser_report(registry, dialect)
            .members()
            .to_vec()
    }

    /// Complete body projection, including an empty projection, from one actual
    /// raw worker run. Missing issuance never discards or reruns report output.
    #[must_use]
    pub fn original_body_optimiser_report(
        &self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> crate::optimiser::OriginalBodyOptimiserReport {
        let raw = crate::optimiser::optimise_unit_raw_report(self.unit(), registry, dialect);
        crate::optimiser::OriginalBodyOptimiserReport::from_body_worker(
            self, raw, registry, dialect,
        )
    }
}

impl PartialEq for BodyAnalysisCapsule {
    fn eq(&self, other: &Self) -> bool {
        self.registry == other.registry
            && match (&self.neutral, &other.neutral) {
                (Some(left), Some(right)) => {
                    left.declaration == right.declaration
                        && left.body == right.body
                        && ((self.body == other.body && Arc::ptr_eq(&self.unit, &other.unit))
                            || left == right)
                }
                (None, None) => self.body == other.body && Arc::ptr_eq(&self.unit, &other.unit),
                _ => false,
            }
    }
}

impl Eq for BodyAnalysisCapsule {}

impl Hash for BodyAnalysisCapsule {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.registry.hash(state);
        if let Some(projection) = &self.neutral {
            projection.declaration.hash(state);
            projection.body.hash(state);
        } else {
            self.body.hash(state);
            Arc::as_ptr(&self.unit).hash(state);
        }
    }
}

fn native_closed_projection(
    unit: &CompilationUnit,
    body_id: ProcedureId,
    registry: FactView<'_>,
) -> Option<ClosedBodyProjection> {
    let module = &unit.ir_module;
    let procedure = module.procedures.get(&body_id)?;
    let publication = procedure.publication.as_ref()?;
    if module
        .procedures
        .values()
        .filter(|candidate| candidate.publication.as_ref() == Some(publication))
        .count()
        != 1
    {
        return None;
    }
    let declaration = NeutralDeclaration {
        publication: Some(publication.clone()),
        native_source_slot: None,
        authored_source_slot: None,
        namespace: procedure.body.namespace_context.as_deref()?.clone(),
        written_name: procedure.name.clone(),
        display: procedure.qualified_name.clone(),
        parameters: procedure.params.clone(),
        parameters_text: procedure.params_raw.clone(),
        body_text: procedure.body_source.clone()?,
        kind: procedure.body_kind,
    };
    let mut original = procedure.body.clone();
    tcl_ir::rebase::rebase_script(&mut original, -i64::from(procedure.span.start()));
    let bindings = tcl_binding::command_binding::ModuleCommandBindings::analyse(module, registry);
    let function = unit.procedures.get(&body_id)?;
    let scope = tcl_binding::command_binding::BodyProofScope {
        source: &unit.source,
        body_source: &declaration.body_text,
        original_body_offset: procedure.span.start(),
        executable_body_offset: procedure.body_offset,
        metadata: tcl_binding::registry_invocation::InvocationMetadataInput::SuppliedSource(
            function.source_metadata_input(),
        ),
        config: function.source_lexer_config(),
    };
    let scope = if module.source_entry().metadata_context.is_standalone() {
        tcl_binding::command_binding::BodyProofScope {
            metadata: tcl_binding::registry_invocation::InvocationMetadataInput::Standalone,
            ..scope
        }
    } else {
        scope
    };
    let template = bindings.prepare_native_body_template(&original, scope, registry)?;
    let mut normalized = function.clone();
    crate::lattice_rebase::rebase_function_unit(
        &mut normalized,
        -i64::from(procedure.span.start()),
    );
    let mut normalized = normalized
        .relocated_variable_proofs(&template.variable_relocation)?
        .restored_source_proofs(&tcl_binding::command_binding::BodySourceProofs::from_body(
            &template.body,
        ))?;
    // The checked original declaration and injective body relocation own this
    // comparison. The private projection is never used as an executable unit.
    normalized.body_id = None;
    let mut summary = unit
        .interproc
        .as_ref()
        .and_then(|analysis| analysis.procedures.get(&body_id))
        .cloned();
    if let Some(summary) = &mut summary {
        if !summary.calls.is_empty()
            || !summary.direct_calls.is_empty()
            || !summary.defined_callees.is_empty()
        {
            return None;
        }
        if let Some(defined_at) = summary.defined_at {
            summary.defined_at =
                Some(defined_at.checked_sub(procedure.declaration_site.as_ref()?.offset)?);
        }
    }
    Some(ClosedBodyProjection {
        module_facts: BodyModuleFacts::retain(unit),
        original_semantic_facts: function.semantic_facts.clone(),
        analytical: None,
        declaration,
        body: template.body,
        function: normalized,
        summary,
        instance_classes: unit
            .interproc
            .as_ref()
            .and_then(|analysis| analysis.global_instance_classes.get(&body_id))
            .cloned(),
        tainted_global_writes: unit
            .interproc
            .as_ref()
            .and_then(|analysis| analysis.tainted_global_writes.get(&body_id))
            .cloned(),
    })
}

fn authored_source_slot(
    module: &ir::Module,
    id: ProcedureId,
) -> Option<tcl_core_types::ByteCommandSlot> {
    let card = module
        .facts
        .original_authored_declaration_body_units
        .get(&id)?;
    let procedure = module.body_units.get(&id)?;
    if !module.procedure_ids.owns(id) || !card.matches_procedure(module, procedure) {
        return None;
    }
    // This card's original producer accepts only the explicit root source
    // declaration grammar. A report label supplies no namespace coordinate.
    let root = tcl_core_types::ByteNamespacePath::root();
    let slot = tcl_syntax::naming::authored_source_command_slot(&root, card.name().as_bytes())?;
    let count = module
        .facts
        .original_authored_declaration_body_units
        .iter()
        .filter(|(body, candidate)| {
            module
                .body_units
                .get(body)
                .is_some_and(|procedure| candidate.matches_procedure(module, procedure))
                && tcl_syntax::naming::authored_source_command_slot(
                    &root,
                    candidate.name().as_bytes(),
                )
                .as_ref()
                    == Some(&slot)
        })
        .count();
    (count == 1).then_some(slot)
}

fn closed_source_body_inventory(
    unit: &CompilationUnit,
    registry: FactView<'_>,
    authored: bool,
) -> bool {
    let module = &unit.ir_module;
    if authored {
        readonly_authored_coverage::ReadonlyAuthoredCoverage::capture(unit, registry).is_some_and(
            |coverage| {
                unit.body_lowering_functions().all(|(id, _)| {
                    module
                        .facts
                        .original_authored_declaration_body_units
                        .contains_key(id)
                        || coverage.source_for(*id).is_some()
                })
            },
        )
    } else {
        unit.body_lowering_functions().all(|(id, _)| {
            module
                .facts
                .original_native_declaration_body_units
                .contains_key(id)
                || module
                    .facts
                    .original_authored_declaration_body_units
                    .contains_key(id)
        })
    }
}

fn closed_source_declaration(
    module: &ir::Module,
    procedure: &Procedure,
    body_id: ProcedureId,
    native_card: Option<&tcl_binding::command_binding::OriginalNativeProcedureBody>,
    authored: bool,
) -> Option<NeutralDeclaration> {
    let publication = if let Some(card) = native_card {
        if module
            .facts
            .original_native_declaration_body_units
            .values()
            .filter(|candidate| {
                candidate.original_name_input().policy() == card.original_name_input().policy()
                    && candidate.source_slot() == card.source_slot()
            })
            .count()
            != 1
        {
            return None;
        }
        None
    } else if authored {
        authored_source_slot(module, body_id)?;
        None
    } else {
        let publication = procedure.publication.as_ref()?;
        if module
            .procedures
            .values()
            .filter(|candidate| candidate.publication.as_ref() == Some(publication))
            .count()
            != 1
        {
            return None;
        }
        Some(publication.clone())
    };
    Some(NeutralDeclaration {
        publication,
        native_source_slot: native_card.map(|card| {
            (
                card.original_name_input().policy(),
                card.source_slot().clone(),
            )
        }),
        authored_source_slot: if authored {
            Some(authored_source_slot(module, body_id)?)
        } else {
            None
        },
        namespace: procedure.body.namespace_context.as_deref()?.clone(),
        written_name: procedure.name.clone(),
        display: procedure.qualified_name.clone(),
        parameters: procedure.params.clone(),
        parameters_text: procedure.params_raw.clone(),
        body_text: procedure.body_source.clone()?,
        kind: procedure.body_kind,
    })
}

fn rebase_closed_summary(
    summary: &mut Option<crate::interprocedural::ProcSummary>,
    procedure: &Procedure,
) -> Option<()> {
    if let Some(summary) = summary {
        if !summary.calls.is_empty()
            || !summary.direct_calls.is_empty()
            || !summary.defined_callees.is_empty()
        {
            return None;
        }
        if let Some(offset) = summary.defined_at {
            summary.defined_at =
                Some(offset.checked_sub(procedure.declaration_site.as_ref()?.offset)?);
        }
    }
    Some(())
}

fn closed_function_metadata(
    function: &FunctionUnit,
    module: &ir::Module,
    registry: FactView<'_>,
    authored: bool,
) -> Option<()> {
    if authored {
        if function.source_metadata_input().is_some()
            || !function.cfg.facts.metadata_context.is_standalone()
            || !module.source_entry().metadata_context.is_standalone()
            || function.source_lexer_config() != module.native_lexer_config().nested().normalized()
        {
            return None;
        }
    } else {
        function.invocation_metadata_context_for_module(registry, module)?;
    }
    Some(())
}

fn analytical_closed_projection(
    unit: &CompilationUnit,
    body_id: ProcedureId,
    registry: FactView<'_>,
) -> Option<ClosedBodyProjection> {
    let module = &unit.ir_module;
    let procedure = unit.original_procedure_for_body(body_id)?;
    let native_card = module
        .facts
        .original_native_declaration_body_units
        .get(&body_id)
        .filter(|card| card.matches_procedure(module, procedure));
    let authored_card = module
        .facts
        .original_authored_declaration_body_units
        .get(&body_id)
        .filter(|card| card.matches_procedure(module, procedure));
    let readonly_source = native_card.is_some() || authored_card.is_some();
    if (!readonly_source && procedure.body_kind != ir::ProcedureBodyKind::Named)
        || !unit.methods.is_empty()
        || (!readonly_source && !unit.body_units.is_empty())
        || !closed_source_body_inventory(unit, registry, authored_card.is_some())
        || unit.connection_scope.is_some()
        || !module.class_relations.is_empty()
        || !module.oo_unanalysed_classes.is_empty()
        || !module.redefined_methods.is_empty()
        || module.reference_bodies != ir::ReferenceBodies::default()
    {
        return None;
    }
    let declaration = closed_source_declaration(
        module,
        procedure,
        body_id,
        native_card.map(Arc::as_ref),
        authored_card.is_some(),
    )?;
    let function = unit.function_for_body(Some(body_id))?;
    closed_function_metadata(function, module, registry, authored_card.is_some())?;
    let mut body = procedure.body.clone();
    tcl_ir::rebase::rebase_script(&mut body, -i64::from(procedure.span.start()));
    let bindings = tcl_binding::command_binding::ModuleCommandBindings::analyse(module, registry);
    let scope = tcl_binding::command_binding::BodyProofScope {
        source: &unit.source,
        body_source: &declaration.body_text,
        original_body_offset: procedure.span.start(),
        executable_body_offset: procedure.body_offset,
        metadata: if authored_card.is_some() {
            tcl_binding::registry_invocation::InvocationMetadataInput::Retained(
                &module.source_entry().metadata_context,
            )
        } else {
            tcl_binding::registry_invocation::InvocationMetadataInput::SuppliedSource(
                function.source_metadata_input(),
            )
        },
        config: function.source_lexer_config(),
    };
    let correspondence = if native_card.is_some() {
        bindings
            .prepare_native_source_body_correspondence(&body, scope, module, body_id, registry)?
    } else if authored_card.is_some() {
        bindings
            .prepare_authored_source_body_correspondence(&body, scope, module, body_id, registry)?
    } else {
        bindings.prepare_analytical_body_correspondence(&body, scope, registry)?
    };
    let mut normalized = function.clone();
    crate::lattice_rebase::rebase_function_unit(
        &mut normalized,
        -i64::from(procedure.span.start()),
    );
    let normalized = normalized.relocated_variable_proofs(&correspondence.relocation)?;
    let proofs = tcl_binding::command_binding::BodySourceProofs::from_body(&correspondence.body);
    let mut normalized = if readonly_source {
        normalized.restored_readonly_source_proofs(&proofs)?
    } else {
        normalized.restored_source_proofs(&proofs)?
    };
    // This comparison-only ID is protected by the original declaration and
    // every authentic closed registry lookup; no returned unit is rewritten.
    normalized.body_id = None;
    let mut summary = unit
        .interproc
        .as_ref()
        .and_then(|analysis| analysis.procedures.get(&body_id))
        .cloned();
    rebase_closed_summary(&mut summary, procedure)?;
    Some(ClosedBodyProjection {
        body: correspondence.body.clone(),
        analytical: Some(correspondence),
        declaration,
        function: normalized,
        summary,
        module_facts: BodyModuleFacts::retain(unit),
        original_semantic_facts: function.semantic_facts.clone(),
        instance_classes: unit
            .interproc
            .as_ref()
            .and_then(|analysis| analysis.global_instance_classes.get(&body_id))
            .cloned(),
        tainted_global_writes: unit
            .interproc
            .as_ref()
            .and_then(|analysis| analysis.tainted_global_writes.get(&body_id))
            .cloned(),
    })
}

/// Genuine source body inputs; the private certificate changes no executable IR.
#[derive(Debug, Clone)]
pub struct BodyLatticeInputs {
    pub(crate) original_worker_recipe:
        Option<Arc<crate::compilation_unit::original_lattice_worker::OriginalLatticeWorkerRecipe>>,
    body: ir::Script,
    bindings: Option<tcl_binding::command_binding::ModuleCommandBindings>,
    certificate: Option<Arc<BodyLatticeCertificate>>,
}

#[derive(Debug, Clone)]
struct BodyLatticeCertificate {
    issuer: tcl_core_types::ProcedureIdIssuer,
    body: ProcedureId,
    retained_source: Arc<tcl_binding::command_binding::RetainedSourceModuleBindings>,
    procedure: Procedure,
    declaration: NeutralDeclaration,
    correspondence: tcl_binding::command_binding::AnalyticalBodyCorrespondence,
}

impl PartialEq for BodyLatticeCertificate {
    fn eq(&self, other: &Self) -> bool {
        self.issuer.owns(self.body)
            && other.issuer.owns(other.body)
            && self.declaration == other.declaration
            && self.correspondence == other.correspondence
    }
}
impl Eq for BodyLatticeCertificate {}

impl Hash for BodyLatticeCertificate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.declaration.hash(state);
        self.correspondence.body.hash(state);
    }
}

impl From<ir::Script> for BodyLatticeInputs {
    fn from(body: ir::Script) -> Self {
        Self {
            original_worker_recipe: None,
            body,
            bindings: None,
            certificate: None,
        }
    }
}

impl BodyLatticeInputs {
    /// Retain an authentic current body and independently available neutral correspondence.
    #[must_use]
    pub fn retain(
        request: &crate::compilation_unit::LatticeRequest<'_>,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let mut retained = Self::retain_correspondence(request, registry)?;
        let neutral = retained.command_bindings().is_some();
        BodyLatticeInputs::retain_original_worker_recipe(&mut retained, request, registry, neutral);
        Some(retained)
    }

    fn retain_correspondence(
        request: &crate::compilation_unit::LatticeRequest<'_>,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let module = request.module;
        if !module.procedure_ids.owns(request.body_id)
            || module.source.try_text().ok()? != request.source
            || request.irules_event_body.is_some()
        {
            return None;
        }
        let procedure = request.original_source_procedure()?;
        let native_card = module
            .facts
            .original_native_declaration_body_units
            .get(&request.body_id)
            .filter(|card| card.matches_procedure(module, procedure));
        let logical_card = module
            .facts
            .original_logical_declaration_body_units
            .get(&request.body_id)
            .filter(|card| card.matches_procedure(module, procedure));
        if module
            .facts
            .original_authored_declaration_body_units
            .contains_key(&request.body_id)
        {
            return Self::retain_authored_source(request, registry);
        }
        validate_body_request_input(request)?;
        let retained = module.facts.retained_source_bindings.as_ref()?;
        retained.positioned_for_module(module, registry)?;
        let mut original = procedure.body.clone();
        tcl_ir::rebase::rebase_script(&mut original, -i64::from(procedure.span.start()));
        if !retained.matches_original_procedure_summary(request.body_id, procedure)
            || !module
                .original_source_procedure_bodies()
                .any(|(id, owned)| *id == request.body_id && std::ptr::eq(owned, procedure))
            || (procedure.body_kind != ir::ProcedureBodyKind::Named
                && native_card.is_none()
                && logical_card.is_none())
            || procedure.qualified_name != request.qname
            || procedure.params != request.params
            || procedure.span.start() != request.original_body_offset
            || procedure.body_offset != request.executable_body_offset
            || procedure.body_source.as_deref() != request.body_source
            || &original != request.body
        {
            return None;
        }
        if logical_card.is_some()
            || (!module
                .facts
                .original_native_declaration_body_units
                .contains_key(&request.body_id)
                && procedure.publication.is_none())
        {
            retained.original_logical_source_slot_for_body(module, request.body_id, registry)?;
            // Authentic conditional source does not imply neutral memo closure.
            return Some(Self::from(request.body.clone()));
        }
        let declaration = original_neutral_declaration(procedure, native_card.map(Arc::as_ref))?;
        let scope = tcl_binding::command_binding::BodyProofScope {
            source: request.source,
            body_source: &declaration.body_text,
            original_body_offset: request.original_body_offset,
            executable_body_offset: request.executable_body_offset,
            metadata: tcl_binding::registry_invocation::InvocationMetadataInput::SuppliedSource(
                request.source_metadata_input,
            ),
            config: request.lexer_config,
        };
        let correspondence = if native_card.is_some() {
            request
                .command_bindings
                .prepare_native_source_body_correspondence(
                    request.body,
                    scope,
                    module,
                    request.body_id,
                    registry,
                )?
        } else if let Some(correspondence) = request
            .command_bindings
            .prepare_analytical_body_correspondence(request.body, scope, registry)
        {
            correspondence
        } else {
            retained.original_logical_source_slot_for_body(module, request.body_id, registry)?;
            return Some(Self::from(request.body.clone()));
        };
        Some(Self {
            original_worker_recipe: None,
            body: request.body.clone(),
            bindings: Some(request.command_bindings.clone()),
            certificate: Some(Arc::new(BodyLatticeCertificate {
                issuer: module.procedure_ids.clone(),
                body: request.body_id,
                retained_source: Arc::clone(retained),
                procedure: procedure.clone(),
                declaration,
                correspondence,
            })),
        })
    }

    fn retain_authored_source(
        request: &crate::compilation_unit::LatticeRequest<'_>,
        registry: FactView<'_>,
    ) -> Option<Self> {
        let module = request.module;
        let procedure = request.original_source_procedure()?;
        let card = module
            .facts
            .original_authored_declaration_body_units
            .get(&request.body_id)?;
        let retained = module.facts.retained_source_bindings.as_ref()?;
        retained.positioned_for_module(module, registry)?;
        if !card.matches_procedure(module, procedure)
            || !request.original_metadata_context(registry).is_standalone()
            || request.source_metadata_input.is_some()
            || module.source_metadata_input.is_some()
            || module
                .facts
                .original_native_declaration_body_units
                .contains_key(&request.body_id)
            || module
                .facts
                .original_logical_declaration_body_units
                .contains_key(&request.body_id)
            || !retained.matches_original_procedure_summary(request.body_id, procedure)
        {
            return None;
        }
        let mut original = procedure.body.clone();
        tcl_ir::rebase::rebase_script(&mut original, -i64::from(procedure.span.start()));
        if &original != request.body {
            return None;
        }
        let declaration = NeutralDeclaration {
            publication: None,
            native_source_slot: None,
            authored_source_slot: Some(authored_source_slot(module, request.body_id)?),
            namespace: procedure.body.namespace_context.as_deref()?.clone(),
            written_name: procedure.name.clone(),
            display: procedure.qualified_name.clone(),
            parameters: procedure.params.clone(),
            parameters_text: procedure.params_raw.clone(),
            body_text: procedure.body_source.clone()?,
            kind: procedure.body_kind,
        };
        let scope = tcl_binding::command_binding::BodyProofScope {
            source: request.source,
            body_source: &declaration.body_text,
            original_body_offset: request.original_body_offset,
            executable_body_offset: request.executable_body_offset,
            metadata: tcl_binding::registry_invocation::InvocationMetadataInput::Retained(
                &module.source_entry().metadata_context,
            ),
            config: request.lexer_config,
        };
        let correspondence = request
            .command_bindings
            .prepare_authored_source_body_correspondence(
                request.body,
                scope,
                module,
                request.body_id,
                registry,
            )?;
        Some(Self {
            original_worker_recipe: None,
            body: request.body.clone(),
            bindings: Some(request.command_bindings.clone()),
            certificate: Some(Arc::new(BodyLatticeCertificate {
                issuer: module.procedure_ids.clone(),
                body: request.body_id,
                retained_source: Arc::clone(retained),
                procedure: procedure.clone(),
                declaration,
                correspondence,
            })),
        })
    }

    /// Original offset-zero IR retained by the genuine request.
    /// Original source body retained for this lattice input.
    #[must_use]
    pub fn body(&self) -> &ir::Script {
        &self.body
    }

    /// Retain actual command state under the same checked dependency certificate.
    #[must_use]
    pub fn command_bindings(&self) -> Option<BodyLatticeCommandBindings> {
        Some(BodyLatticeCommandBindings {
            bindings: self.bindings.clone()?,
            certificate: self.certificate.clone(),
        })
    }

    /// Actual issued source body retained by an independent Native source certificate.
    /// This cannot select an executable body or reconstruct an ID from a label.
    #[must_use]
    pub fn certified_native_source_body_id(&self) -> Option<ProcedureId> {
        let certificate = self.certificate.as_ref()?;
        (certificate.declaration.native_source_slot.is_some()
            && certificate.issuer.owns(certificate.body)
            && certificate
                .retained_source
                .matches_original_procedure_summary(certificate.body, &certificate.procedure))
        .then_some(certificate.body)
    }

    /// Actual issued readonly declaration certified for source-analysis restoration.
    /// This includes independent Native-source and explicit Standalone source
    /// purposes; it grants no executable body, entry, publication or frame.
    #[must_use]
    pub fn certified_readonly_source_body_id(&self) -> Option<ProcedureId> {
        let certificate = self.certificate.as_ref()?;
        ((certificate.declaration.native_source_slot.is_some()
            || certificate.declaration.authored_source_slot.is_some())
            && certificate.issuer.owns(certificate.body)
            && certificate
                .retained_source
                .matches_original_procedure_summary(certificate.body, &certificate.procedure))
        .then_some(certificate.body)
    }

    /// Restore a cached offset-zero lattice to this request's actual source and cells.
    #[must_use]
    pub fn rebind_cached(&self, original: &Self, cached: &FunctionUnit) -> Option<FunctionUnit> {
        let current = self.certificate.as_ref()?;
        let previous = original.certificate.as_ref()?;
        if current != previous
            || !current.issuer.owns(current.body)
            || !previous.issuer.owns(previous.body)
            || !current
                .retained_source
                .matches_original_procedure_summary(current.body, &current.procedure)
            || !previous
                .retained_source
                .matches_original_procedure_summary(previous.body, &previous.procedure)
            || cached.name != previous.procedure.qualified_name
        {
            return None;
        }
        if (previous.declaration.native_source_slot.is_some()
            || previous.declaration.authored_source_slot.is_some())
            && cached.body_id != Some(previous.body)
        {
            return None;
        }
        let normalized = cached.relocated_variable_proofs(&previous.correspondence.relocation)?;
        let previous_proofs = tcl_binding::command_binding::BodySourceProofs::from_body(
            &previous.correspondence.body,
        );
        let normalized = if previous.declaration.native_source_slot.is_some()
            || previous.declaration.authored_source_slot.is_some()
        {
            normalized.restored_readonly_source_proofs(&previous_proofs)?
        } else {
            normalized.restored_source_proofs(&previous_proofs)?
        };
        let rebound =
            normalized.relocated_variable_proofs(&current.correspondence.relocation.inverse()?)?;
        let current_proofs = tcl_binding::command_binding::BodySourceProofs::from_body(&self.body);
        let mut rebound = if current.declaration.native_source_slot.is_some()
            || current.declaration.authored_source_slot.is_some()
        {
            rebound.restored_readonly_source_proofs(&current_proofs)?
        } else {
            rebound.restored_source_proofs(&current_proofs)?
        };
        if current.declaration.native_source_slot.is_some()
            || current.declaration.authored_source_slot.is_some()
        {
            rebound.body_id = Some(current.body);
        }
        if !BodyLatticeInputs::rebind_original_worker_result(self, original, cached, &mut rebound) {
            rebound.clear_original_lattice_worker();
        }
        Some(rebound)
    }
}

impl BodyLatticeInputs {
    pub(crate) fn original_worker_body_matches(&self, other: &Self) -> bool {
        match (&self.certificate, &other.certificate) {
            (Some(left), Some(right)) => left == right,
            (None, None) => self.body == other.body,
            _ => false,
        }
    }
}
impl PartialEq for BodyLatticeInputs {
    fn eq(&self, other: &Self) -> bool {
        self.original_worker_recipe.is_some() == other.original_worker_recipe.is_some()
            && self.original_worker_body_matches(other)
    }
}
impl Eq for BodyLatticeInputs {}
impl Hash for BodyLatticeInputs {
    fn hash<H: Hasher>(&self, state: &mut H) {
        if self.original_worker_recipe.is_some() {
            true.hash(state);
        }
        self.certificate.is_some().hash(state);
        if let Some(certificate) = &self.certificate {
            certificate.hash(state);
        } else {
            self.body.hash(state);
        }
    }
}

/// Complete command state retained separately from its checked source correspondence.
#[derive(Debug, Clone)]
pub struct BodyLatticeCommandBindings {
    bindings: tcl_binding::command_binding::ModuleCommandBindings,
    certificate: Option<Arc<BodyLatticeCertificate>>,
}

impl From<tcl_binding::command_binding::ModuleCommandBindings> for BodyLatticeCommandBindings {
    fn from(bindings: tcl_binding::command_binding::ModuleCommandBindings) -> Self {
        Self {
            bindings,
            certificate: None,
        }
    }
}
impl BodyLatticeCommandBindings {
    /// Genuine command state used to construct the cached lattice.
    /// Original command state retained for this lattice input.
    #[must_use]
    pub fn bindings(&self) -> &tcl_binding::command_binding::ModuleCommandBindings {
        &self.bindings
    }
}
impl PartialEq for BodyLatticeCommandBindings {
    fn eq(&self, other: &Self) -> bool {
        match (&self.certificate, &other.certificate) {
            (Some(left), Some(right)) => left == right,
            (None, None) => self.bindings == other.bindings,
            _ => false,
        }
    }
}
impl Eq for BodyLatticeCommandBindings {}
impl Hash for BodyLatticeCommandBindings {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.certificate.is_some().hash(state);
        if let Some(certificate) = &self.certificate {
            certificate.hash(state);
        } else {
            self.bindings.hash(state);
        }
    }
}

/// Genuine fixpoint inputs with a certified registry-only independence case.
#[derive(Debug, Clone)]
pub struct BodySummaryInputs {
    capsule: BodyAnalysisCapsule,
    known: Vec<ProcedureId>,
    summaries: Vec<(ProcedureId, crate::taint_interproc::ProcTaintSummary)>,
}

impl BodySummaryInputs {
    #[must_use]
    /// Retain actual body dependencies, declining a mismatched module inventory.
    pub fn retain(
        capsule: BodyAnalysisCapsule,
        known: &std::collections::HashSet<ProcedureId>,
        summaries: &std::collections::HashMap<
            ProcedureId,
            crate::taint_interproc::ProcTaintSummary,
        >,
    ) -> Option<Self> {
        if known
            .iter()
            .any(|id| capsule.unit().original_procedure_for_body(*id).is_none())
            || summaries.iter().any(|(id, summary)| {
                capsule
                    .unit()
                    .original_procedure_for_body(*id)
                    .is_none_or(|procedure| procedure.params != summary.params)
            })
        {
            return None;
        }
        let mut known: Vec<_> = known.iter().copied().collect();
        known.sort_unstable();
        let mut summaries: Vec<_> = summaries
            .iter()
            .map(|(id, summary)| (*id, summary.clone()))
            .collect();
        summaries.sort_by_key(|(id, _)| *id);
        Some(Self {
            capsule,
            known,
            summaries,
        })
    }

    #[must_use]
    /// The genuine compilation and declaration owner.
    pub fn capsule(&self) -> &BodyAnalysisCapsule {
        &self.capsule
    }

    #[must_use]
    /// Actual retained body IDs used by the current inference.
    pub fn known(&self) -> &[ProcedureId] {
        &self.known
    }

    #[must_use]
    /// Current taint summaries indexed by their actual body IDs.
    pub fn summaries(&self) -> &[(ProcedureId, crate::taint_interproc::ProcTaintSummary)] {
        &self.summaries
    }
}

impl PartialEq for BodySummaryInputs {
    fn eq(&self, other: &Self) -> bool {
        self.capsule == other.capsule
            && (self.capsule.has_closed_analysis_correspondence()
                || (self.known == other.known && self.summaries == other.summaries))
    }
}
impl Eq for BodySummaryInputs {}

impl Hash for BodySummaryInputs {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.capsule.hash(state);
        if !self.capsule.has_closed_analysis_correspondence() {
            self.known.hash(state);
            self.summaries.hash(state);
        }
    }
}

/// One actual body taint-worker result and its complete capsule dependency.
/// Reporting output remains available independently of source issuance.
#[derive(Debug, Clone)]
pub struct OriginalInterproceduralTaintReport {
    capsule: BodyAnalysisCapsule,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    taints: Arc<std::collections::HashMap<tcl_lowering::ssa::ValueKey, crate::taint::TaintLattice>>,
    issued: bool,
    analysis_context: Option<tcl_analysis::value_transfer::AnalysisContextKey>,
}
impl PartialEq for OriginalInterproceduralTaintReport {
    fn eq(&self, other: &Self) -> bool {
        self.capsule == other.capsule
            && self.dialect == other.dialect
            && self.taints == other.taints
            && self.issued == other.issued
            && self.analysis_context == other.analysis_context
    }
}
impl OriginalInterproceduralTaintReport {
    /// Actual immutable worker output; this projection supplies no edit grant.
    #[must_use]
    pub fn taints(
        &self,
    ) -> &Arc<std::collections::HashMap<tcl_lowering::ssa::ValueKey, crate::taint::TaintLattice>>
    {
        &self.taints
    }
    pub(crate) fn matches_current(
        &self,
        capsule: &BodyAnalysisCapsule,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> bool {
        self.issued
            && self.dialect == dialect
            && self.capsule == *capsule
            && self.analysis_context.is_some()
            && self.analysis_context
                == capsule.original_optimiser_analysis_context(registry, dialect)
    }
}
impl BodyAnalysisCapsule {
    /// Run the existing body taint worker once with its actual retained summary.
    /// Missing summary/source keeps the legacy baseline reporting projection
    /// unavailable for source issuance; it is never repaired by a current map.
    #[must_use]
    pub fn original_interproc_taint_report(
        &self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> OriginalInterproceduralTaintReport {
        let computed = self.unit.interproc.as_ref().and_then(|analysis| {
            self.unit
                .original_interproc_taints_for_body(Some(self.body), registry, analysis)
        });
        let analysis_context = self.original_optimiser_analysis_context(registry, dialect);
        let issued = analysis_context.is_some()
            && computed.is_some()
            && self.registry == registry.snapshot()
            && self
                .unit
                .original_optimiser_prepared_unit(registry, dialect)
                .is_some();
        let taints = Arc::new(computed.unwrap_or_else(|| (*self.function().taints).clone()));
        OriginalInterproceduralTaintReport {
            capsule: self.clone(),
            dialect,
            taints,
            issued,
            analysis_context,
        }
    }
}
