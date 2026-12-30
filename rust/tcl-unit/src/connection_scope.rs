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

//! Cross-event variable scope analysis for iRules connection
//! lifecycles.
//!
//! iRules ``when`` event handlers share a connection-scoped Tcl
//! stack — variables set in one event persist until the
//! connection closes or the variable is explicitly ``unset``.
//! This module computes which local variables flow across
//! ``when`` event boundaries so that per-procedure diagnostics
//! (dead stores, read-before-set, unused variables) can be
//! suppressed when the variable is actually live across events.
//!
//! Used by:
//!
//! - `analyser/diagnostics.rs::emit_racy_static_diagnostics`
//!   (IRULE4005 — ``static::`` cross-event flow from a
//!   non-RULE_INIT event).
//! - The CFG/SSA RBS / unused-var emitters (cross-event
//!   suppression).  The analyser threads
//!   source labels selected from per-handler typed cross-event keys through
//!   `emit_cfg_ssa_diagnostics_for_function` so a
//!   ``set::ip [IP::client_addr]`` in `CLIENT_ACCEPTED` that's
//!   read in `HTTP_REQUEST` is not falsely flagged as unused.

use std::collections::{HashMap, HashSet};
use tcl_registry::facts::FactView;

use tcl_registry::Traits;
use tcl_registry::events::{EventLifecycleRelation, EventRegistry, EventVariableFrame};

use crate::compilation_unit::FunctionUnit;
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::native::InvocationMetadataSelection;
use tcl_binding::var_resolve::event_resolve_context;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_names::variable::{VariableCellKey, VariableCellSet, VariableCellTable};

/// A resolved cross-event cell; namespace cells and flow locals never alias.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EventCell {
    /// A Tcl namespace cell in the executing interpreter/worker.
    Namespace(VariableCellKey),
    /// A variable in the current connection frame.
    Connection(tcl_core_types::NameBytes),
    /// A supplied execution context retained separately from naming geometry.
    Executed {
        /// Exact underlying namespace or connection root.
        cell: Box<EventCell>,
        /// Independently supplied interpreter identity.
        interpreter: Option<String>,
        /// Worker, reload epoch and connection selected by execution.
        execution: Option<tcl_registry::f5::WorkerExecution>,
        /// Host storage policy of this resolved cell.
        storage_domain: Option<tcl_registry::f5::VariableStorageDomain>,
    },
}

impl EventCell {
    /// Whether the independently retained root is a connection-frame cell.
    /// This classification establishes no event ordering or current value.
    #[must_use]
    pub fn is_connection(&self) -> bool {
        match self {
            Self::Connection(_) => true,
            Self::Namespace(_) => false,
            Self::Executed { cell, .. } => cell.is_connection(),
        }
    }
}

/// Variable summary for a single ``when`` event handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventVarSummary {
    /// Event name (e.g. ``"CLIENT_ACCEPTED"``).
    pub event: String,
    /// Variable names defined (set) on at least one path
    /// through the event.
    pub defs: HashSet<String>,
    /// Variable names used at SSA version 0 (read before any
    /// local def).  These are candidate cross-event imports.
    pub uses_before_def: HashSet<String>,
    /// Variable names explicitly ``unset`` in this event.
    pub unsets: HashSet<String>,
    /// Resolved cells possibly defined, with their scalar SSA keys.
    pub cell_defs: HashMap<EventCell, VariableCellSet>,
    /// Resolved observable reads, including entry imports and namespace reads.
    pub cell_reads: HashMap<EventCell, VariableCellSet>,
    /// Cells defined on every normal exit path, after destructive writes.
    pub must_defs: HashSet<EventCell>,
    /// Worker-static storage selected by the actual binding policy.
    worker_static_cells: HashSet<EventCell>,
    /// Written labels captured at the operation selecting each exact key.
    source_labels: VariableCellTable<HashSet<String>>,
    /// The keys it stores ahead of every read, so that no read takes what an
    /// earlier run of the event left.
    stored_first: VariableCellSet,
}

