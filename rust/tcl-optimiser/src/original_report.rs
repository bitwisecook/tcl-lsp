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

//! Complete original optimiser collections, distinct from editable report vectors.

use super::Optimisation;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tcl_compiler::body_analysis_capsule::BodyAnalysisCapsule;
use tcl_compiler::compilation_unit::OriginalOptimiserPreparedUnit;
use tcl_compiler::compilation_unit::{CompilationUnit, OriginalOptimiserSourceOrigin};
use tcl_registry::facts::FactView;

type Dialect = Option<&'static tcl_dialect::DialectProfile>;

/// An entire ordered raw worker result. The reporting payload remains available
/// when the producer cannot issue an original-source collection receipt.
#[derive(Debug, Clone)]
pub struct OriginalRawOptimiserReport {
    members: Vec<Optimisation>,
    owner: Option<OriginalOptimiserPreparedUnit>,
}
impl OriginalRawOptimiserReport {
    pub(super) fn from_worker(
        members: Vec<Optimisation>,
        owner: Option<OriginalOptimiserPreparedUnit>,
    ) -> Self {
        Self { members, owner }
    }
    /// Actual report output, without a permission to reconstruct or slice a batch.
    #[must_use]
    pub fn members(&self) -> &[Optimisation] {
        &self.members
    }
    pub(super) fn current_owner(
        &self,
        cu: &CompilationUnit,
        registry: FactView<'_>,
        dialect: Dialect,
    ) -> Option<&OriginalOptimiserPreparedUnit> {
        self.owner
            .as_ref()
            .filter(|owner| owner.matches_worker(cu, registry, dialect))
    }
}
impl PartialEq for OriginalRawOptimiserReport {
    fn eq(&self, other: &Self) -> bool {
        self.members == other.members
            && match (&self.owner, &other.owner) {
                (Some(left), Some(right)) => {
                    left.unit() == right.unit() && left.origin() == right.origin()
                }
                (None, None) => true,
                _ => false,
            }
    }
}

/// One complete body-local projection, retaining the actual capsule dependency
/// and effective worker dialect separately from its relative reporting members.
#[derive(Debug, Clone)]
pub struct OriginalBodyOptimiserReport {
    members: Vec<Optimisation>,
    capsule: BodyAnalysisCapsule,
    dialect: Dialect,
    issued: bool,
    analysis_context: Option<tcl_analysis::value_transfer::AnalysisContextKey>,
}
impl OriginalBodyOptimiserReport {
    pub(crate) fn from_body_worker(
        capsule: &BodyAnalysisCapsule,
        raw: OriginalRawOptimiserReport,
        registry: FactView<'_>,
        dialect: Dialect,
    ) -> Self {
        let analysis_context = raw
            .current_owner(capsule.unit(), registry, dialect)
            .map(|owner| owner.origin().analysis_context().clone());
        let issued = analysis_context.is_some();
        let span = capsule.procedure().span;
        let outside: HashSet<_> = raw
            .members
            .iter()
            .filter(|edit| edit.span.start() < span.start() || span.end() < edit.span.end())
            .filter_map(|edit| edit.group)
            .collect();
        let members = raw
            .members
            .into_iter()
            .filter(|edit| {
                span.start() <= edit.span.start()
                    && edit.span.end() <= span.end()
                    && edit.group.is_none_or(|group| !outside.contains(&group))
            })
            .map(|mut edit| {
                edit.span = tcl_lexer::Span::new(
                    edit.span.start() - span.start(),
                    edit.span.end() - span.start(),
                );
                edit.issued_rewrite = None;
                edit
            })
            .collect();
        Self {
            members,
            capsule: capsule.clone(),
            dialect,
            issued,
            analysis_context,
        }
    }
    /// Complete relative report output. Empty is distinct from unavailable issuance.
    #[must_use]
    pub fn members(&self) -> &[Optimisation] {
        &self.members
    }
}
/// Complete body projection, including an empty projection, from one actual
/// raw worker run over `capsule`'s unit. Missing issuance never discards or
/// reruns report output.
#[must_use]
pub fn original_body_optimiser_report(
    capsule: &BodyAnalysisCapsule,
    registry: FactView<'_>,
    dialect: Option<&'static tcl_dialect::DialectProfile>,
) -> OriginalBodyOptimiserReport {
    let raw = super::optimise_unit_raw_report(capsule.unit(), registry, dialect);
    OriginalBodyOptimiserReport::from_body_worker(capsule, raw, registry, dialect)
}

