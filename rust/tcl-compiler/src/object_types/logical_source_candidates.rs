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

//! Scoped readonly receiver suggestions retain their original analysis owner.

use super::{ObjectFactOwner, ObjectHandleFacts, OwnerSpan};
use crate::compilation_unit::CompilationUnit;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tcl_binding::command_binding::BodyReport;
use tcl_binding::command_binding::ModuleDefinitionScripts;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_core_types::BodyFrameId;
use tcl_lexer::{NativeWord, SourceImage};
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::RegistrySemanticKey;
use tcl_registry::facts::FactView;

#[derive(Debug, Clone)]
pub(super) struct LogicalSourceCandidateOwner {
    realm: Arc<tcl_binding::realm::CommandBindingRealm>,
    image: SourceImage,
    input: ResolvedAnalysisInput,
    registry: RegistrySemanticKey,
    scopes: Vec<OwnerSpan>,
    classes: HashMap<(ObjectFactOwner, String), HashSet<String>>,
    instance_variables: HashMap<ObjectFactOwner, HashSet<String>>,
    frames: HashSet<BodyFrameId>,
    original_classes: HashSet<ObjectFactOwner>,
    definition_classes: HashSet<ObjectFactOwner>,
}

// Presentation equality cannot substitute for the current retained issuer.
impl PartialEq for LogicalSourceCandidateOwner {
    fn eq(&self, other: &Self) -> bool {
        self.image == other.image
            && self.input == other.input
            && self.registry == other.registry
            && self.scopes == other.scopes
            && self.classes == other.classes
            && self.instance_variables == other.instance_variables
    }
}

pub(super) struct LogicalCandidateReport<'a> {
    pub(super) instance_variables: &'a HashMap<ObjectFactOwner, HashSet<String>>,
    pub(super) frames: &'a HashSet<BodyFrameId>,
    pub(super) original_classes: &'a HashSet<ObjectFactOwner>,
    pub(super) definition_classes: &'a HashSet<ObjectFactOwner>,
}

impl LogicalSourceCandidateOwner {
    pub(super) fn authenticated_report_parts<'a>(
        &'a self,
        facts: &ObjectHandleFacts,
        analysis: &dyn BodyReport,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
        registry: &RegistrySemanticKey,
    ) -> Option<LogicalCandidateReport<'a>> {
        let realm = analysis.retained_command_realm_arc()?;
        if !Arc::ptr_eq(&self.realm, realm)
            || !realm.matches_resolved_analysis_input(input)
            || analysis.resolved_input() != Some(input)
            || !analysis.matches_original_source_image(image, input.lexer_config())
        {
            return None;
        }
        self.report_parts(facts, image, input, registry)
    }

    pub(super) fn report_parts<'a>(
        &'a self,
        facts: &ObjectHandleFacts,
        image: &SourceImage,
        input: &ResolvedAnalysisInput,
        registry: &RegistrySemanticKey,
    ) -> Option<LogicalCandidateReport<'a>> {
        (self.image == *image
            && self.input == *input
            && self.registry == *registry
            && self.scopes == facts.owner_spans
            && self.classes == facts.by_scope)
            .then_some(LogicalCandidateReport {
                instance_variables: &self.instance_variables,
                frames: &self.frames,
                original_classes: &self.original_classes,
                definition_classes: &self.definition_classes,
            })
    }
}

/// Scoped possible receiver classes. Contents versions remain unioned and
/// unknown alternatives remain possible; this is no runtime read or dispatch proof.
pub struct LogicalSourceReceiverClassCandidates<'a> {
    classes: &'a HashSet<String>,
}
impl<'a> LogicalSourceReceiverClassCandidates<'a> {
    /// Possible classes from the actual analytical owner, without name-map joins.
    pub fn classes(&self) -> impl Iterator<Item = &'a String> + 'a {
        self.classes.iter()
    }
    /// Source suggestions do not close unrepresented contents or execution.
    #[must_use]
    pub const fn has_unknown_residual(&self) -> bool {
        true
    }
    /// The scoped producer joins all represented contents versions.
    #[must_use]
    pub const fn contents_versions_are_unioned(&self) -> bool {
        true
    }
}

