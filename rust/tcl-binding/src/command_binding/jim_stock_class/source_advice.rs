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

//! Source-advice custody from a completed modeled stock class publication.

use super::{Arc, OriginalJimStockClass, SourceCommandBindings, SourceJimClassHelper};
use crate::command_binding::source_command_world::OriginalCommandPublication;
use crate::command_binding::{BindingBaseline, OriginalSourceAnalysisOwner, SourceBindingPoint};

#[derive(Clone)]
pub(in crate::command_binding) struct OriginalJimStockSourceEffects {
    class: Arc<OriginalJimStockClass>,
    owner: Arc<OriginalSourceAnalysisOwner>,
    baseline: Arc<BindingBaseline>,
    publications: Vec<Arc<OriginalCommandPublication>>,
}
impl std::fmt::Debug for OriginalJimStockSourceEffects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalJimStockSourceEffects")
            .field("publications", &self.publications.len())
            .finish_non_exhaustive()
    }
}
impl PartialEq for OriginalJimStockSourceEffects {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.class, &other.class)
            && Arc::ptr_eq(&self.owner, &other.owner)
            && Arc::ptr_eq(&self.baseline, &other.baseline)
            && self.publications == other.publications
    }
}
impl Eq for OriginalJimStockSourceEffects {}

impl super::OriginalJimStockName {
    pub(in crate::command_binding) fn is_source_class_dispatcher(&self) -> bool {
        self.helper == SourceJimClassHelper::Dispatcher
            && self.method.is_none()
            && self.owner.base.is_none()
    }
    pub(in crate::command_binding) fn same_source_class_helper(
        &self,
        other: &Self,
        helper: SourceJimClassHelper,
    ) -> bool {
        Arc::ptr_eq(&self.owner, &other.owner) && other.method.is_none() && other.helper == helper
    }
    pub(in crate::command_binding) fn matches_class_continuation(
        &self,
        point: &crate::command_binding::SourceBindingPoint,
    ) -> bool {
        self.is_source_class_dispatcher()
            && !point.dispatch
            && !point.declaration_preview
            && point.realm == tcl_dialect::model::InvocationRealm::RuleLoader
            && point.continuation_of.as_ref().is_some_and(|site| {
                site.offset == self.owner.site.offset
                    && Arc::ptr_eq(&site.source, &self.owner.site.source)
            })
    }
    pub(in crate::command_binding) fn source_class_effects(
        &self,
        owner: &Arc<OriginalSourceAnalysisOwner>,
        bindings: &SourceCommandBindings,
        point_index: usize,
        publications: Vec<Arc<OriginalCommandPublication>>,
    ) -> Option<OriginalJimStockSourceEffects> {
        let point = bindings.points.get(point_index)?;
        let state = &point.state;
        let input = state.baseline.metadata_context.source_analysis_input()?;
        (Arc::ptr_eq(owner, bindings.original_analysis_owner()?) && owner.matches(bindings, input))
            .then_some(())?;
        self.matches_class_continuation(point).then_some(())?;
        self.matches_publication_state(state).then_some(())?;
        for (helper, publication) in self.owner.recipe.publications().iter().zip(&publications) {
            let crate::signature_scan::scope::SignatureSourceNameInput::OriginalValue(value) =
                publication.name_input()
            else {
                return None;
            };
            self.same_source_class_helper(value.jim_stock_name()?, *helper)
                .then_some(())?;
            let key =
                state.original_command_key_for_slot(publication.slot(), publication.policy())?;
            let bindings = state.original_bindings_for_key(&key)?;
            let super::MayBinding::Target(target) = bindings.first()? else {
                return None;
            };
            (bindings.len() == 1
                && publication
                    .has_implementation_allocation(target.implementation_allocation.as_ref()?))
            .then_some(())?;
        }
        (self.owner.recipe.publications().len() == publications.len()).then_some(())?;
        Some(OriginalJimStockSourceEffects {
            class: Arc::clone(&self.owner),
            owner: Arc::clone(owner),
            baseline: Arc::clone(&state.baseline),
            publications,
        })
    }
}
impl OriginalJimStockSourceEffects {
    pub(in crate::command_binding) fn matches_seed(
        &self,
        owner: Option<&Arc<OriginalSourceAnalysisOwner>>,
        origin: &Arc<tcl_names::origin::SourceOriginId>,
        baseline: &Arc<BindingBaseline>,
    ) -> bool {
        owner.is_some_and(|owner| Arc::ptr_eq(owner, &self.owner))
            && Arc::ptr_eq(baseline, &self.baseline)
            && Arc::ptr_eq(origin, &self.class.site.source)
    }
    pub(in crate::command_binding) fn original(&self) -> &[tcl_lexer::NativeWord] {
        &self.class.original
    }
    pub(in crate::command_binding) fn publications(
        &self,
        original: &[tcl_lexer::NativeWord],
        policy: tcl_syntax::naming::NamePolicyProtocol,
    ) -> Option<&[Arc<OriginalCommandPublication>]> {
        (self.class.original == original
            && self.class.policy == policy
            && self.class.base.is_none())
        .then_some(self.publications.as_slice())
    }
}
impl SourceBindingPoint {
    pub(in crate::command_binding) fn is_jim_stock_continuation_candidate(&self) -> bool {
        self.continuation_of.is_some()
            && !self.declaration_preview
            && !self.dispatch
            && self.realm == tcl_dialect::model::InvocationRealm::RuleLoader
            && self
                .state
                .original_command_world
                .may_hold_jim_stock_publication()
    }
}

impl SourceCommandBindings {
    pub(in crate::command_binding) fn original_jim_stock_source_effects(
        &self,
    ) -> Vec<OriginalJimStockSourceEffects> {
        let Some(owner) = self.original_analysis_owner() else {
            return Vec::new();
        };
        let Some(origin) = self.source_origin() else {
            return Vec::new();
        };
        let Some(indices) = self.jim_stock_continuation_points.as_ref() else {
            return Vec::new();
        };
        let mut effects = Vec::new();
        for &point_index in indices {
            let point = &self.points[point_index];
            debug_assert!(point.is_jim_stock_continuation_candidate());
            // Candidate ordinals carry no authority across an origin or baseline change.
            if !point
                .continuation_of
                .as_ref()
                .is_some_and(|site| Arc::ptr_eq(&site.source, origin))
                || !Arc::ptr_eq(&point.state.baseline, &self.final_state.baseline)
            {
                continue;
            }
            for effect in point.state.original_command_world.jim_stock_source_effects(
                self,
                point_index,
                owner,
            ) {
                if !effects.contains(&effect) {
                    effects.push(effect);
                }
            }
        }
        effects
    }
}