/// Cross-event variable scope analysis result.
///
/// Built once from
/// the source-owned event bodies in `CompilationUnit::procedures`
/// and cached on `CompilationUnit::connection_scope`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionScope {
    /// Reporting union for every handler with this retained event metadata.
    pub summaries: HashMap<String, EventVarSummary>,
    /// Actual body summaries retained separately; priority order is not a union.
    pub handlers: HashMap<tcl_binding::command_binding::ir::ProcedureId, EventVarSummary>,
    /// Reporting labels for variables defined here and read in another event.
    /// Consumers obtain protection labels through `handler_source_names`;
    /// this presentation set does not identify storage.
    pub cross_event_defs: HashSet<String>,
    /// Reporting labels for variables read here and defined in another event.
    /// This presentation set does not identify storage.
    pub cross_event_imports: HashSet<String>,
    /// ``static::`` vars defined in a non-RULE_INIT event and
    /// used cross-event — feeds the **IRULE4005** racy-static
    /// emitter.
    pub racy_static_defs: HashSet<String>,
    /// Exact worker namespace roots read across event boundaries.
    pub racy_static_cells: HashSet<EventCell>,
    cross_event_def_keys: HashMap<tcl_binding::command_binding::ir::ProcedureId, VariableCellSet>,
    cross_event_import_keys:
        HashMap<tcl_binding::command_binding::ir::ProcedureId, VariableCellSet>,
    cross_event_cells: HashMap<tcl_binding::command_binding::ir::ProcedureId, HashSet<EventCell>>,
    /// Per-handler connection cells whose readers can precede their writers.
    pub scope_concerns:
        HashMap<tcl_binding::command_binding::ir::ProcedureId, HashMap<EventCell, HashSet<String>>>,
}

impl ConnectionScope {
    /// Project written labels only after matching this handler's exact keys.
    /// These labels protect source-walking passes; they never select cells.
    #[must_use]
    pub fn handler_source_names(
        &self,
        handler: &tcl_binding::command_binding::ir::ProcedureId,
        imports_only: bool,
    ) -> HashSet<String> {
        let Some(summary) = self.handlers.get(handler) else {
            return HashSet::new();
        };
        let mut names = HashSet::new();
        let keys = self
            .cross_event_import_keys
            .get(handler)
            .into_iter()
            .flatten();
        for key in keys {
            if let Some(labels) = summary.source_labels.get(key) {
                names.extend(labels.iter().cloned());
            }
        }
        if !imports_only {
            for key in self.cross_event_def_keys.get(handler).into_iter().flatten() {
                if let Some(labels) = summary.source_labels.get(key) {
                    names.extend(labels.iter().cloned());
                }
            }
        }
        names
    }

    /// Whether this resolved operation touches a proved cross-event root.
    #[must_use]
    pub fn observes_cross_event_place(
        &self,
        handler: &tcl_binding::command_binding::ir::ProcedureId,
        place: &tcl_names::place::Place,
    ) -> bool {
        cell_from_place(place).is_some_and(|cell| {
            self.cross_event_cells
                .get(handler)
                .is_some_and(|cells| cells.contains(&cell))
        })
    }

    /// Conservative source-only protection union, after per-handler key matching.
    #[must_use]
    pub fn source_names(&self) -> HashSet<String> {
        self.handlers
            .keys()
            .flat_map(|handler| self.handler_source_names(handler, false))
            .collect()
    }
}

/// Build cross-event facts through this actual compilation unit's retained bodies.
#[must_use]
pub fn build_connection_scope(unit: &crate::compilation_unit::CompilationUnit) -> ConnectionScope {
    let registry = unit.ir_module.resolved_registry();
    build_connection_scope_for_module(&unit.procedures, registry, &unit.ir_module)
}

/// Resolve source-owned handlers under the same Module and Registry generation.
/// This source projection issues no executing event, frame or worker receipt.
#[must_use]
pub fn build_connection_scope_with_registry<S: std::hash::BuildHasher>(
    when_procedures: &HashMap<tcl_binding::command_binding::ir::ProcedureId, FunctionUnit, S>,
    commands: FactView<'_>,
    module: &tcl_binding::command_binding::ir::Module,
) -> ConnectionScope {
    build_connection_scope_in(when_procedures, commands, module)
}