impl PartialEq for OriginalBodyOptimiserReport {
    fn eq(&self, other: &Self) -> bool {
        // The existing capsule's neutral correspondence, not a full old root
        // source image or allocation ID, owns permissible body memo reuse.
        self.members == other.members
            && self.capsule == other.capsule
            && self.dialect == other.dialect
            && self.issued == other.issued
            && self.analysis_context == other.analysis_context
    }
}

/// Whole body-partition assembly. The current root owns the required roster;
/// callers cannot omit an entire raw batch, an ungrouped edit or an empty body
/// and still obtain final issuance. Reports remain available on refusal.
#[derive(Debug)]
pub struct OriginalOptimiserAssembly {
    unit: CompilationUnit,
    registry: tcl_registry::RegistrySnapshot,
    dialect: Dialect,
    expected: HashMap<tcl_binding::command_binding::ir::ProcedureId, BodyAnalysisCapsule>,
    seen: HashSet<tcl_binding::command_binding::ir::ProcedureId>,
    owner: Option<OriginalOptimiserPreparedUnit>,
    raw: Vec<Optimisation>,
    group_base: u32,
    top_seen: bool,
    complete: bool,
}
impl OriginalOptimiserAssembly {
    /// Retain the actual current whole unit and every independently captured
    /// source body capsule before consuming memo reports. No body-name inverse.
    #[must_use]
    pub fn for_body_partition(
        cu: &CompilationUnit,
        registry: FactView<'_>,
        dialect: Dialect,
        capsules: &[BodyAnalysisCapsule],
    ) -> Self {
        let owner = cu
            .original_optimiser_prepared_unit(registry, dialect)
            .filter(
                tcl_compiler::compilation_unit::OriginalOptimiserPreparedUnit::is_whole_source_unit,
            );
        let mut expected = HashMap::new();
        let mut complete = cu.methods.is_empty();
        let required: HashSet<_> = cu
            .all_body_function_units()
            .filter_map(|fu| fu.body_id)
            .collect();
        for capsule in capsules {
            let id = capsule.body_id();
            complete &= required.contains(&id)
                && capsule.registry_snapshot() == &registry.snapshot()
                && capsule.unit() == cu
                && capsule.original_optimiser_analysis_context(registry, dialect)
                    == owner
                        .as_ref()
                        .map(|owner| owner.origin().analysis_context().clone())
                && cu.original_procedure_for_body(id).is_some()
                && expected.insert(id, capsule.clone()).is_none();
        }
        complete &= expected.len() == required.len()
            && cu
                .procedures
                .keys()
                .chain(cu.body_lowering_functions().map(|(id, _)| id))
                .all(|id| required.contains(id));
        Self {
            unit: cu.clone(),
            registry: registry.snapshot(),
            dialect,
            expected,
            seen: HashSet::new(),
            owner,
            raw: Vec::new(),
            group_base: 0,
            top_seen: false,
            complete,
        }
    }
    /// Derive the existing top-level-only pass view from this retained root.
    /// An unavailable source witness leaves an ordinary report-only view.
    #[must_use]
    pub fn top_level_unit(&self) -> CompilationUnit {
        if let Some(owner) = &self.owner {
            return owner.top_level_view();
        }
        let mut unit = self.unit.clone();
        unit.procedures.clear();
        unit.methods.clear();
        unit.body_units.clear();
        unit.carried_installed_lowerings.clear();
        unit.cfg_module.procedures.clear();
        unit
    }
    /// Append the whole current body's memo output, using the capsule's existing
    /// certified neutral correspondence to rebind an equivalent previous result.
    pub fn append_body(
        &mut self,
        current: &BodyAnalysisCapsule,
        report: &OriginalBodyOptimiserReport,
    ) {
        let id = current.body_id();
        self.complete &= self
            .expected
            .get(&id)
            .is_some_and(|expected| expected == current)
            && self.seen.insert(id)
            && report.capsule == *current
            && report.dialect == self.dialect
            && report.issued
            && report.analysis_context.is_some()
            && report.analysis_context
                == self
                    .owner
                    .as_ref()
                    .map(|owner| owner.origin().analysis_context().clone());
        let offset = current.procedure().span.start();
        self.append_members(report.members(), offset);
    }
    /// Append the entire genuine top-level raw collection. A public manually
    /// selected vector cannot be supplied to this operation.
    pub fn append_top_level(&mut self, report: &OriginalRawOptimiserReport) {
        self.complete &= !self.top_seen
            && self.owner.as_ref().is_some_and(|root| {
                report
                    .owner
                    .as_ref()
                    .is_some_and(|top| top.is_top_level_projection_of(root))
            });
        self.top_seen = true;
        self.append_members(report.members(), 0);
    }
    fn append_members(&mut self, members: &[Optimisation], offset: u32) {
        let max_group = members.iter().filter_map(|member| member.group).max();
        for member in members {
            let mut member = member.clone();
            let start = member.span.start().checked_add(offset);
            let end = member.span.end().checked_add(offset);
            let group = member.group.map(|group| self.group_base.checked_add(group));
            if let (Some(start), Some(end)) = (start, end) {
                member.span = tcl_lexer::Span::new(start, end);
            } else {
                self.complete = false;
            }
            if let Some(group) = group {
                member.group = group;
                self.complete &= group.is_some();
            }
            member.issued_rewrite = None;
            self.raw.push(member);
        }
        if let Some(max) = max_group {
            if let Some(base) = max
                .checked_add(1)
                .and_then(|delta| self.group_base.checked_add(delta))
            {
                self.group_base = base;
            } else {
                self.complete = false;
            }
        }
    }
    /// Run the unchanged whole-module tail exactly once. Final issuance requires
    /// every required body (including empty batches) and the original top view.
    #[must_use]
    pub fn finish_report(self) -> Vec<Optimisation> {
        let registry = self.registry.shared_registry();
        let mut finalised =
            super::finalise_optimisations(&self.raw, &self.unit, registry.facts(), self.dialect);
        if self.complete
            && self.top_seen
            && self.seen.len() == self.expected.len()
            && let Some(owner) = &self.owner
        {
            issue_final(
                &mut finalised,
                owner,
                &self.unit,
                registry.facts(),
                self.dialect,
            );
        }
        finalised
    }
}

