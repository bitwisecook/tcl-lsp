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

//! Complete report-only body owners from the actual diagnostic source unit,
//! and the bijection between two reports' issued bodies.

use std::sync::Arc;
use tcl_registry::facts::FactView;

use crate::compilation_unit::OriginalOptimiserPreparedUnit;
use tcl_binding::command_binding::ModuleDefinitionScripts;
use tcl_binding::command_binding::ir::{MethodKind, Procedure, ProcedureBodyKind, ProcedureId};
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_core_types::ProcedureModuleId;
use tcl_lexer::{NativeWord, Span};
use tcl_names::command::CommandAllocationSite;
use tcl_names::namespace::SourceNamespaceKey;
use tcl_names::origin::{ExecutedScriptSource, SourceOriginId, SourceOriginKind};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReportBodyRole {
    Named(ProcedureBodyKind),
    Unit(ProcedureBodyKind),
    Carried(ProcedureBodyKind),
    Method(MethodKind),
    Definition(tcl_registry::definer::DefinerFamily),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReportDeclarationPurpose {
    Allocated,
    Native,
    Logical,
    Authored,
    Hosted,
}

struct ReportBodyOwner {
    id: ProcedureId,
    role: ReportBodyRole,
    declaration_purpose: Option<ReportDeclarationPurpose>,
    declaration: Span,
    site: Option<CommandAllocationSite>,
    body_offset: Option<u32>,
    source: Option<Arc<ExecutedScriptSource>>,
    namespace: Option<Box<SourceNamespaceKey>>,
    original_word: Option<NativeWord>,
    definition_parent: Option<ProcedureId>,
}

/// The prepared owner keeps the private complete production snapshot alive.
/// Coordinates select candidates only after that actual issuer is authenticated.
pub struct ReportBodyInventory {
    prepared: OriginalOptimiserPreparedUnit,
    entry: tcl_binding::command_binding::SourceAnalysisEntry,
    hosted_entry: Option<tcl_binding::command_binding::SourceAnalysisEntry>,
    root: Arc<SourceOriginId>,
    module: ProcedureModuleId,
    bodies: Vec<ReportBodyOwner>,
}

impl ReportBodyInventory {
    /// Every issued body of the prepared unit, or none when any owner is missing.
    #[must_use]
    pub fn capture(
        prepared: OriginalOptimiserPreparedUnit,
        registry: FactView<'_>,
    ) -> Option<Self> {
        if !prepared.is_whole_source_unit() || !prepared.origin().is_current_analysis_context() {
            return None;
        }
        let module = &prepared.unit().ir_module;
        let retained = trace_capture_option(
            module.facts.retained_source_bindings.as_ref(),
            "bodies.retained",
        )?;
        let bindings = trace_capture_option(
            retained.positioned_for_module(module, registry),
            "bodies.positioned",
        )?;
        let root = Arc::clone(trace_capture_option(
            bindings.source_origin(),
            "bodies.source-origin",
        )?);
        let input =
            trace_capture_option(module.source_metadata_input.as_ref(), "bodies.input")?;
        // Hosted source is a separate actual-entry domain, never inferred from
        // a dialect label and never promoted to Native execution eligibility.
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_AUTHENTICATED_REPORT").is_some() {
            eprintln!(
                "REPORT_BODY_DOMAIN hosted={} vendor_input_matches={} native_entry={}",
                input.has_hosted_source_name_context(),
                module.source_entry().vendor_source_input.as_ref() == Some(input),
                module.source_entry().native_entry.is_some()
            );
        }
        let hosted_entry = if input.has_hosted_source_name_context() {
            if module.source_entry().vendor_source_input.as_ref() != Some(input)
                || module.source_entry().native_entry.is_some()
            {
                return None;
            }
            Some(module.source_entry().clone())
        } else {
            if module.source_entry().vendor_source_input.is_some() {
                return None;
            }
            None
        };
        for (id, card) in &module.facts.original_hosted_declaration_body_units {
            let body = module.body_units.get(id)?;
            if hosted_entry.is_none() || !card.matches_procedure(module, body, registry) {
                return None;
            }
        }
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_AUTHENTICATED_REPORT").is_some() {
            eprintln!(
                "REPORT_BODY_INVENTORY named={} units={} hosted_cards={} events={} definitions={} hosted_input={}",
                module.procedures.len(),
                module.body_units.len(),
                module.facts.original_hosted_declaration_body_units.len(),
                module.irules_event_bodies.len(),
                module.facts.original_definition_scripts.len(),
                input.has_hosted_source_name_context()
            );
        }
        let mut bodies = Vec::new();
        Self::collect_body_owners(module, registry, &mut bodies)?;
        Self::validate_declaration_inventory(module, &bodies)?;
        Self::retain_event_words(module, registry, &mut bodies)?;
        // A reference into a definition scope must join this same complete
        // inventory; a foreign ID or omitted parent never becomes a free label.
        if bodies.iter().any(|body| {
            body.definition_parent.is_some_and(|parent| {
                !bodies.iter().any(|candidate| {
                    candidate.id == parent
                        && matches!(candidate.role, ReportBodyRole::Definition(_))
                })
            })
        }) {
            return None;
        }
        let module_id = module.procedure_ids.module_id();
        let entry = module.source_entry().clone();
        Some(Self {
            prepared,
            entry,
            hosted_entry,
            root,
            module: module_id,
            bodies,
        })
    }

    fn collect_body_owners(
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        bodies: &mut Vec<ReportBodyOwner>,
    ) -> Option<()> {
        for (id, body) in &module.procedures {
            Self::push(
                bodies,
                module,
                registry,
                *id,
                Self::procedure(
                    module,
                    registry,
                    *id,
                    body,
                    ReportBodyRole::Named(body.body_kind),
                )?,
            )?;
        }
        for (id, body) in module.body_lowerings() {
            let role = if module.body_units.contains_key(id) {
                ReportBodyRole::Unit(body.body_kind)
            } else {
                ReportBodyRole::Carried(body.body_kind)
            };
            Self::push(
                bodies,
                module,
                registry,
                *id,
                Self::procedure(module, registry, *id, body, role)?,
            )?;
        }
        for (id, body) in &module.methods {
            Self::push(
                bodies,
                module,
                registry,
                *id,
                ReportBodyOwner {
                    id: *id,
                    role: ReportBodyRole::Method(body.kind),
                    declaration_purpose: None,
                    declaration: body.span?,
                    site: None,
                    body_offset: None,
                    source: body.body.executed_source.clone(),
                    namespace: body.body.namespace_context.clone(),
                    original_word: None,
                    definition_parent: body.definition_scope,
                },
            )?;
        }
        for id in module.facts.original_definition_scripts.keys() {
            let body = module.original_definition_script_source(*id, registry)?;
            Self::push(
                bodies,
                module,
                registry,
                *id,
                ReportBodyOwner {
                    id: *id,
                    role: ReportBodyRole::Definition(body.family()),
                    declaration_purpose: None,
                    declaration: body.declaration_span(),
                    site: None,
                    body_offset: Some(body.content_span().start()),
                    source: None,
                    namespace: None,
                    original_word: Some(body.body_word().clone()),
                    definition_parent: None,
                },
            )?;
        }
        Some(())
    }

    fn validate_declaration_inventory(
        module: &tcl_binding::command_binding::ir::Module,
        bodies: &[ReportBodyOwner],
    ) -> Option<()> {
        for (purpose, ids) in [
            (
                ReportDeclarationPurpose::Allocated,
                module
                    .original_declaration_body_units
                    .keys()
                    .copied()
                    .collect::<Vec<_>>(),
            ),
            (
                ReportDeclarationPurpose::Native,
                module
                    .facts
                    .original_native_declaration_body_units
                    .keys()
                    .copied()
                    .collect(),
            ),
            (
                ReportDeclarationPurpose::Logical,
                module
                    .facts
                    .original_logical_declaration_body_units
                    .keys()
                    .copied()
                    .collect(),
            ),
            (
                ReportDeclarationPurpose::Authored,
                module
                    .facts
                    .original_authored_declaration_body_units
                    .keys()
                    .copied()
                    .collect(),
            ),
            (
                ReportDeclarationPurpose::Hosted,
                module
                    .facts
                    .original_hosted_declaration_body_units
                    .keys()
                    .copied()
                    .collect(),
            ),
        ] {
            if ids.iter().any(|id| {
                !bodies
                    .iter()
                    .any(|body| body.id == *id && body.declaration_purpose == Some(purpose))
            }) {
                return None;
            }
        }
        Some(())
    }

    fn retain_event_words(
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        bodies: &mut [ReportBodyOwner],
    ) -> Option<()> {
        // Every additional event card must join an actual retained body, and
        // each original event word belongs to this complete source generation.
        for (id, card) in &module.irules_event_bodies {
            let body = trace_capture_option(
                module
                    .procedures
                    .get(id)
                    .or_else(|| module.body_lowering(id)),
                "bodies.event-procedure",
            )?;
            if trace_capture_gate(
                !card.owns_procedure(body, &module.source, module.native_lexer_config(), registry),
                "bodies.event-procedure-match",
            ) {
                return None;
            }
            let row = trace_capture_option(
                bodies.iter_mut().find(|row| row.id == *id),
                "bodies.event-row",
            )?;
            if trace_capture_gate(row.original_word.is_some(), "bodies.event-duplicate-word")
            {
                return None;
            }
            row.original_word = Some(
                trace_capture_option(
                    card.event_word(&module.source, module.native_lexer_config(), registry),
                    "bodies.event-word",
                )?
                .clone(),
            );
        }
        Some(())
    }

    fn report_declaration_purposes(
        module: &tcl_binding::command_binding::ir::Module,
        id: ProcedureId,
    ) -> [(ReportDeclarationPurpose, bool); 5] {
        [
            (
                ReportDeclarationPurpose::Allocated,
                module.original_declaration_body_units.contains_key(&id),
            ),
            (
                ReportDeclarationPurpose::Native,
                module
                    .facts
                    .original_native_declaration_body_units
                    .contains_key(&id),
            ),
            (
                ReportDeclarationPurpose::Logical,
                module
                    .facts
                    .original_logical_declaration_body_units
                    .contains_key(&id),
            ),
            (
                ReportDeclarationPurpose::Authored,
                module
                    .facts
                    .original_authored_declaration_body_units
                    .contains_key(&id),
            ),
            (
                ReportDeclarationPurpose::Hosted,
                module
                    .facts
                    .original_hosted_declaration_body_units
                    .contains_key(&id),
            ),
        ]
    }

    fn procedure(
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        id: ProcedureId,
        body: &Procedure,
        role: ReportBodyRole,
    ) -> Option<ReportBodyOwner> {
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_AUTHENTICATED_REPORT").is_some() {
            let role = match role {
                ReportBodyRole::Named(_) => "named",
                ReportBodyRole::Unit(_) => "unit",
                ReportBodyRole::Carried(_) => "carried",
                ReportBodyRole::Method(_) => "method",
                ReportBodyRole::Definition(_) => "definition",
            };
            eprintln!(
                "REPORT_BODY_CANDIDATE id={id:?} role={role} kind={:?} declaration={:?} site-offset={:?} allocated={} native={} logical={} authored={} hosted={}",
                body.body_kind,
                body.span,
                body.declaration_site.as_ref().map(|site| site.offset),
                module.original_declaration_body_units.contains_key(&id),
                module
                    .facts
                    .original_native_declaration_body_units
                    .contains_key(&id),
                module
                    .facts
                    .original_logical_declaration_body_units
                    .contains_key(&id),
                module
                    .facts
                    .original_authored_declaration_body_units
                    .contains_key(&id),
                module
                    .facts
                    .original_hosted_declaration_body_units
                    .contains_key(&id)
            );
        }
        if body.body_kind == ProcedureBodyKind::Event
            && !module.irules_event_bodies.contains_key(&id)
        {
            return None;
        }
        let purposes = Self::report_declaration_purposes(module, id);
        let mut present = purposes
            .into_iter()
            .filter_map(|(purpose, present)| present.then_some(purpose));
        let declaration_purpose = if body.body_kind == ProcedureBodyKind::OriginalDeclaration {
            let purpose = present.next()?;
            if present.next().is_some()
                || !module
                    .body_units
                    .get(&id)
                    .is_some_and(|held| std::ptr::eq(held, body))
                || !Self::has_original_report_body(module, registry, id, body, purpose)
                || (module
                    .source_metadata_input
                    .as_ref()?
                    .has_hosted_source_name_context()
                    && purpose != ReportDeclarationPurpose::Hosted)
            {
                return None;
            }
            Some(purpose)
        } else {
            if present.next().is_some() {
                return None;
            }
            None
        };
        Some(ReportBodyOwner {
            id,
            role,
            declaration_purpose,
            declaration: body.span,
            site: body.declaration_site.clone(),
            body_offset: Some(body.body_offset),
            source: body.body.executed_source.clone(),
            namespace: body.body.namespace_context.clone(),
            original_word: None,
            definition_parent: None,
        })
    }

    fn has_original_report_body(
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        id: ProcedureId,
        body: &Procedure,
        purpose: ReportDeclarationPurpose,
    ) -> bool {
        module
            .original_source_procedure_bodies()
            .any(|(candidate, held)| *candidate == id && std::ptr::eq(held, body))
            || (purpose == ReportDeclarationPurpose::Allocated
                && module
                    .facts
                    .retained_source_bindings
                    .as_ref()
                    .is_some_and(|retained| {
                        retained.matches_inherited_point_report_body(module, registry, id, body)
                    }))
    }

    fn push(
        bodies: &mut Vec<ReportBodyOwner>,
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        id: ProcedureId,
        body: ReportBodyOwner,
    ) -> Option<()> {
        #[cfg(test)]
        if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_AUTHENTICATED_REPORT").is_some() {
            eprintln!(
                "REPORT_BODY_PUSH id={id:?} owns={} duplicate={} declaration_nonempty={}",
                module.procedure_ids.owns(id),
                bodies.iter().any(|held| held.id == id),
                module
                    .source
                    .bytes()
                    .get(body.declaration.as_range())
                    .is_some_and(|source| !source.is_empty())
            );
        }
        if !module.procedure_ids.owns(id)
            || bodies.iter().any(|held| held.id == id)
            || module
                .source
                .bytes()
                .get(body.declaration.as_range())
                .is_none_or(|source| {
                    source.is_empty()
                        && Self::empty_installed_body(module, registry, id, &body).is_none()
                        && Self::empty_allocated_declaration_body(module, registry, id, &body)
                            .is_none()
                })
        {
            return None;
        }
        bodies.push(body);
        Some(())
    }

    // An installed body retains its evaluated value extent. Admit an empty
    // extent only through the same current source card used by the Lowerer.
    fn empty_installed_body(
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        id: ProcedureId,
        body: &ReportBodyOwner,
    ) -> Option<()> {
        (matches!(
            body.role,
            ReportBodyRole::Unit(ProcedureBodyKind::Installed)
        ) && body.id == id
            && body.declaration_purpose.is_none()
            && body.declaration.is_empty())
        .then_some(())?;
        let positioned = module
            .facts
            .retained_source_bindings
            .as_ref()?
            .positioned_for_module(module, registry)?;
        let root = positioned.source_origin()?;
        let allocation = module.installed_procedure_body_units.get(&id)?;
        let held = module.body_units.get(&id)?;
        let source = body.source.as_ref()?;
        let namespace = body.namespace.as_deref()?;
        (module.procedure_ids.owns(id)
            && held.body_kind == ProcedureBodyKind::Installed
            && held.span == body.declaration
            && held.declaration_site == body.site
            && Some(held.body_offset) == body.body_offset
            && held.body_offset == body.declaration.start()
            && held
                .body
                .executed_source
                .as_ref()
                .is_some_and(|actual| Arc::ptr_eq(actual, source))
            && held.body.namespace_context.as_deref() == Some(namespace)
            && body.site.as_ref() == Some(&allocation.site)
            && (allocation
                .matches_source_declaration_image(&module.source, allocation.site.offset)
                || module
                    .facts
                    .retained_source_bindings
                    .as_ref()
                    .is_some_and(|retained| {
                        retained
                            .inherited_empty_installed_report_custody(module, registry, id, held)
                            .is_some()
                    }))
            && Arc::ptr_eq(&allocation.site.source, root)
            && Arc::ptr_eq(&source.origin, root)
            && source.text.bytes().is_empty()
            && matches!(
                &source.mapping,
                tcl_names::origin::ExecutedScriptMapping::Contiguous { base }
                    if *base == body.declaration.start()
            ))
        .then_some(())?;
        positioned
            .installed_procedure_body_units()
            .into_iter()
            .any(|card| {
                card.allocation == *allocation
                    && card.source == **source
                    && Arc::ptr_eq(&card.source.origin, root)
                    && card.namespace_key == *namespace
            })
            .then_some(())
    }

    // An empty allocated declaration keeps its original source and namespace
    // through the complete current declaration card.
    fn empty_allocated_declaration_body(
        module: &tcl_binding::command_binding::ir::Module,
        registry: FactView<'_>,
        id: ProcedureId,
        body: &ReportBodyOwner,
    ) -> Option<()> {
        (matches!(
            body.role,
            ReportBodyRole::Unit(ProcedureBodyKind::OriginalDeclaration)
        ) && body.id == id
            && body.declaration_purpose == Some(ReportDeclarationPurpose::Allocated)
            && body.declaration.is_empty())
        .then_some(())?;
        let positioned = module
            .facts
            .retained_source_bindings
            .as_ref()?
            .positioned_for_module(module, registry)?;
        let root = positioned.source_origin()?;
        let allocation = module.original_declaration_body_units.get(&id)?;
        let held = module.body_units.get(&id)?;
        let source = body.source.as_ref()?;
        let namespace = body.namespace.as_deref()?;
        (module.procedure_ids.owns(id)
            && held.body_kind == ProcedureBodyKind::OriginalDeclaration
            && held.span == body.declaration
            && held.declaration_site == body.site
            && Some(held.body_offset) == body.body_offset
            && held.body_offset == body.declaration.start()
            && held
                .body
                .executed_source
                .as_ref()
                .is_some_and(|actual| Arc::ptr_eq(actual, source))
            && held.body.namespace_context.as_deref() == Some(namespace)
            && body.site.as_ref() == Some(&allocation.site)
            && (allocation
                .matches_source_declaration_image(&module.source, allocation.site.offset)
                || module
                    .facts
                    .retained_source_bindings
                    .as_ref()
                    .is_some_and(|retained| {
                        retained.matches_inherited_point_report_body(module, registry, id, held)
                    }))
            && Arc::ptr_eq(&allocation.site.source, root)
            && Arc::ptr_eq(&source.origin, root)
            && source.text.bytes().is_empty()
            && matches!(
                &source.mapping,
                tcl_names::origin::ExecutedScriptMapping::Contiguous { base }
                    if *base == body.declaration.start()
            ))
        .then_some(())?;
        positioned
            .original_declaration_body_units()
            .into_iter()
            .any(|card| {
                card.allocation == *allocation
                    && card.source == **source
                    && Arc::ptr_eq(&card.source.origin, root)
                    && card.namespace_key == *namespace
            })
            .then_some(())
    }

    /// Whether `origin` is the request this inventory was captured under.
    #[must_use]
    pub fn same_request(
        &self,
        origin: &crate::compilation_unit::OriginalOptimiserSourceOrigin,
    ) -> bool {
        self.prepared.origin().same_request_allocation(origin)
            && self.prepared.origin().is_current_analysis_context()
            && self.entry == self.prepared.unit().ir_module.facts.source_entry
    }
}