pub(crate) fn build_connection_scope_for_module<S: std::hash::BuildHasher>(
    when_procedures: &HashMap<tcl_binding::command_binding::ir::ProcedureId, FunctionUnit, S>,
    commands: FactView<'_>,
    module: &tcl_binding::command_binding::ir::Module,
) -> ConnectionScope {
    build_connection_scope_with_registry(when_procedures, commands, module)
}

fn build_connection_scope_in<S: std::hash::BuildHasher>(
    when_procedures: &HashMap<tcl_binding::command_binding::ir::ProcedureId, FunctionUnit, S>,
    commands: FactView<'_>,
    module: &tcl_binding::command_binding::ir::Module,
) -> ConnectionScope {
    let events = EventRegistry::build();
    let mut summaries: HashMap<String, EventVarSummary> = HashMap::new();
    let mut handlers = HashMap::new();
    for (id, fu) in when_procedures {
        let Some(body) = &fu.irules_event_body else {
            continue;
        };
        if !module.procedure_ids.owns(*id)
            || fu.body_id != Some(*id)
            || function_metadata(fu, commands, Some(module)).is_none()
        {
            continue;
        }
        let Some(procedure) = module.procedures.get(id) else {
            continue;
        };
        let Some(original) =
            crate::source_graph::event_body_for_procedure(module, id, procedure, commands)
        else {
            continue;
        };
        if !std::ptr::eq(original, body.as_ref()) {
            continue;
        }
        let event = body.event();
        let summary = extract_event_summary(event, fu, commands, Some(module));
        handlers.insert(*id, summary.clone());
        if let Some(previous) = summaries.get_mut(event) {
            previous.defs.extend(summary.defs);
            previous.uses_before_def.extend(summary.uses_before_def);
            previous.unsets.extend(summary.unsets);
            previous
                .worker_static_cells
                .extend(summary.worker_static_cells);
            for (key, labels) in summary.source_labels {
                previous
                    .source_labels
                    .entry(key)
                    .or_default()
                    .extend(labels);
            }
            merge_cell_names(&mut previous.cell_defs, summary.cell_defs);
            merge_cell_names(&mut previous.cell_reads, summary.cell_reads);
            // An event-name union does not prove which handlers execute or
            // their order. Definite facts remain on the individual handlers.
            previous.must_defs.clear();
        } else {
            summaries.insert(event.to_owned(), summary);
        }
    }
    let cross_defs = HashSet::new();
    let cross_imports = HashSet::new();
    let racy_statics = HashSet::new();
    let racy_static_cells = HashSet::new();
    let cross_event_def_keys: HashMap<
        tcl_binding::command_binding::ir::ProcedureId,
        VariableCellSet,
    > = HashMap::new();
    let cross_event_import_keys: HashMap<
        tcl_binding::command_binding::ir::ProcedureId,
        VariableCellSet,
    > = HashMap::new();
    let cross_event_cells: HashMap<
        tcl_binding::command_binding::ir::ProcedureId,
        HashSet<EventCell>,
    > = HashMap::new();
    let scope_concerns: HashMap<
        tcl_binding::command_binding::ir::ProcedureId,
        HashMap<EventCell, HashSet<String>>,
    > = HashMap::new();
    let mut scope = ConnectionScope {
        summaries,
        handlers,
        cross_event_defs: cross_defs,
        cross_event_imports: cross_imports,
        racy_static_defs: racy_statics,
        racy_static_cells,
        cross_event_def_keys,
        cross_event_import_keys,
        cross_event_cells,
        scope_concerns,
    };
    // Handlers of one event run by priority, then in the order they are written.
    let turns = scope
        .handlers
        .keys()
        .filter_map(|id| {
            let procedure = module.procedures.get(id)?;
            Some((*id, (procedure.base_priority, procedure.span.start())))
        })
        .collect();
    collect_handler_relations(&events, &turns, &mut scope);
    scope
}

/// When each handler runs among those of its event.
type Turns = HashMap<tcl_binding::command_binding::ir::ProcedureId, (u32, u32)>;

