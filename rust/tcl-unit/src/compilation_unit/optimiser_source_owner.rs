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

//! Original source-build inputs and exact prepared analysis states.

use super::{CompilationUnit, UnitBuildOptions};
use std::sync::Arc;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_registry::facts::FactView;

/// Original complete source-build request, issued by the actual source pipeline.
/// Equality compares independently retained input values, never report names or
/// allocation IDs; it supplies no runtime, absence or edit permission by itself.
#[derive(Debug, Clone, PartialEq)]
pub struct OriginalOptimiserSourceOrigin(Arc<SourceBuildInputs>);

#[derive(Debug, Clone, PartialEq)]
struct SourceBuildInputs {
    ingress: OriginalSourceBuildIngress,
    image: tcl_lexer::SourceImage,
    input: tcl_model::input::ResolvedAnalysisInput,
    entry: tcl_binding::command_binding::SourceAnalysisEntry,
    registry: tcl_registry::RegistrySnapshot,
    analysis_context: tcl_analysis::value_transfer::AnalysisContextKey,
    defer_top_level: bool,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    external_call_sites: Option<crate::unit_scope::CallSiteEvidence>,
    declared_commands: Option<tcl_registry::model::DeclaredSurface>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum OriginalSourceBuildIngress {
    DefaultAuthoring,
    ExplicitStandalone,
    // An absent entry selected the actual supplied-document factory. Equal
    // explicit entry values cannot reconstruct that independent choice.
    SuppliedDocument,
    RetainedEntry,
}

/// A prepared compilation unit, retained with the exact request it was built for.
#[derive(Debug, Clone)]
pub struct OriginalOptimiserPreparedUnit(Arc<PreparedState>);
#[derive(Debug)]
struct PreparedState {
    // This owned clone has no producer receipt, preventing recursive state.
    unit: CompilationUnit,
    origin: OriginalOptimiserSourceOrigin,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
    parent: Option<OriginalOptimiserPreparedUnit>,
    top_level_projection: bool,
}

impl OriginalOptimiserPreparedUnit {
    pub(super) fn for_source_unit(
        unit: &CompilationUnit,
        options: UnitBuildOptions<'_>,
        analysis_context: &tcl_analysis::value_transfer::AnalysisContextKey,
        ingress: OriginalSourceBuildIngress,
    ) -> Option<Self> {
        let input = unit.ir_module.source_metadata_input.as_ref()?;
        if unit.source != unit.ir_module.source.try_text().ok()?
            || unit.ir_module.source != tcl_lexer::SourceImage::document(&unit.source)
            || options
                .dialect
                .is_some_and(|profile| profile != input.unit_profile())
            || options.config != input.lexer_config()
            || unit.ir_module.lexer_config != options.config
            || unit.ir_module.registry_snapshot.as_ref()?.semantic_key()
                != options.registry.snapshot().semantic_key()
            || input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
                != options.registry.snapshot().semantic_key()
        {
            return None;
        }
        let origin = OriginalOptimiserSourceOrigin(Arc::new(SourceBuildInputs {
            ingress,
            image: unit.ir_module.source.clone(),
            input: input.clone(),
            entry: unit.ir_module.source_entry().clone(),
            registry: options.registry.snapshot(),
            analysis_context: analysis_context.clone(),
            defer_top_level: options.defer_top_level,
            dialect: options.dialect,
            external_call_sites: options.external_call_sites.cloned(),
            declared_commands: options.declared_commands.cloned(),
        }));
        Some(Self::snapshot(unit, origin, options.dialect, None, false))
    }
    fn snapshot(
        unit: &CompilationUnit,
        origin: OriginalOptimiserSourceOrigin,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
        parent: Option<Self>,
        top_level_projection: bool,
    ) -> Self {
        let mut current = unit.clone();
        current.optimiser_source_owner = None;
        Self(Arc::new(PreparedState {
            unit: current,
            origin,
            dialect,
            parent,
            top_level_projection,
        }))
    }
    pub(super) fn matches_unit(&self, unit: &CompilationUnit) -> bool {
        self.0.unit == *unit
            && self.0.unit.top_level.has_original_semantic_value_owner()
                == unit.top_level.has_original_semantic_value_owner()
            && self.0.unit.all_body_function_units().all(|original| {
                unit.function_for_body(original.body_id)
                    .is_some_and(|current| {
                        original.has_original_semantic_value_owner()
                            == current.has_original_semantic_value_owner()
                    })
            })
    }
    pub(super) fn matches_dialect(
        &self,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> bool {
        self.0.dialect == dialect
    }
    pub(super) fn matches_registry(&self, registry: FactView<'_>) -> bool {
        self.0.origin.0.registry.semantic_key() == registry.snapshot().semantic_key()
    }
    /// Whether this owner was captured from `unit` under this registry and dialect.
    #[must_use]
    pub fn matches_worker(
        &self,
        unit: &CompilationUnit,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> bool {
        self.matches_unit(unit)
            && self.matches_dialect(dialect)
            && self.0.origin.0.registry.semantic_key() == registry.snapshot().semantic_key()
            && self.0.origin.is_current_analysis_context()
    }
    pub(super) fn after_internal_enrichment(&self, unit: &CompilationUnit) -> Self {
        Self::snapshot(
            unit,
            self.0.origin.clone(),
            self.0.dialect,
            self.0.parent.clone(),
            self.0.top_level_projection,
        )
    }
    /// The source origin this owner was captured from.
    #[must_use]
    pub fn origin(&self) -> &OriginalOptimiserSourceOrigin {
        &self.0.origin
    }
    /// The captured unit.
    #[must_use]
    pub fn unit(&self) -> &CompilationUnit {
        &self.0.unit
    }
    pub(crate) fn same_allocation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    /// Whether this owner is the whole source unit, not a projection of one.
    #[must_use]
    pub fn is_whole_source_unit(&self) -> bool {
        self.0.parent.is_none() && !self.0.top_level_projection
    }
    /// Whether this owner is the top-level projection of `original`.
    #[must_use]
    pub fn is_top_level_projection_of(&self, original: &Self) -> bool {
        self.0.top_level_projection
            && self
                .0
                .parent
                .as_ref()
                .is_some_and(|parent| parent.same_allocation(original))
    }
    /// The unit without its procedure, method and body units.
    #[must_use]
    pub fn top_level_view(&self) -> CompilationUnit {
        let mut selected = self.0.unit.clone();
        selected.procedures.clear();
        selected.methods.clear();
        selected.body_units.clear();
        selected.carried_installed_lowerings.clear();
        selected.cfg_module.procedures.clear();
        selected.optimiser_source_owner = Some(Self::snapshot(
            &selected,
            self.0.origin.clone(),
            self.0.dialect,
            Some(self.clone()),
            true,
        ));
        selected
    }
}

impl CompilationUnit {
    pub(super) fn retain_original_optimiser_source_origin(
        &mut self,
        options: UnitBuildOptions<'_>,
        analysis_context: &tcl_analysis::value_transfer::AnalysisContextKey,
        ingress: OriginalSourceBuildIngress,
    ) {
        self.optimiser_source_owner = OriginalOptimiserPreparedUnit::for_source_unit(
            self,
            options,
            analysis_context,
            ingress,
        );
    }
    /// Build the raw optimiser's genuine summary while retaining its source issuer.
    pub fn prepare_raw_optimiser_interprocedural(
        &mut self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> bool {
        let original = self
            .original_optimiser_prepared_unit(registry, dialect)
            .filter(OriginalOptimiserPreparedUnit::is_whole_source_unit);
        if original.is_none() {
            self.optimiser_source_owner = None;
        }
        let object_types = crate::object_types::object_handle_classes(self, registry);
        let Some(identities) =
            tcl_binding::realm::document_realm_bindings_for_module(&self.ir_module, registry)
        else {
            return false;
        };
        let analysis = crate::interprocedural::build_interprocedural_analysis_for_unit(
            self,
            registry,
            dialect,
            crate::interprocedural::ObjectTypeCandidates::candidates(&object_types),
            &identities,
        );
        self.interproc = Some(analysis);
        self.optimiser_source_owner = None;
        if let Some(original) = original.filter(|owner| {
            owner.matches_registry(registry)
                && owner.matches_dialect(dialect)
                && owner.origin().is_current_analysis_context()
        }) {
            self.retain_enriched_original_optimiser_owner(&original);
        }
        true
    }

    pub(super) fn retain_enriched_original_optimiser_owner(
        &mut self,
        original: &OriginalOptimiserPreparedUnit,
    ) {
        self.optimiser_source_owner = Some(original.after_internal_enrichment(self));
    }
    /// The optimiser's retained owner, when it matches this unit, registry and dialect.
    #[must_use]
    pub fn original_optimiser_prepared_unit(
        &self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Option<OriginalOptimiserPreparedUnit> {
        self.optimiser_source_owner
            .as_ref()
            .filter(|owner| owner.matches_worker(self, registry, dialect))
            .cloned()
    }
    /// Retain this exact whole production snapshot for report-only owners.
    /// This neither rebuilds a unit nor changes runtime or host eligibility.
    #[must_use]
    pub fn original_full_report_prepared_unit(
        &self,
        registry: FactView<'_>,
    ) -> Option<OriginalOptimiserPreparedUnit> {
        self.optimiser_source_owner
            .as_ref()
            .filter(|owner| {
                owner.is_whole_source_unit()
                    && owner.matches_unit(self)
                    && owner.0.origin.0.registry == registry.snapshot()
                    && owner.origin().is_current_analysis_context()
            })
            .cloned()
    }

    /// The source origin of the prepared request, when it still belongs to this unit.
    #[must_use]
    pub fn original_optimiser_source_origin(&self) -> Option<&OriginalOptimiserSourceOrigin> {
        self.optimiser_source_owner
            .as_ref()
            .filter(|owner| owner.matches_unit(self))
            .map(OriginalOptimiserPreparedUnit::origin)
    }
    /// Genuine top-level-only analysis view for the original optimiser assembler.
    /// Its parent receipt retains the whole current unit; public clone mutation
    /// cannot issue this view, and no new source interpretation is built.
    #[must_use]
    pub fn original_optimiser_top_level_view(
        &self,
        registry: FactView<'_>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Option<Self> {
        Some(
            self.original_optimiser_prepared_unit(registry, dialect)?
                .top_level_view(),
        )
    }
}

/// Actual private interprocedural summary request. The retained unit was derived
/// by the existing summary worker before per-body taint callbacks; no caller map
/// or manually assigned `interproc` field can create this request.
#[derive(Debug, Clone)]
pub struct OriginalInterproceduralTaintRequest {
    unit: Arc<CompilationUnit>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
}
impl OriginalInterproceduralTaintRequest {
    pub(super) fn from_computed_summary(
        current: &CompilationUnit,
        summary: &crate::interprocedural::InterproceduralAnalysis,
        owner: Option<&OriginalOptimiserPreparedUnit>,
        dialect: Option<&'static tcl_dialect::DialectProfile>,
    ) -> Self {
        let mut unit = current.clone();
        unit.interproc = Some(summary.clone());
        unit.optimiser_source_owner = owner.map(|owner| owner.after_internal_enrichment(&unit));
        Self {
            unit: Arc::new(unit),
            dialect,
        }
    }
    /// Reborrow only an actual source body of this computed summary request.
    #[must_use]
    pub fn body_capsule(
        &self,
        body: tcl_binding::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
    ) -> Option<crate::body_analysis_capsule::BodyAnalysisCapsule> {
        crate::body_analysis_capsule::BodyAnalysisCapsule::retain(
            Arc::clone(&self.unit),
            body,
            registry,
        )
    }
    pub(super) fn accepts(
        &self,
        body: tcl_binding::command_binding::ir::ProcedureId,
        registry: FactView<'_>,
        report: &crate::body_analysis_capsule::OriginalInterproceduralTaintReport,
    ) -> bool {
        self.body_capsule(body, registry)
            .is_some_and(|capsule| report.matches_current(&capsule, registry, self.dialect))
    }
}

impl OriginalOptimiserSourceOrigin {
    /// Same retained source-build issuer, separate from value equality of the
    /// immutable request and from the rebuilt CU's own token attachment.
    #[must_use]
    pub fn same_request_allocation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// This request's allocation identity, for binding's same-request check.
    #[must_use]
    pub fn request_identity(&self) -> tcl_binding::command_binding::OriginalSourceRequestIdentity {
        tcl_binding::command_binding::OriginalSourceRequestIdentity::of_allocation(self.0.clone())
    }

    /// The analysis context this origin was built under.
    #[must_use]
    pub fn analysis_context(&self) -> &tcl_analysis::value_transfer::AnalysisContextKey {
        &self.0.analysis_context
    }
    /// Whether the prepared analysis context is the current evaluator's.
    #[must_use]
    pub fn is_current_analysis_context(&self) -> bool {
        self.0.analysis_context.evaluator_revision
            == u64::from(
                tcl_registry::facts::HookDispatch::thread()
                    .evaluator_generation()
                    .0,
            )
    }
    /// The retained source entry, when the request matches and its context is current.
    #[must_use]
    pub fn source_analysis_entry_for_current_analysis(
        &self,
        source: &str,
        registry: FactView<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
        external: Option<&crate::unit_scope::CallSiteEvidence>,
    ) -> Option<Arc<tcl_binding::command_binding::SourceAnalysisEntry>> {
        self.matches_source_request(source, registry, input, external)
            .then(|| Arc::new(self.0.entry.clone()))
    }
    fn matches_source_request(
        &self,
        source: &str,
        registry: FactView<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
        external: Option<&crate::unit_scope::CallSiteEvidence>,
    ) -> bool {
        self.0.image == tcl_lexer::SourceImage::document(source)
            && &self.0.input == input
            && self.0.registry == registry.snapshot()
            && self.0.external_call_sites.as_ref() == external
            && self.is_current_analysis_context()
    }
    /// Rebuild the unit from the retained inputs, when the request matches and its
    /// context is current.
    #[must_use]
    pub fn rebuild_for_current_analysis(
        &self,
        source: &str,
        registry: FactView<'_>,
        input: &tcl_model::input::ResolvedAnalysisInput,
        external: Option<&crate::unit_scope::CallSiteEvidence>,
    ) -> Option<CompilationUnit> {
        if !self.matches_source_request(source, registry, input, external) {
            return None;
        }
        // Reuse the same private source pipeline once, with the exact original
        // retained declaration/sidecar and entry inputs. No pathless surface or
        // fresh evidence is substituted for the current analysis's producer.
        let options = UnitBuildOptions {
            registry,
            defer_top_level: self.0.defer_top_level,
            config: self.0.input.lexer_config(),
            dialect: self.0.dialect,
            external_call_sites: self.0.external_call_sites.as_ref(),
            declared_commands: self.0.declared_commands.as_ref(),
        };
        let rebuilt = match self.0.ingress {
            OriginalSourceBuildIngress::ExplicitStandalone => {
                CompilationUnit::build_standalone_with_analysis_input(
                    source,
                    options,
                    &self.0.input,
                )?
            }
            OriginalSourceBuildIngress::DefaultAuthoring => {
                CompilationUnit::build_with_retained_entry_and_source_syntax(
                    source,
                    options,
                    None,
                    super::OriginalBodyCacheInputs {
                        legacy: None,
                        original: None,
                        module: None,
                    },
                    None,
                    None,
                    (None, None, None, None),
                )
            }
            OriginalSourceBuildIngress::SuppliedDocument => {
                match self.0.entry.analyser_source_settings.as_ref() {
                    Some(settings) => {
                        CompilationUnit::build_with_analysis_input_and_source_settings(
                            source,
                            options,
                            None,
                            &self.0.input,
                            settings,
                        )
                    }
                    None => CompilationUnit::build_with_analysis_input(
                        source,
                        options,
                        None,
                        &self.0.input,
                    ),
                }
            }
            OriginalSourceBuildIngress::RetainedEntry => {
                CompilationUnit::build_with_analysis_input(
                    source,
                    options,
                    Some(&self.0.entry),
                    &self.0.input,
                )
            }
        };
        (rebuilt.original_optimiser_source_origin() == Some(self)).then_some(rebuilt)
    }
}