fn definition_receiver_is_current(
    owner: &ObjectFactOwner,
    method: &tcl_binding::command_binding::ir::MethodDef,
    module: &tcl_binding::command_binding::ir::Module,
    registry: FactView<'_>,
) -> bool {
    let ObjectFactOwner::DefinitionScript { definition, .. } = owner else {
        return false;
    };
    if method.definition_scope != Some(*definition) {
        return false;
    }
    let Some(source) = module.original_definition_script_source(*definition, registry) else {
        return false;
    };
    method.span.is_some_and(|span| {
        source.content_span().start() <= span.start() && span.end() <= source.content_span().end()
    })
}

pub(super) fn logical_source_unit_input<'a>(
    analysis: &'a dyn BodyReport,
    unit: &CompilationUnit,
    registry: FactView<'_>,
) -> Option<(
    &'a ResolvedAnalysisInput,
    &'a Arc<tcl_binding::realm::CommandBindingRealm>,
    &'a SourceImage,
)> {
    let input = analysis.resolved_input()?;
    let realm = analysis.retained_command_realm_arc()?;
    let image = realm.original_source_image()?;
    let module = &unit.ir_module;
    if !analysis.allows_retained_logical_declaration_advice()
        || !input.has_logical_source_name_context()
        || !realm.matches_resolved_analysis_input(input)
        || image.try_text().ok() != Some(unit.source.as_str())
        || &module.source != image
        || module.source_metadata_input.as_ref() != Some(input)
        || module.native_lexer_config() != input.lexer_config()
        || module.source_entry().native_entry.is_some()
        || module.source_entry().unknown_entry
        || module
            .facts
            .retained_source_bindings
            .as_ref()
            .is_none_or(|held| !held.matches_module(module, registry))
        || registry.snapshot().semantic_key()
            != input
                .borrowed_context_registry()
                .commands()
                .facts()
                .snapshot()
                .semantic_key()
    {
        return None;
    }
    Some((input, realm, image))
}

impl ObjectHandleFacts {
    /// Retain the scoped receiver candidates under `analysis`'s source owner, or
    /// none when the unit is not that report's.
    pub fn retain_logical_source_candidates(
        &mut self,
        analysis: &dyn BodyReport,
        unit: &CompilationUnit,
        registry: FactView<'_>,
    ) {
        self.logical_source_candidates = None;
        let Some((input, realm, image)) = logical_source_unit_input(analysis, unit, registry)
        else {
            return;
        };
        let module = &unit.ir_module;
        let frames = unit
            .all_body_function_units()
            .filter_map(|function| {
                if std::ptr::eq(function, std::ptr::from_ref(&unit.top_level)) {
                    Some(BodyFrameId::Top(module.procedure_ids.module_id()))
                } else {
                    function
                        .body_id
                        .filter(|id| {
                            module.procedure_ids.owns(*id)
                                && (module.methods.contains_key(id)
                                    || module
                                        .original_source_procedure_bodies()
                                        .any(|(body, _)| body == id))
                                && function
                                    .invocation_metadata_context_for_module(registry, module)
                                    .is_some()
                        })
                        .map(BodyFrameId::Body)
                }
            })
            .collect::<HashSet<_>>();
        if self.owner_spans.iter().any(|scope| match scope.frame {
            BodyFrameId::Top(id) => {
                id != module.procedure_ids.module_id()
                    || scope.span
                        != tcl_lexer::Span::new(
                            0,
                            u32::try_from(unit.source.len()).unwrap_or(u32::MAX),
                        )
            }
            BodyFrameId::Body(id) => {
                !module.procedure_ids.owns(id)
                    || module.methods.get(&id).map_or_else(
                        || {
                            let mut bodies = module
                                .original_source_procedure_bodies()
                                .filter(|(body, _)| **body == id);
                            bodies
                                .next()
                                .is_none_or(|(_, body)| body.span != scope.span)
                                || bodies.next().is_some()
                        },
                        |method| method.span != Some(scope.span),
                    )
            }
        }) {
            return;
        }
        let mut instance_variables = HashMap::<ObjectFactOwner, HashSet<String>>::new();
        let mut original_classes = HashSet::new();
        let mut definition_classes = HashSet::new();
        for (id, method) in &module.methods {
            if !frames.contains(&BodyFrameId::Body(*id)) {
                continue;
            }
            if let Some(owner) = self
                .owner_spans
                .iter()
                .find(|scope| scope.frame == BodyFrameId::Body(*id))
                .and_then(|scope| scope.class_owner.as_ref())
            {
                if let ObjectFactOwner::OriginalClass { allocation, .. } = owner
                    && method
                        .facts
                        .original_receiver_context
                        .as_ref()
                        .and_then(|context| context.declaring_allocation())
                        == Some(allocation)
                    && allocation.site.source.source_image() == image
                {
                    original_classes.insert(owner.clone());
                }
                if definition_receiver_is_current(owner, method, module, registry) {
                    definition_classes.insert(owner.clone());
                }
                instance_variables
                    .entry(owner.clone())
                    .or_default()
                    .extend(method.instance_vars.iter().cloned());
            }
        }
        self.logical_source_candidates = Some(Arc::new(LogicalSourceCandidateOwner {
            realm: Arc::clone(realm),
            image: image.clone(),
            input: input.clone(),
            registry: registry.snapshot().semantic_key(),
            scopes: self.owner_spans.clone(),
            classes: self.by_scope.clone(),
            instance_variables,
            frames,
            original_classes,
            definition_classes,
        }));
    }
}