/// Whether the writing handler runs before the reading one, where the reader may
/// see what it stored: `false` where only the next request of the connection
/// does. `is_ahead` orders two handlers of one event.
fn runs_first_or_again(
    events: &EventRegistry,
    writer: &str,
    reader: &str,
    is_ahead: bool,
) -> Option<bool> {
    let relation = events.lifecycle_relation(writer, reader);
    let runs_first = match relation {
        EventLifecycleRelation::InitialisationBeforeTraffic
        | EventLifecycleRelation::MayPrecede => true,
        EventLifecycleRelation::SameEvent => is_ahead,
        EventLifecycleRelation::ReaderPrecedesWriter | EventLifecycleRelation::Unknown => false,
    };
    let read_again = relation != EventLifecycleRelation::Unknown
        && events.variable_frame(reader) == EventVariableFrame::Connection
        && events.may_run_again(reader);
    (runs_first || read_again).then_some(runs_first)
}

fn collect_handler_relations(events: &EventRegistry, turns: &Turns, scope: &mut ConnectionScope) {
    let ConnectionScope {
        handlers,
        cross_event_defs: cross_defs,
        cross_event_imports: cross_imports,
        racy_static_defs: racy_statics,
        racy_static_cells,
        cross_event_def_keys,
        cross_event_import_keys,
        cross_event_cells,
        scope_concerns,
        ..
    } = scope;
    for (writer_name, writer) in handlers.iter() {
        for (reader_name, reader) in handlers.iter() {
            let same_event = writer.event == reader.event;
            if !same_event {
                for cell in writer.cell_defs.keys().filter(|cell| cell.is_connection()) {
                    if reader.cell_reads.contains_key(cell)
                        && let Some(note) = events.variable_scope_note(&writer.event, &reader.event)
                    {
                        scope_concerns
                            .entry(*writer_name)
                            .or_default()
                            .entry(cell.clone())
                            .or_default()
                            .insert(note);
                    }
                }
            }
            let is_ahead = turns.get(writer_name) < turns.get(reader_name);
            let Some(runs_first) =
                runs_first_or_again(events, &writer.event, &reader.event, is_ahead)
            else {
                continue;
            };
            for (cell, names) in &writer.cell_defs {
                let Some(read_names) = reader.cell_reads.get(cell) else {
                    continue;
                };
                if !runs_first
                    && read_names
                        .iter()
                        .all(|key| reader.stored_first.contains(key))
                {
                    continue;
                }
                cross_event_def_keys
                    .entry(*writer_name)
                    .or_default()
                    .extend(names.iter().cloned());
                if runs_first {
                    cross_event_import_keys
                        .entry(*reader_name)
                        .or_default()
                        .extend(read_names.iter().cloned());
                }
                cross_event_cells
                    .entry(*writer_name)
                    .or_default()
                    .insert(cell.clone());
                cross_event_cells
                    .entry(*reader_name)
                    .or_default()
                    .insert(cell.clone());
                if same_event || !runs_first {
                    continue;
                }
                for key in names {
                    if let Some(labels) = writer.source_labels.get(key) {
                        cross_defs.extend(labels.iter().cloned());
                    }
                }
                for key in read_names {
                    if let Some(labels) = reader.source_labels.get(key) {
                        cross_imports.extend(labels.iter().cloned());
                    }
                }
                if events.variable_frame(&writer.event)
                    != EventVariableFrame::InitialisationNamespace
                    && writer.worker_static_cells.contains(cell)
                {
                    for key in names {
                        if let Some(labels) = writer.source_labels.get(key) {
                            racy_statics.extend(labels.iter().cloned());
                        }
                    }
                    racy_static_cells.insert(cell.clone());
                }
            }
        }
    }
}

fn merge_cell_names(
    destination: &mut HashMap<EventCell, VariableCellSet>,
    source: HashMap<EventCell, VariableCellSet>,
) {
    for (cell, names) in source {
        destination.entry(cell).or_default().extend(names);
    }
}

