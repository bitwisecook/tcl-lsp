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

//! iRules storage policy over the resolved cells: global and connection-scope concerns and the racy `static::` flow (IRULE4003, IRULE4005).

use rustc_hash::FxHashSet;
use std::collections::HashSet;
use tcl_core_types::DiagCode;
use tcl_core_types::Severity;
use tcl_diagnostics::rules::UnitSource;
use tcl_model::diagnostic::{Diagnostic, Producer};
use tcl_registry::facts::FactView;
use tcl_unit::api::CompilationUnit;

pub(super) fn check(
    cu: &CompilationUnit,
    registry: FactView<'_>,
    source: &UnitSource<'_>,
    out: &mut Vec<Diagnostic>,
) {
    let mut checks = CellChecks { source, out };
    checks.emit_irules_cell_diagnostics(&cu.top_level, None, registry);
    for (id, fu) in &cu.procedures {
        let event =
            tcl_unit::source_graph::event_body_for_function(&cu.ir_module, id, fu, registry)
                .map(tcl_binding::command_binding::ir::SourceIrulesEventBody::event);
        checks.emit_irules_cell_diagnostics(fu, event, registry);
        if let (Some(event), Some(scope)) = (event, cu.connection_scope.as_ref()) {
            if let Some(concerns) = scope.scope_concerns.get(id) {
                checks.emit_connection_scope_concerns(fu, event, concerns, registry, &cu.ir_module);
            }
            if event != "RULE_INIT" && !scope.racy_static_cells.is_empty() {
                checks.emit_racy_static_diagnostics(
                    fu,
                    event,
                    &scope.racy_static_cells,
                    registry,
                    &cu.ir_module,
                );
            }
        }
    }
    for (id, function) in &cu.body_units {
        if tcl_unit::source_graph::hosted_procedure_body_for_function(
            &cu.ir_module,
            id,
            function,
            registry,
        )
        .is_some()
        {
            checks.emit_irules_cell_diagnostics(function, None, registry);
        }
    }
}

struct CellChecks<'a, 'source> {
    source: &'a UnitSource<'source>,
    out: &'a mut Vec<Diagnostic>,
}

impl CellChecks<'_, '_> {
    /// Apply F5 storage policy to the shared point-resolved Tcl cells.
    /// Aliases and absolute namespace spellings retain the same host effects.
    fn emit_irules_cell_diagnostics(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        event: Option<&str>,
        registry: tcl_registry::facts::FactView<'_>,
    ) {
        let Some(points) = fu.ssa.point_contexts.as_ref() else {
            return;
        };
        let context = self.source.generation;
        if context.commands().facts().snapshot().semantic_key()
            != registry.snapshot().semantic_key()
        {
            return;
        }
        let mut emitted = FxHashSet::default();
        for (&id, block) in &fu.cfg.blocks {
            for (index, statement) in block.statements.iter().enumerate() {
                let before = points.before_statement(id, index);
                let after = points.after_statement(id, index);
                for access in irules_cell_accesses(statement, before, after, context) {
                    self.emit_irules_cell_access(fu, event, statement, access, &mut emitted);
                }
                for (local, variable) in irules_handler_global_imports(statement, context) {
                    let target = tcl_syntax::naming::qualify("::", &variable);
                    let span = fu.abs_span(statement.span());
                    if span.is_empty()
                        || !emitted.insert((DiagCode::Irule6001, span.start(), target.clone()))
                    {
                        continue;
                    }
                    self.out.push(Diagnostic::new(
                        Producer::Analyser,
                        DiagCode::Irule6001,
                        span,
                        global_import_message(&local, &target, &variable),
                        Severity::Warning,
                    ));
                }
                for name in irules_possible_namespace_writes(statement, before, after, context) {
                    let span = fu.abs_span(statement.span());
                    if span.is_empty()
                        || !emitted.insert((
                            DiagCode::Irule6001,
                            span.start(),
                            tcl_syntax::naming::qualify("::", &name),
                        ))
                    {
                        continue;
                    }
                    let fix = self
                        .irules_global_name_fix(
                            fu,
                            event,
                            statement,
                            tcl_syntax::naming::key_tail(&name),
                        )
                        .or_else(|| written_name_fix(statement, &name, context));
                    self.out.push(Diagnostic::new(Producer::Analyser,
                        DiagCode::Irule6001,
                        span,
                        format!("Writing through namespace variable '{name}' may select shared global state, forcing CMP compatibility mode and pinning the virtual server to a single TMM."),
                        Severity::Warning,
                    ).with_fixes(fix.into_iter().collect()));
                }
            }
        }
    }

