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

//! Source cuts and conditional associations retain different kernel issuers.

use super::{AnalysisResult, OriginalProjectSourceLoad, capture_original_project_source_load_at};
use crate::command_binding::{OriginalSourceCommandTransitionAdvice, OriginalSourcePointEntry};
use crate::registry_invocation::source_structure::OriginalRegistrySource;
use std::sync::Arc;

/// A source association cannot supply a current cut or prove body inactivity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginalProjectSourceFrontier {
    /// Actual finite original continuation and its pre-handler source point.
    CurrentCut(OriginalProjectSourceCurrentCut),
    /// Conditional declaration/deferred-body association with retained debts.
    ConditionalAssociation(OriginalProjectSourceAssociation),
    /// This view cannot issue either receipt. The host retains local debt.
    Unknown,
}

/// A finite source cut in the exact still-current parent interpretation.
/// Physical publication, path selection and child input remain host obligations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginalProjectSourceCurrentCut {
    load: Box<OriginalProjectSourceLoad>,
    kernel: Box<crate::command_binding::OriginalSourceFiniteCut>,
    region: Option<crate::command_binding::OriginalSourceConditionalRegion>,
}
impl OriginalProjectSourceCurrentCut {
    /// The actual original path/schema card, without physical loading proof.
    #[must_use]
    pub fn source_load(&self) -> &OriginalProjectSourceLoad {
        &self.load
    }
    /// The same genuine source-only child ingress, never a Native entry.
    #[must_use]
    pub fn point(&self) -> &OriginalSourcePointEntry {
        self.kernel.point()
    }
    /// Raw path assignments before this cut's actual handler head. This omits
    /// the current `SourceLoad` barrier, never a preceding opaque/write barrier.
    /// Physical filename and genuine imported global homes remain host-owned;
    /// no runtime value, local-cell import or child-return continuity is granted.
    #[must_use]
    pub fn path_advice_before_handler(
        &self,
        parent: &AnalysisResult,
    ) -> Option<crate::auto_path_eval::PathConstantAssignments> {
        self.matches_parent_analysis(parent).then_some(())?;
        let head = self.load.words.head_source()?.word()?;
        crate::auto_path_eval::path_constant_prefix_for_source_analysis(
            head.image().try_text().ok()?,
            parent,
            head.span().start(),
        )
    }

    /// Rejoin this exact parent view; physical publication is independent.
    #[must_use]
    pub fn matches_parent_analysis(&self, parent: &AnalysisResult) -> bool {
        self.region.as_ref() == parent.original_source_region.as_ref()
            && self.kernel.matches_parent_analysis(parent)
            && self.load.authenticated_frontier_words(parent).is_some()
    }
}

/// A selected original body and load retain applicability and execution debts.
/// This grants no body inactivity, active cut, frame, Normal or child analysis.
#[derive(Clone)]
pub struct OriginalProjectSourceAssociation(Arc<AssociationPayload>);
struct AssociationPayload {
    load: OriginalProjectSourceLoad,
    owner: Arc<crate::command_binding::OriginalSourceAnalysisOwner>,
    body: Arc<crate::registry_invocation::OriginalSourceScriptBody>,
    advice: Arc<OriginalSourceCommandTransitionAdvice>,
    region: Option<crate::command_binding::OriginalSourceConditionalRegion>,
}
impl std::fmt::Debug for OriginalProjectSourceAssociation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OriginalProjectSourceAssociation")
            .field("body", &self.0.body.content_span())
            .finish_non_exhaustive()
    }
}
impl PartialEq for OriginalProjectSourceAssociation {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0.owner, &other.0.owner)
            && self.0.load == other.0.load
            && self.0.body == other.0.body
            && self.0.advice == other.0.advice
            && self.0.region == other.0.region
    }
}
impl Eq for OriginalProjectSourceAssociation {}
impl OriginalProjectSourceAssociation {
    /// Actual retained path/schema card; a dynamic operand cannot attest a URI.
    #[must_use]
    pub fn source_load(&self) -> &OriginalProjectSourceLoad {
        &self.0.load
    }
    /// Positive selected body lineage, independently of entered execution.
    #[must_use]
    pub fn source_body(&self) -> &crate::registry_invocation::OriginalSourceScriptBody {
        &self.0.body
    }
    /// Original applicability/lookup obligations remain attached, unflattened.
    #[must_use]
    pub fn source_advice(&self) -> &OriginalSourceCommandTransitionAdvice {
        &self.0.advice
    }
    /// Same actual current parent attachment, including any partial region.
    /// Byte-equal foreign parents cannot renew this attachment. The host
    /// separately revalidates physical publication and retirement.
    #[must_use]
    pub fn matches_parent_analysis(&self, parent: &AnalysisResult) -> bool {
        self.0.load.capture_source_association(parent).as_ref() == Some(self)
    }
}

impl crate::command_binding::OriginalSourceConditionalRegion {
    /// Transfer one retained prefix association/debt only through this region's
    /// actual replay of the same complete original command vector. The returned
    /// load/frontier pair belongs to the exact region view. Even Unknown retains
    /// that reissued load for a later exact replay; missing replay leaves the
    /// old debt unresolved. Physical publication remains independently checked.
    #[must_use]
    pub fn reissued_source_frontier(
        &self,
        prefix: &AnalysisResult,
        original_load: &OriginalProjectSourceLoad,
        region_analysis: &AnalysisResult,
    ) -> Option<(OriginalProjectSourceLoad, OriginalProjectSourceFrontier)> {
        let original = original_load.authenticated_frontier_words(prefix)?;
        self.reissues_original_source_command(prefix, region_analysis, &original)
            .then_some(())?;
        let image = self.source_image();
        let head = original.first()?;
        let current = capture_original_project_source_load_at(
            image.try_text().ok()?,
            region_analysis,
            head.span().start(),
        )?;
        (current.authenticated_frontier_words(region_analysis)? == original).then_some(())?;
        let frontier = current.frontier(region_analysis);
        Some((current, frontier))
    }
}