fn function_metadata<'a>(
    function: &'a FunctionUnit,
    commands: FactView<'_>,
    module: Option<&tcl_binding::command_binding::ir::Module>,
) -> Option<InvocationMetadataSelection<'a>> {
    if let Some(module) = module {
        module
            .facts
            .retained_source_bindings
            .as_deref()?
            .matches_module(module, commands)
            .then_some(())?;
        return function
            .invocation_metadata_context_for_module(commands, module)
            .map(InvocationMetadataSelection::Retained);
    }
    if function.source_metadata_input().is_some() {
        return function
            .invocation_metadata_context(commands)
            .map(InvocationMetadataSelection::Retained);
    }
    function
        .cfg
        .facts
        .metadata_context
        .is_standalone()
        .then_some(())?;
    function
        .cfg
        .facts
        .metadata_context
        .metadata_context(commands)
}

fn point_metadata<'a>(
    function: &FunctionUnit,
    tokens: &'a tcl_binding::command_binding::ir::CommandTokens,
    commands: FactView<'_>,
    module: Option<&tcl_binding::command_binding::ir::Module>,
) -> Option<InvocationMetadataSelection<'a>> {
    if let Some(module) = module {
        function.invocation_metadata_context_for_module(commands, module)?;
        return tokens
            .source_binding()?
            .original_invocation_metadata_for_module(tokens, module, commands)
            .map(InvocationMetadataSelection::Retained);
    }
    tokens
        .source_binding()?
        .original_invocation_metadata_for_function(tokens, function, commands)
}

/// Selected destruction at an authentic original operation. Unknown source,
/// availability or member selection establishes neither destruction nor a
/// preservation fact; independent physical cell proofs remain required.
#[must_use]
pub fn statement_destroys(
    function: &FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    commands: FactView<'_>,
    module: Option<&tcl_binding::command_binding::ir::Module>,
) -> Option<bool> {
    function_metadata(function, commands, module)?;
    let statement = function.cfg.blocks.get(&block)?.statements.get(index)?;
    if !matches!(
        statement,
        Statement::Call { .. } | Statement::Barrier { .. }
    ) {
        return Some(false);
    }
    let tokens = function.cfg.source_tokens_at(block, index)?;
    let context = point_metadata(function, tokens, commands, module)?.context();
    let invocation =
        tcl_binding::registry_invocation::resolved_tokens_invocation_with_metadata_context(
            commands, context, tokens,
        )
        .or_else(|| {
            let context = context?;
            tcl_binding::native::original_logical_operation_invocation_with_metadata_context(
            commands, context, tokens,
        )
        .or_else(|| {
            tcl_binding::registry_invocation::original_structured_invocation_with_metadata_context(
                commands, context, tokens,
            )
        })
        })?;
    if !matches!(
        invocation.facts.subcommand,
        tcl_registry::OwnedSubcommandResolution::NotApplicable
            | tcl_registry::OwnedSubcommandResolution::Exact { .. }
            | tcl_registry::OwnedSubcommandResolution::UniquePrefix { .. }
    ) {
        return None;
    }
    let destroys = invocation.facts.traits.contains(Traits::DESTROYS_VARIABLE);
    let Some(context) = context else {
        return Some(destroys);
    };
    let realm = tokens.source_binding()?.invocation_realm()?;
    invocation.with_metadata_schema(commands, context, realm, |schema| {
        Some(
            destroys
                || schema
                    .authored_source_descriptors()
                    .subcommand
                    .is_some_and(|subcommand| subcommand.destructive),
        )
    })
}

/// A selected original call may clear coverage even when its destructive
/// variable operand is unknown. Missing point metadata remains a clobber;
/// structural statements retain their independent typed boundary effects.
fn statement_clobbers(
    function: &FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    commands: FactView<'_>,
    module: Option<&tcl_binding::command_binding::ir::Module>,
) -> bool {
    let Some(mut context) = function_metadata(function, commands, module) else {
        return true;
    };
    let Some(statement) = function
        .cfg
        .blocks
        .get(&block)
        .and_then(|block| block.statements.get(index))
    else {
        return true;
    };
    if statement.is_executable_invocation() {
        if let Some(tokens) = function.cfg.source_tokens_at(block, index) {
            let Some(original) = point_metadata(function, tokens, commands, module) else {
                return true;
            };
            context = original;
        } else if matches!(
            statement,
            Statement::Call { .. }
                | Statement::Barrier { .. }
                | Statement::NativeCall { .. }
                | Statement::UpFrame { .. }
        ) {
            return true;
        }
    }
    tcl_binding::place_bridge::is_clobber_with_metadata_context(
        statement,
        commands,
        context.context(),
    )
}