/// Original final worker inputs and exact final rewrite members. This receipt
/// comes only from a complete sealed raw collection or complete body assembly.
#[derive(Clone, PartialEq)]
pub struct OriginalOptimiserRewriteBatch {
    image: tcl_lexer::SourceImage,
    input: tcl_model::input::ResolvedAnalysisInput,
    registry: tcl_registry::RegistrySnapshot,
    members: Vec<OptimisationPayload>,
    realm: Arc<tcl_binding::realm::CommandBindingRealm>,
    origin: OriginalOptimiserSourceOrigin,
    dialect: Dialect,
}
// The retained inputs (source image, analysis input, registry snapshot and
// realm) print as gigabytes; a failing assertion that shows an `Optimisation`
// needs only the members it issued.
impl std::fmt::Debug for OriginalOptimiserRewriteBatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalOptimiserRewriteBatch")
            .field("members", &self.members)
            .field("dialect", &self.dialect.map(|profile| profile.name))
            .finish_non_exhaustive()
    }
}
/// The issued edit a receipt authorises. The message is presentation and is
/// not part of it: rewording a report keeps its authority (#2426).
#[derive(Debug, Clone, PartialEq, Eq)]
struct OptimisationPayload {
    code: tcl_core_types::DiagCode,
    span: tcl_lexer::Span,
    replacement: String,
    group: Option<u32>,
    hint_only: bool,
}
impl From<&Optimisation> for OptimisationPayload {
    fn from(edit: &Optimisation) -> Self {
        Self {
            code: edit.code,
            span: edit.span,
            replacement: edit.replacement.clone(),
            group: edit.group,
            hint_only: edit.hint_only,
        }
    }
}
impl OriginalOptimiserRewriteBatch {
    /// Exact independently current source interpretation, not a dispatch grant.
    #[must_use]
    pub fn matches_source_realm(&self, realm: &tcl_binding::realm::CommandBindingRealm) -> bool {
        self.realm.as_ref() == realm
    }
    /// Original private source-pipeline inputs, independently rejoined by the adopter.
    #[must_use]
    pub fn source_origin(&self) -> &OriginalOptimiserSourceOrigin {
        &self.origin
    }
    /// Actual whole document image, including its source channel.
    #[must_use]
    pub fn image(&self) -> &tcl_lexer::SourceImage {
        &self.image
    }
    /// Complete original selected input.
    #[must_use]
    pub fn analysis_input(&self) -> &tcl_model::input::ResolvedAnalysisInput {
        &self.input
    }
    /// Actual immutable worker Registry.
    #[must_use]
    pub fn registry(&self) -> &tcl_registry::RegistrySnapshot {
        &self.registry
    }
}
pub(super) fn issue_final(
    selected: &mut [Optimisation],
    owner: &OriginalOptimiserPreparedUnit,
    cu: &CompilationUnit,
    registry: FactView<'_>,
    dialect: Dialect,
) {
    if !owner.matches_worker(cu, registry, dialect)
        || selected
            .iter()
            .any(|edit| cu.source.get(edit.span.as_range()).is_none())
    {
        return;
    }
    let Some(input) = cu.ir_module.source_metadata_input.as_ref() else {
        return;
    };
    let Some(realm) =
        tcl_binding::realm::document_realm_bindings_for_module(&cu.ir_module, registry)
    else {
        return;
    };
    let batch = Arc::new(OriginalOptimiserRewriteBatch {
        image: cu.ir_module.source.clone(),
        input: input.clone(),
        registry: registry.snapshot(),
        members: selected.iter().map(OptimisationPayload::from).collect(),
        realm,
        origin: owner.origin().clone(),
        dialect,
    });
    for member in selected {
        member.issued_rewrite = Some(Arc::clone(&batch));
    }
}
impl Optimisation {
    /// Original final worker receipt; manual and raw reports have none. A public
    /// payload mutation cannot borrow the earlier member's permission.
    #[must_use]
    pub fn original_rewrite_batch(&self) -> Option<&OriginalOptimiserRewriteBatch> {
        let batch = self.issued_rewrite.as_ref()?;
        batch
            .members
            .contains(&OptimisationPayload::from(self))
            .then_some(batch.as_ref())
    }
    /// Compare retained final issuer currency independently of ordinary report
    /// payload equality. Tracked aggregate containers use this to avoid keeping
    /// an old receipt merely because the visible diagnostic text stayed equal.
    #[must_use]
    pub fn same_original_rewrite_provenance(&self, other: &Self) -> bool {
        self.original_rewrite_batch() == other.original_rewrite_batch()
    }
    /// An exact entire actionable group from the same final collection. Missing,
    /// duplicated, changed and foreign members remain unavailable.
    #[must_use]
    pub fn is_original_rewrite_group(members: &[&Self]) -> bool {
        let Some(first) = members.first() else {
            return false;
        };
        let Some(batch) = first.issued_rewrite.as_ref() else {
            return false;
        };
        if members.iter().any(|member| {
            member.hint_only
                || member.group != first.group
                || member.original_rewrite_batch().is_none()
                || !member
                    .issued_rewrite
                    .as_ref()
                    .is_some_and(|other| Arc::ptr_eq(batch, other))
        }) {
            return false;
        }
        let actual: Vec<_> = members
            .iter()
            .map(|member| OptimisationPayload::from(*member))
            .collect();
        let expected: Vec<_> = match first.group {
            Some(group) => batch
                .members
                .iter()
                .filter(|member| member.group == Some(group))
                .cloned()
                .collect(),
            None => vec![OptimisationPayload::from(*first)],
        };
        actual == expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dialect-invariant receipt contract (Tcl 8.4–9.1, no interpreter): the
    /// identity a receipt authorises is the edit, not its wording.
    #[test]
    fn rewording_keeps_the_issued_payload_and_changing_the_edit_does_not() {
        let issued = Optimisation::new(
            tcl_core_types::DiagCode::O100,
            "fold",
            tcl_lexer::Span::new(6, 7),
            "6",
        );
        let mut reworded = issued.clone();
        reworded.message = "translated presentation".to_owned();
        assert_eq!(
            OptimisationPayload::from(&reworded),
            OptimisationPayload::from(&issued)
        );
        let mut edited = issued.clone();
        edited.replacement.push('7');
        assert_ne!(
            OptimisationPayload::from(&edited),
            OptimisationPayload::from(&issued)
        );
    }
}