    fn emit_irules_cell_access(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        event: Option<&str>,
        statement: &tcl_binding::command_binding::ir::Statement,
        access: IrulesCellAccess,
        emitted: &mut FxHashSet<(DiagCode, u32, String)>,
    ) {
        use tcl_registry::f5::{BigIpExecutionContext, VariableStorageDomain};
        let IrulesCellAccess {
            place,
            import,
            implicit_destruction,
        } = access;
        if place.dynamic || !place.is_global() {
            return;
        }
        let domain =
            tcl_registry::f5::namespace_storage_domain(BigIpExecutionContext::TmmIRule, &place.ns);
        let code = match domain {
            VariableStorageDomain::WorkerNamespace
                if event != Some("RULE_INIT") && import.is_none() =>
            {
                DiagCode::Irule4001
            }
            VariableStorageDomain::CmpGlobal if !implicit_destruction => DiagCode::Irule6001,
            _ => return,
        };
        let target = tcl_syntax::naming::qualify(&place.ns, &place.name);
        let span = fu.abs_span(statement.span());
        if span.is_empty() || !emitted.insert((code, span.start(), target.clone())) {
            return;
        }
        let message = if code == DiagCode::Irule4001 {
            format!(
                "Writing to '{target}' outside RULE_INIT changes persistent state for \
                     connections on this TMM. The update is not propagated to other TMMs."
            )
        } else if let Some(import) = import {
            global_import_message(&import, &target, &place.name)
        } else {
            format!(
                "Global namespace variable '{target}' forces CMP compatibility mode, \
                     pinning the virtual server to a single TMM. Use 'static::{}' instead.",
                place.name
            )
        };
        let fixes = if code == DiagCode::Irule6001 {
            self.irules_global_name_fix(fu, event, statement, &place.name)
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        self.out.push(
            Diagnostic::new(Producer::Analyser, code, span, message, Severity::Warning)
                .with_fixes(fixes),
        );
    }

    fn irules_global_name_fix(
        &self,
        fu: &tcl_unit::api::FunctionUnit,
        event: Option<&str>,
        statement: &tcl_binding::command_binding::ir::Statement,
        variable: &str,
    ) -> Option<tcl_model::diagnostic::CodeFix> {
        let (tcl_binding::command_binding::ir::Statement::AssignConst { name, .. }
        | tcl_binding::command_binding::ir::Statement::AssignValue { name, .. }
        | tcl_binding::command_binding::ir::Statement::AssignExpr { name, .. }
        | tcl_binding::command_binding::ir::Statement::Incr { name, .. }) = statement
        else {
            return None;
        };
        if !tcl_syntax::naming::is_absolute(name) && event != Some("RULE_INIT") {
            return None;
        }
        let (base, index) = tcl_syntax::naming::split_array_name(name);
        let qualified = tcl_syntax::naming::qualify("::", base);
        let (namespace, tail) = tcl_syntax::naming::key_holder_and_tail(&qualified);
        if namespace != "::" || tail != variable {
            return None;
        }
        let span = (self.source.assigned_name_span)(fu.abs_span(statement.span()))?;
        let replacement = tcl_syntax::naming::unrooted_member_key("static", tail);
        let replacement = match index {
            Some(index) => format!("{replacement}({index})"),
            None => replacement,
        };
        Some(tcl_model::diagnostic::CodeFix {
            span,
            new_text: replacement.clone(),
            description: format!("Replace '{name}' with '{replacement}'"),
            safety: tcl_model::diagnostic::FixSafety::RequiresReview,
        })
    }

    /// IRULE4003: lifecycle concerns for actual shared connection cells.
    fn emit_connection_scope_concerns(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        event: &str,
        concerns: &std::collections::HashMap<
            tcl_unit::connection_scope::EventCell,
            HashSet<String>,
        >,
        registry: tcl_registry::facts::FactView<'_>,
        module: &tcl_binding::command_binding::ir::Module,
    ) {
        let points = tcl_binding::place_bridge::build_point_resolve_contexts_with_entry(
            &fu.cfg,
            tcl_binding::var_resolve::event_resolve_context(event),
            registry,
        );
        let mut emitted = FxHashSet::default();
        for (&id, block) in &fu.cfg.blocks {
            for (index, statement) in block.statements.iter().enumerate() {
                if tcl_unit::connection_scope::statement_destroys(
                    fu,
                    id,
                    index,
                    registry,
                    Some(module),
                )
                .is_some_and(|destroys| destroys)
                {
                    continue;
                }
                for place in tcl_binding::place_bridge::def_places(
                    statement,
                    points.before_statement(id, index),
                    registry,
                ) {
                    if place.dynamic || place.ns != tcl_names::place::LOCAL_NS {
                        continue;
                    }
                    let Some(cell) = tcl_unit::connection_scope::cell_from_place(&place) else {
                        continue;
                    };
                    let Some(notes) = concerns.get(&cell) else {
                        continue;
                    };
                    let span = fu.abs_span(statement.span());
                    if span.is_empty() || !emitted.insert((span.start(), place.name.clone())) {
                        continue;
                    }
                    let mut notes: Vec<_> = notes.iter().map(String::as_str).collect();
                    notes.sort_unstable();
                    self.out.push(Diagnostic::new(
                        Producer::Analyser,
                        DiagCode::Irule4003,
                        span,
                        format!("Variable '{}': {}", place.name, notes.join("; ")),
                        Severity::Hint,
                    ));
                }
            }
        }
    }

    /// IRULE4005: an actual worker cell write may be observed in another event.
    fn emit_racy_static_diagnostics(
        &mut self,
        fu: &tcl_unit::api::FunctionUnit,
        event: &str,
        racy_cells: &HashSet<tcl_unit::connection_scope::EventCell>,
        registry: tcl_registry::facts::FactView<'_>,
        module: &tcl_binding::command_binding::ir::Module,
    ) {
        if self.source.disabled.contains("IRULE4005") {
            return;
        }
        let fallback_points;
        let points = if let Some(points) = &fu.ssa.point_contexts {
            points
        } else {
            fallback_points = tcl_binding::place_bridge::build_point_resolve_contexts_with_entry(
                &fu.cfg,
                tcl_binding::var_resolve::event_resolve_context(event),
                registry,
            );
            &fallback_points
        };
        let mut emitted = FxHashSet::default();
        for (&id, block) in &fu.cfg.blocks {
            for (index, statement) in block.statements.iter().enumerate() {
                if tcl_unit::connection_scope::statement_destroys(
                    fu,
                    id,
                    index,
                    registry,
                    Some(module),
                )
                .is_some_and(|destroys| destroys)
                {
                    continue;
                }
                for place in tcl_binding::place_bridge::def_places(
                    statement,
                    points.before_statement(id, index),
                    registry,
                ) {
                    if place.dynamic || !place.is_global() {
                        continue;
                    }
                    let Some(cell) = tcl_unit::connection_scope::cell_from_place(&place) else {
                        continue;
                    };
                    if !racy_cells.contains(&cell) {
                        continue;
                    }
                    // Presentation follows the exact worker-cell match.
                    let name = tcl_syntax::naming::qualify(&place.ns, &place.name);
                    let span = fu.abs_span(statement.span());
                    if span.is_empty() || !emitted.insert((span.start(), name.clone())) {
                        continue;
                    }
                    self.out.push(Diagnostic::new(
                        Producer::Analyser,
                        DiagCode::Irule4005,
                        span,
                        format!(
                            "Persistent state: '{name}' is written outside RULE_INIT and read in \
                                 another event. Connections on this TMM share the value; updates \
                                 are not propagated to other TMMs."
                        ),
                        Severity::Warning,
                    ));
                }
            }
        }
    }
}

/// Domain diagnostics retain physical mutation and how an operand selected its
/// namespace. An implicit current-frame destruction creates no global value.
struct IrulesCellAccess {
    place: tcl_names::place::Place,
    import: Option<String>,
    implicit_destruction: bool,
}

/// Value writes come from the shared place bridge. Binding declarations use
/// the shared successful-continuation context and registry alias transition.
fn irules_cell_accesses(
    statement: &tcl_binding::command_binding::ir::Statement,
    before: &tcl_binding::var_resolve::ResolveContext,
    after: &tcl_binding::var_resolve::ResolveContext,
    context: &tcl_registry::model::ContextRegistry,
) -> Vec<IrulesCellAccess> {
    let registry = context.commands();
    let mut accesses: Vec<_> =
        tcl_binding::place_bridge::statement_mutation_places_with_continuation(
            statement,
            before,
            after,
            registry.facts(),
        )
        .into_iter()
        .map(|place| IrulesCellAccess {
            place,
            import: None,
            implicit_destruction: false,
        })
        .collect();
    let tcl_binding::command_binding::ir::Statement::Call {
        command,
        tokens: Some(tokens),
        ..
    } = statement
    else {
        return accesses;
    };

    let Some(normal) =
        tcl_binding::registry_invocation::normal_transfer_invocation_in_context(context, tokens)
    else {
        return accesses;
    };
    if normal
        .variable_traits()
        .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
    {
        for (index, role) in normal.variable_roles() {
            if role != tcl_registry::ArgRole::VarWrite {
                continue;
            }
            let Some(name) = normal.argument_literal(index) else {
                continue;
            };
            if tcl_binding::var_resolve::literal_namespace_access_origin(
                &name,
                before,
                registry.facts(),
                tcl_registry::TraceOperation::Unset,
            ) != tcl_binding::var_resolve::NamespaceAccessOrigin::CurrentFrame
            {
                continue;
            }
            let target = tcl_binding::var_resolve::resolve_literal_access(
                &name,
                before,
                false,
                registry.facts(),
                tcl_registry::TraceOperation::Unset,
            );
            for access in &mut accesses {
                if tcl_binding::var_resolve::cell_key(&access.place)
                    == tcl_binding::var_resolve::cell_key(&target)
                {
                    access.implicit_destruction = true;
                }
            }
        }
    }
    for alias in normal.variable_alias_transitions() {
        if alias.writes_value {
            continue;
        }
        let Some(local) = alias.local.literal() else {
            continue;
        };
        let place = tcl_binding::var_resolve::resolve_place(local, after, false, registry.facts());
        let import = format!("{command} {local}");
        accesses.push(IrulesCellAccess {
            place,
            import: Some(import),
            implicit_destruction: false,
        });
    }
    accesses
}

fn global_import_message(import: &str, target: &str, name: &str) -> String {
    format!(
        "'{import}' imports global namespace variable '{target}', forcing CMP compatibility \
         mode and pinning the virtual server to a single TMM. Use 'static::{name}' instead."
    )
}

/// The imports of global variables that a handler's command declares, as the
/// command text and the variable. A handler's frame is not a proved procedure
/// frame, so this is what the command's authored form says.
fn irules_handler_global_imports(
    statement: &tcl_binding::command_binding::ir::Statement,
    context: &tcl_registry::model::ContextRegistry,
) -> Vec<(String, String)> {
    use tcl_registry::f5::{BigIpExecutionContext, VariableStorageDomain};
    use tcl_registry::state_transition::{StateTransition, VariableAliasTarget};
    let Some(tokens) = statement.tokens() else {
        return Vec::new();
    };
    let Some(hosted) = tcl_binding::registry_invocation::hosted_source_taint_invocation(
        context.commands().facts(),
        tokens,
    ) else {
        return Vec::new();
    };
    let shape = hosted.metadata.shape();
    shape
        .source_transitions()
        .into_iter()
        .flat_map(tcl_registry::StateTransitions::facts)
        .filter_map(|fact| {
            let StateTransition::VariableCellAlias(alias) = &fact.transition else {
                return None;
            };
            let VariableAliasTarget::Global { variable } = &alias.target else {
                return None;
            };
            let variable = variable.literal()?;
            let local = if alias.words.local == alias.words.target {
                variable
            } else {
                alias.local.literal()?
            };
            let target = tcl_syntax::naming::qualify("::", variable);
            let (namespace, _) = tcl_syntax::naming::key_holder_and_tail(&target);
            let shared = tcl_registry::f5::namespace_storage_domain(
                BigIpExecutionContext::TmmIRule,
                namespace,
            ) == VariableStorageDomain::CmpGlobal;
            (shared && !alias.writes_value)
                .then(|| (format!("{} {local}", shape.command()), variable.to_owned()))
        })
        .collect()
}

/// Rename the one word of `statement` that spells the global `name`.
fn written_name_fix(
    statement: &tcl_binding::command_binding::ir::Statement,
    name: &str,
    context: &tcl_registry::model::ContextRegistry,
) -> Option<tcl_model::diagnostic::CodeFix> {
    let (namespace, _) = tcl_syntax::naming::key_holder_and_tail(name);
    if namespace != "::" {
        return None;
    }
    let hosted = tcl_binding::registry_invocation::hosted_source_taint_invocation(
        context.commands().facts(),
        statement.tokens()?,
    )?;
    let mut words = hosted
        .metadata
        .shape()
        .original_words()
        .iter()
        .skip(1)
        .filter(|word| {
            tcl_syntax::word_rules::original_static_word_unicode_value(word)
                .is_some_and(|value| value[..] == *name.as_bytes())
        });
    let word = words.next()?;
    if words.next().is_some() {
        return None;
    }
    let replacement =
        tcl_syntax::naming::unrooted_member_key("static", tcl_syntax::naming::key_tail(name));
    Some(tcl_model::diagnostic::CodeFix {
        span: word.span(),
        new_text: replacement.clone(),
        description: format!("Replace '{name}' with '{replacement}'"),
        safety: tcl_model::diagnostic::FixSafety::RequiresReview,
    })
}

/// Uncertain contents addresses retain their proved namespace-only domain.
/// This diagnostic evidence supplies neither a physical cell nor a value definition.
fn irules_possible_namespace_writes(
    statement: &tcl_binding::command_binding::ir::Statement,
    before: &tcl_binding::var_resolve::ResolveContext,
    after: &tcl_binding::var_resolve::ResolveContext,
    context: &tcl_registry::model::ContextRegistry,
) -> Vec<String> {
    let registry = context.commands();
    let Some(tokens) = statement.tokens() else {
        return Vec::new();
    };

    let Some(normal) =
        tcl_binding::registry_invocation::normal_transfer_invocation_in_context(context, tokens)
    else {
        return irules_possible_handler_namespace_writes(tokens, before, after, context);
    };
    let state = match normal.variable_binding_phase() {
        tcl_registry::native_compilation::VariableOperandBindingPhase::AfterArguments => before,
        tcl_registry::native_compilation::VariableOperandBindingPhase::NormalContinuation => after,
        tcl_registry::native_compilation::VariableOperandBindingPhase::BodyProtocol => {
            return Vec::new();
        }
    };
    normal
        .definition_names()
        .into_iter()
        .filter(|name| {
            tcl_binding::var_resolve::resolve_place(name, state, false, registry.facts()).kind
                == tcl_names::place::PlaceKind::Unknown
                && tcl_binding::var_resolve::possible_access_domain(name, state, registry.facts())
                    == tcl_binding::var_resolve::PossibleVariableAccessDomain::NamespaceOnly
        })
        .collect()
}

/// Candidate output lookup can remain opaque (for example a channel callback)
/// while a namespace-only destination hazard is still possible. This query
/// creates neither a normal store nor a physical cell identity.
fn irules_possible_handler_namespace_writes(
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    before: &tcl_binding::var_resolve::ResolveContext,
    after: &tcl_binding::var_resolve::ResolveContext,
    context: &tcl_registry::model::ContextRegistry,
) -> Vec<String> {
    let registry = context.commands();
    let Some(possible) =
        tcl_binding::registry_invocation::possible_variable_name_operands_in_context(
            context, tokens,
        )
    else {
        return Vec::new();
    };
    possible
        .phased_operands()
        .filter_map(|(role, word, phase, destroys)| {
            if role != tcl_registry::ArgRole::VarWrite {
                return None;
            }
            let name = word.as_registry_word().literal()?;
            let context = match phase {
                tcl_registry::native_compilation::VariableOperandBindingPhase::AfterArguments => before,
                tcl_registry::native_compilation::VariableOperandBindingPhase::NormalContinuation => after,
                tcl_registry::native_compilation::VariableOperandBindingPhase::BodyProtocol => return None,
            };
            if destroys
                && tcl_binding::var_resolve::literal_namespace_access_origin(
                    name,
                    context,
                    registry.facts(),
                    tcl_registry::TraceOperation::Unset,
                ) == tcl_binding::var_resolve::NamespaceAccessOrigin::CurrentFrame
            {
                return None;
            }
            let place = tcl_binding::var_resolve::resolve_place(name, context, false, registry.facts());
            if place.is_global()
                && tcl_registry::f5::namespace_storage_domain(
                    tcl_registry::f5::BigIpExecutionContext::TmmIRule,
                    &place.ns,
                ) == tcl_registry::f5::VariableStorageDomain::WorkerNamespace
            {
                return None;
            }
            (tcl_binding::var_resolve::possible_access_domain(name, context, registry.facts())
                == tcl_binding::var_resolve::PossibleVariableAccessDomain::NamespaceOnly)
                .then(|| name.to_owned())
        })
        .collect()
}