/// The event cell a static place names: a namespace cell or a connection-local one.
#[must_use]
pub fn cell_from_place(place: &tcl_names::place::Place) -> Option<EventCell> {
    if place.dynamic {
        return None;
    }
    let root = if place.is_global() {
        EventCell::Namespace(tcl_binding::var_resolve::cell_key(place))
    } else if place.ns == tcl_names::place::LOCAL_NS {
        // A resolved native root never re-enters through its reporting label.
        // Places without cell identity belong to the explicit authored model.
        EventCell::Connection(place.cell.as_ref().map_or_else(
            || tcl_core_types::NameBytes::from(place.name.as_bytes()),
            |cell| cell.name.clone(),
        ))
    } else {
        return None;
    };
    match &place.cell {
        Some(cell) if cell.execution.is_some() || cell.interpreter.is_some() => {
            Some(EventCell::Executed {
                cell: Box::new(root),
                interpreter: cell.interpreter.clone(),
                execution: cell.execution,
                storage_domain: cell.storage_domain,
            })
        }
        _ => Some(root),
    }
}

/// Source labels are selected through exact operation symbols. Authored
/// qualified labels remain useful reporting aliases; native debug encodings
/// never enter either presentation or source-walking protection sets.
fn labels_at(
    fu: &FunctionUnit,
    block: tcl_binding::command_binding::cfg::BlockId,
    index: usize,
    key: &VariableCellKey,
    place: &tcl_names::place::Place,
) -> HashSet<String> {
    let mut labels: HashSet<String> = fu
        .ssa
        .source_symbols_at(block, index)
        .into_iter()
        .flat_map(|symbols| symbols.iter())
        .filter(|(_, symbol)| fu.ssa.cell_key(**symbol) == Some(key))
        .map(|(name, _)| name.clone())
        .collect();
    if place.ns == tcl_names::place::LOCAL_NS {
        labels.insert(place.name.clone());
    }
    match key.root() {
        VariableCellKey::Authored(name) => {
            labels.insert(name.clone());
        }
        VariableCellKey::Namespace {
            identity: tcl_names::namespace::SourceNamespaceKey::Authored(_),
            ..
        } => {
            labels.insert(tcl_syntax::naming::qualify(&place.ns, &place.name));
        }
        _ => {}
    }
    labels
}