/// A total bijection between actual issued bodies, never a replacement ID or
/// runtime equality. Every role at a shared declaration remains represented.
pub struct ReportBodyCorrespondence<'a> {
    left: &'a ReportBodyInventory,
    right: &'a ReportBodyInventory,
    pairs: Vec<(ProcedureId, ProcedureId)>,
}

impl<'a> ReportBodyCorrespondence<'a> {
    /// The complete bijection between two inventories, or none.
    #[must_use]
    pub fn capture(
        left: &'a ReportBodyInventory,
        right: &'a ReportBodyInventory,
    ) -> Option<Self> {
        if left.bodies.len() != right.bodies.len()
            || left.root.kind() != right.root.kind()
            || left.entry != right.entry
            || left.hosted_entry != right.hosted_entry
        {
            return None;
        }
        let mut pairs = Vec::new();
        for body in &left.bodies {
            let mut matching = right
                .bodies
                .iter()
                .filter(|candidate| Self::same_source(left, body, right, candidate));
            let matched = matching.next()?;
            if matching.next().is_some() || pairs.iter().any(|(_, held)| *held == matched.id) {
                return None;
            }
            pairs.push((body.id, matched.id));
        }
        if pairs.len() != left.bodies.len() || pairs.len() != right.bodies.len() {
            return None;
        }
        for (a, b) in &pairs {
            let a = left.bodies.iter().find(|body| body.id == *a)?;
            let b = right.bodies.iter().find(|body| body.id == *b)?;
            match (a.definition_parent, b.definition_parent) {
                (None, None) => {}
                (Some(a), Some(b)) if pairs.contains(&(a, b)) => {}
                _ => return None,
            }
        }
        Some(Self { left, right, pairs })
    }