impl ObjectHandleFacts {
    /// Actual original scalar head geometry selects scoped completion advice.
    /// Missing source ownership is terminal and cannot borrow physical read maps.
    #[must_use]
    pub fn logical_source_receiver_class_candidates<'a>(
        &'a self,
        analysis: &dyn BodyReport,
        head: &NativeWord,
        registry: FactView<'_>,
    ) -> Option<LogicalSourceReceiverClassCandidates<'a>> {
        let facts = self;
        let owner = facts.logical_source_candidates.as_ref()?;
        let current = analysis.retained_command_realm_arc()?;
        if !analysis.allows_retained_logical_declaration_advice()
            || !Arc::ptr_eq(current, &owner.realm)
            || analysis.resolved_input() != Some(&owner.input)
            || !current.matches_resolved_analysis_input(&owner.input)
            || !analysis.matches_original_source_image(&owner.image, owner.input.lexer_config())
            || current.original_source_image() != Some(&owner.image)
            || registry.snapshot().semantic_key() != owner.registry
            || facts.owner_spans != owner.scopes
            || facts.by_scope != owner.classes
            || head.image() != &owner.image
            || head.config().nested() != owner.input.lexer_config().nested()
            || head.group().expand
        {
            return None;
        }
        let reference =
            tcl_lexer::word_parts::whole_var_ref(head.bytes(), head.config()).ok()??;
        if reference.index.is_some()
            || reference.name.contains(&0)
            || tcl_syntax::naming::split_element_ref_bytes(reference.name).is_some()
        {
            return None;
        }
        let name = std::str::from_utf8(reference.name).ok()?;
        let parts = head.executable_parts().list(head.executable_parts().root());
        let [part] = parts else {
            return None;
        };
        if !matches!(
            part.part,
            tcl_lexer::ExecutablePart::Variable { index: None, .. }
        ) || part.span != head.word_span()
        {
            return None;
        }
        let scope = facts.owner_at(part.span.start())?;
        if !owner.frames.contains(&scope.frame) {
            return None;
        }
        let key = scope
            .class_owner
            .as_ref()
            .filter(|class| {
                owner
                    .instance_variables
                    .get(*class)
                    .is_some_and(|names| names.contains(name))
            })
            .cloned()
            .unwrap_or(ObjectFactOwner::Frame(scope.frame));
        match &key {
            ObjectFactOwner::Frame(frame) if !owner.frames.contains(frame) => return None,
            ObjectFactOwner::OriginalClass { .. } if !owner.original_classes.contains(&key) => {
                return None;
            }
            ObjectFactOwner::DefinitionScript { .. }
                if !owner.definition_classes.contains(&key) =>
            {
                return None;
            }
            _ => {}
        }
        let classes = owner.classes.get(&(key, name.to_owned()))?;
        (!classes.is_empty()).then_some(LogicalSourceReceiverClassCandidates { classes })
    }
}