fn extract_event_summary(
    event: &str,
    fu: &FunctionUnit,
    commands: FactView<'_>,
    module: Option<&tcl_binding::command_binding::ir::Module>,
) -> EventVarSummary {
    let entry = event_resolve_context(event);
    let fallback_contexts;
    let contexts = if let Some(contexts) = &fu.ssa.point_contexts {
        contexts
    } else {
        fallback_contexts = tcl_binding::variable_bindings::build_point_resolve_contexts_with_entry(
            &fu.cfg, entry, commands,
        );
        &fallback_contexts
    };
    let mut cell_defs: HashMap<EventCell, VariableCellSet> = HashMap::new();
    let mut cell_reads: HashMap<EventCell, VariableCellSet> = HashMap::new();
    let mut worker_static_cells = HashSet::new();
    let mut source_labels: VariableCellTable<HashSet<String>> = VariableCellTable::default();
    let mut defs: HashSet<String> = HashSet::new();
    let mut uses_v0: HashSet<String> = HashSet::new();
    let mut unsets: HashSet<String> = HashSet::new();

    for (block_id, block) in &fu.ssa.blocks {
        for (statement_index, stmt) in block.statements.iter().enumerate() {
            let context = contexts.before_statement(*block_id, statement_index);
            let Some(is_unset) =
                statement_destroys(fu, *block_id, statement_index, commands, module)
            else {
                continue;
            };
            let places = if is_unset {
                tcl_binding::place_bridge::statement_mutation_places_with_continuation(
                    &stmt.statement,
                    context,
                    contexts.after_statement(*block_id, statement_index),
                    commands,
                )
            } else {
                tcl_binding::place_bridge::def_places_with_continuation(
                    &stmt.statement,
                    context,
                    contexts.after_statement(*block_id, statement_index),
                    commands,
                )
            };
            for place in places {
                let Some(cell) = cell_from_place(&place) else {
                    continue;
                };
                let Some(key) = tcl_binding::var_resolve::canonical_binding_value_key(&place)
                else {
                    continue;
                };
                if is_unset {
                    let labels = labels_at(fu, *block_id, statement_index, &key, &place);
                    unsets.extend(labels);
                } else {
                    if place.cell.as_ref().is_some_and(|cell| {
                        cell.storage_domain
                            == Some(tcl_registry::f5::VariableStorageDomain::WorkerNamespace)
                    }) {
                        worker_static_cells.insert(cell.clone());
                    }
                    let labels = labels_at(fu, *block_id, statement_index, &key, &place);
                    defs.extend(labels.iter().cloned());
                    source_labels.entry(key.clone()).or_default().extend(labels);
                    cell_defs.entry(cell).or_default().insert(key);
                }
            }
        }
    }

    collect_event_reads(
        fu,
        contexts,
        commands,
        &mut uses_v0,
        &mut source_labels,
        &mut cell_reads,
    );
    let must_defs = definite_exit_cells(fu, commands, contexts, module);
    let stored_first = cell_reads
        .values()
        .flatten()
        .filter(|key| {
            fu.ssa
                .cell_symbol(key)
                .is_some_and(|read| stores_first(fu, read))
        })
        .cloned()
        .collect();
    EventVarSummary {
        event: event.to_string(),
        defs,
        uses_before_def: uses_v0,
        unsets,
        cell_defs,
        cell_reads,
        must_defs,
        worker_static_cells,
        source_labels,
        stored_first,
    }
}

/// Whether no read of `symbol` takes the value it has on entry.
fn stores_first(fu: &FunctionUnit, symbol: tcl_lowering::ssa::Symbol) -> bool {
    let mut from_entry = HashSet::from([0]);
    let phis = || fu.ssa.blocks.values().flat_map(|block| &block.phis);
    while phis()
        .filter(|phi| phi.name == symbol && !from_entry.contains(&phi.version))
        .find(|phi| {
            phi.incoming
                .values()
                .any(|&version| from_entry.contains(&fu.ssa.binding_version(symbol, version)))
        })
        .is_some_and(|phi| from_entry.insert(phi.version))
    {}
    !fu.def_use.chains.values().any(|chain| {
        fu.def_use.symbol(&fu.ssa, chain.key.0) == Some(symbol)
            && from_entry.contains(&fu.ssa.binding_version(symbol, chain.key.1))
            && chain
                .uses
                .iter()
                .any(|usage| usage.kind != tcl_lowering::def_use::UseKind::PhiIncoming)
    })
}

fn collect_event_reads(
    fu: &FunctionUnit,
    contexts: &tcl_binding::variable_bindings::PointResolveContexts,
    commands: FactView<'_>,
    uses_v0: &mut HashSet<String>,
    source_labels: &mut VariableCellTable<HashSet<String>>,
    cell_reads: &mut HashMap<EventCell, VariableCellSet>,
) {
    // The common place reader includes registry VarRead roles, nested
    // substitutions and conditions. Literal text never manufactures a read.
    for (block_id, block) in &fu.cfg.blocks {
        for (index, statement) in block.statements.iter().enumerate() {
            for place in tcl_binding::place_bridge::read_places_at(
                statement, *block_id, index, contexts, commands,
            ) {
                let Some(cell) = cell_from_place(&place) else {
                    continue;
                };
                let Some(key) = tcl_binding::var_resolve::canonical_binding_value_key(&place)
                else {
                    continue;
                };
                let labels = labels_at(fu, *block_id, index, &key, &place);
                uses_v0.extend(labels.iter().cloned());
                source_labels.entry(key.clone()).or_default().extend(labels);
                cell_reads.entry(cell).or_default().insert(key);
            }
        }
        if let Some(terminator) = &block.terminator {
            for place in tcl_binding::place_bridge::terminator_read_places_at(
                terminator, *block_id, contexts, commands,
            ) {
                let Some(cell) = cell_from_place(&place) else {
                    continue;
                };
                let Some(key) = tcl_binding::var_resolve::canonical_binding_value_key(&place)
                else {
                    continue;
                };
                let labels = labels_at(fu, *block_id, usize::MAX, &key, &place);
                uses_v0.extend(labels.iter().cloned());
                source_labels.entry(key.clone()).or_default().extend(labels);
                cell_reads.entry(cell).or_default().insert(key);
            }
        }
    }
}