    fn same_source(
        left: &ReportBodyInventory,
        a: &ReportBodyOwner,
        right: &ReportBodyInventory,
        b: &ReportBodyOwner,
    ) -> bool {
        if a.role != b.role
            || a.declaration_purpose != b.declaration_purpose
            || a.declaration != b.declaration
            || a.body_offset != b.body_offset
            || a.namespace != b.namespace
            || a.original_word != b.original_word
        {
            return false;
        }
        match (&a.site, &b.site) {
            (None, None) => {}
            (Some(a), Some(b))
                if a.offset == b.offset
                    && Self::origins(&a.source, &left.root, &b.source, &right.root) => {}
            _ => return false,
        }
        match (&a.source, &b.source) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.text == b.text
                    && a.mapping == b.mapping
                    && Self::origins(&a.origin, &left.root, &b.origin, &right.root)
            }
            _ => false,
        }
    }

    fn origins(
        mut a: &Arc<SourceOriginId>,
        left: &Arc<SourceOriginId>,
        mut b: &Arc<SourceOriginId>,
        right: &Arc<SourceOriginId>,
    ) -> bool {
        loop {
            match (Arc::ptr_eq(a, left), Arc::ptr_eq(b, right)) {
                (true, true) => return true,
                (true, false) | (false, true) => return false,
                (false, false) => {}
            }
            match (a.kind(), b.kind()) {
                (
                    SourceOriginKind::Derived {
                        parent: x,
                        arguments: xa,
                        source: xs,
                        kind: xk,
                    },
                    SourceOriginKind::Derived {
                        parent: y,
                        arguments: ya,
                        source: ys,
                        kind: yk,
                    },
                ) if x.offset == y.offset && xa == ya && xs == ys && xk == yk => {
                    a = &x.source;
                    b = &y.source;
                }
                (
                    SourceOriginKind::ConditionalField {
                        parent: x,
                        argument: xa,
                        field: xf,
                        source: xs,
                    },
                    SourceOriginKind::ConditionalField {
                        parent: y,
                        argument: ya,
                        field: yf,
                        source: ys,
                    },
                ) if x.offset == y.offset && xa == ya && xf == yf && xs == ys => {
                    a = &x.source;
                    b = &y.source;
                }
                _ => return false,
            }
        }
    }

    /// Whether the definition body `id` is issued on the chosen side.
    #[must_use]
    pub fn contains_definition(&self, id: ProcedureId, left: bool) -> bool {
        let inventory = if left { self.left } else { self.right };
        inventory
            .bodies
            .iter()
            .any(|body| body.id == id && matches!(body.role, ReportBodyRole::Definition(_)))
    }
    /// Whether the body `id` is issued on the chosen side.
    #[must_use]
    pub fn contains_body(&self, id: ProcedureId, left: bool) -> bool {
        let inventory = if left { self.left } else { self.right };
        inventory.bodies.iter().any(|body| body.id == id)
    }
    /// Whether the module `id` is issued on the chosen side.
    #[must_use]
    pub fn contains_module(&self, id: ProcedureModuleId, left: bool) -> bool {
        (if left { self.left } else { self.right }).module == id
    }
    /// Whether `left` and `right` are a corresponding body pair.
    #[must_use]
    pub fn bodies(&self, left: ProcedureId, right: ProcedureId) -> bool {
        self.pairs.contains(&(left, right))
    }
    /// Whether `left` and `right` are the corresponding modules.
    #[must_use]
    pub fn modules(&self, left: ProcedureModuleId, right: ProcedureModuleId) -> bool {
        self.left.module == left && self.right.module == right
    }
}

// Preserve each original Option exactly once; diagnostic output is test-only.
fn trace_capture_option<T>(value: Option<T>, stage: &str) -> Option<T> {
    #[cfg(test)]
    if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_AUTHENTICATED_REPORT").is_some() {
        eprintln!("REPORT_CAPTURE stage={stage} available={}", value.is_some());
    }
    #[cfg(not(test))]
    let _ = stage;
    value
}

fn trace_capture_gate(value: bool, stage: &str) -> bool {
    #[cfg(test)]
    if tcl_dialect::trace_env::var_os("TCL_LSP_TRACE_AUTHENTICATED_REPORT").is_some() {
        eprintln!("REPORT_CAPTURE stage={stage} refuses={value}");
    }
    #[cfg(not(test))]
    let _ = stage;
    value
}