impl OriginalProjectSourceLoad {
    /// Classify only from the actual finite kernel or selected body issuer.
    /// Unknown is terminal local debt. Missing points and compiler reachability
    /// never prove an inactive body or a standalone child interpretation.
    #[must_use]
    pub fn frontier(&self, parent: &AnalysisResult) -> OriginalProjectSourceFrontier {
        if self.authenticated_frontier_words(parent).is_none() {
            return OriginalProjectSourceFrontier::Unknown;
        }
        if let Some(point) = self.source_point_entry(parent)
            && let Some(kernel) = parent.retained_command_realm().and_then(|realm| {
                realm
                    .source_bindings_ref()
                    .original_source_finite_cut(point, parent)
            })
        {
            return OriginalProjectSourceFrontier::CurrentCut(OriginalProjectSourceCurrentCut {
                load: Box::new(self.clone()),
                kernel: Box::new(kernel),
                region: parent.original_source_region.clone(),
            });
        }
        self.capture_source_association(parent).map_or(
            OriginalProjectSourceFrontier::Unknown,
            OriginalProjectSourceFrontier::ConditionalAssociation,
        )
    }

    fn authenticated_frontier_words(
        &self,
        parent: &AnalysisResult,
    ) -> Option<Vec<tcl_lexer::NativeWord>> {
        // A selected encoding needs its own child decode obligation/issuer.
        if self.path_at != 0 || self.words.arguments().len() != 1 {
            return None;
        }
        let input = parent.resolved_input.as_ref()?;
        let realm = parent.retained_command_realm()?;
        let image = realm.original_source_image()?;
        if !self.matches_source(image, input)
            || !parent.matches_original_source_image(image, input.lexer_config())
            || !realm.matches_resolved_analysis_input(input)
            || !realm
                .source_bindings_ref()
                .source_frontier_parent_view_matches(parent)
            || parent
                .original_source_region
                .as_ref()
                .is_some_and(|region| !region.matches_region_analysis(parent))
        {
            return None;
        }
        let offset = self.words.head_source()?.word()?.span().start();
        let selected =
            capture_original_project_source_load_at(image.try_text().ok()?, parent, offset)?;
        if selected != *self {
            return None;
        }
        let (actual_input, actual_realm, original) =
            super::super::registered_original_words_at(image.try_text().ok()?, parent, offset)?;
        (actual_input == input
            && std::ptr::eq(actual_realm, realm)
            && original.len() == 2
            && original.iter().all(|word| !word.group().expand)
            && self.words.head_source()?.word()? == &original[0]
            && self.path_word()? == &original[1])
            .then_some(original)
    }

    fn capture_source_association(
        &self,
        parent: &AnalysisResult,
    ) -> Option<OriginalProjectSourceAssociation> {
        let original = self.authenticated_frontier_words(parent)?;
        let input = parent.resolved_input.as_ref()?;
        let context = input.context_registry();
        let realm = parent.retained_command_realm()?;
        let bindings = realm.source_bindings_ref();
        let owner = bindings.original_analysis_owner()?;
        owner.matches(bindings, input).then_some(())?;
        let OriginalRegistrySource::SourceTransitions(advice) = self.words.source() else {
            return None;
        };
        let body = advice.original_source_load_association_body()?;
        if !advice.matches_source(original[0].image(), input.lexer_config())
            || !advice.matches_context(&context)
            || advice.original_words() != original
            || !body.matches_source(original[0].image(), input.lexer_config())
            || !body.matches_context(&context)
            || !body
                .original_commands(&context)?
                .iter()
                .any(|command| command.words == original)
        {
            return None;
        }
        let body_words = body.source_words();
        let OriginalRegistrySource::SourceTransitions(declaration) = body_words.source() else {
            return None;
        };
        if !declaration.matches_source(original[0].image(), input.lexer_config())
            || !declaration.matches_context(&context)
            || !declaration.uncertain_operations().is_empty()
            || advice
                .uncertain_operations()
                .iter()
                .any(|operation| operation.as_ref() != declaration.original_words())
        {
            return None;
        }
        let mut arguments = (0..body_words.arguments().len()).filter(|&argument| {
            body_words.original_argument_word(argument) == Some(body.original_container())
        });
        let argument = arguments.next()?;
        arguments.next().is_none().then_some(())?;
        body_words.with_source_schema(&context, |schema| {
            (schema.semantics.body_interpreter == tcl_registry::BodyInterpreter::Current
                && schema.authored_source_script_timing_at(argument)
                    == Some(tcl_registry::ScriptTiming::Deferred))
            .then_some(())
        })??;
        if bindings.source_association_has_conflicting_entry(declaration.site(), argument, &body) {
            return None;
        }
        Some(OriginalProjectSourceAssociation(Arc::new(
            AssociationPayload {
                load: self.clone(),
                owner: Arc::clone(owner),
                body,
                advice: Arc::clone(advice),
                region: parent.original_source_region.clone(),
            },
        )))
    }
}