fn definite_exit_cells(
    fu: &FunctionUnit,
    commands: FactView<'_>,
    contexts: &tcl_binding::variable_bindings::PointResolveContexts,
    module: Option<&tcl_binding::command_binding::ir::Module>,
) -> HashSet<EventCell> {
    use std::collections::VecDeque;
    let mut incoming: HashMap<tcl_binding::command_binding::cfg::BlockId, HashSet<EventCell>> =
        HashMap::from([(fu.cfg.entry, HashSet::new())]);
    let mut outgoing = HashMap::new();
    let mut queue = VecDeque::from([fu.cfg.entry]);
    while let Some(id) = queue.pop_front() {
        let Some(block) = fu.cfg.blocks.get(&id) else {
            continue;
        };
        let before = incoming[&id].clone();
        let mut state = before.clone();
        if let Some(ssa) = fu.ssa.blocks.get(&id) {
            for (index, statement) in ssa.statements.iter().enumerate() {
                let context = contexts.before_statement(id, index);
                if statement_clobbers(fu, id, index, commands, module) {
                    // A proved native command without callbacks keeps existing
                    // cells. An unresolved or evaluating call can destroy them.
                    state.clear();
                }
                let Some(destroys) = statement_destroys(fu, id, index, commands, module) else {
                    state.clear();
                    continue;
                };
                let places = if destroys {
                    tcl_binding::place_bridge::statement_mutation_places_with_continuation(
                        &statement.statement,
                        context,
                        contexts.after_statement(id, index),
                        commands,
                    )
                } else {
                    tcl_binding::place_bridge::def_places_with_continuation(
                        &statement.statement,
                        context,
                        contexts.after_statement(id, index),
                        commands,
                    )
                };
                for place in places {
                    let Some(cell) = cell_from_place(&place) else {
                        continue;
                    };
                    if destroys {
                        state.remove(&cell);
                    } else if !place.observed
                        && tcl_binding::var_resolve::canonical_binding_value_key(&place)
                            .is_some_and(|key| {
                                statement.defs.keys().any(|symbol| {
                                    !statement.may_defs.contains(symbol)
                                        && fu.ssa.cell_key(*symbol) == Some(&key)
                                })
                            })
                    {
                        state.insert(cell);
                    }
                }
            }
        }
        outgoing.insert(id, state.clone());
        for successor in block.successors() {
            propagate_definite_cells(&mut incoming, &mut queue, successor, &state);
        }
        // An exception can arise before any statement in this block completes.
        for &(source, handler) in &fu.cfg.exception_edges {
            if source == id {
                propagate_definite_cells(&mut incoming, &mut queue, handler, &before);
            }
        }
    }
    let mut exits = fu.cfg.blocks.iter().filter_map(|(id, block)| {
        if block.successors().is_empty() {
            outgoing.get(id).cloned()
        } else {
            None
        }
    });
    let Some(mut definite) = exits.next() else {
        return HashSet::new();
    };
    for exit in exits {
        definite.retain(|cell| exit.contains(cell));
    }
    definite
}

fn propagate_definite_cells(
    incoming: &mut HashMap<tcl_binding::command_binding::cfg::BlockId, HashSet<EventCell>>,
    queue: &mut std::collections::VecDeque<tcl_binding::command_binding::cfg::BlockId>,
    successor: tcl_binding::command_binding::cfg::BlockId,
    state: &HashSet<EventCell>,
) {
    if let Some(previous) = incoming.get_mut(&successor) {
        let old = previous.len();
        previous.retain(|cell| state.contains(cell));
        if previous.len() != old {
            queue.push_back(successor);
        }
    } else {
        incoming.insert(successor, state.clone());
        queue.push_back(successor);
    }
}
