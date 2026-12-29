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

//! Conditional receiver-class candidates from one retained source invocation.

use super::TaintSourceContext;
use std::collections::HashSet;
use tcl_binding::command_binding::ir::{CommandTokens, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::registry_invocation::{InvocationMetadataContext, ResolvedStatementInvocation};
use tcl_model::class_factories::InstanceClassState;
use tcl_registry::Traits;
use tcl_registry::facts::FactView;

/// Original source operands and selected availability supply this candidate
/// map only. No created command, live object, successful handler, variable
/// storage, method implementation or taint sanitisation follows from it.
pub(super) struct InstanceOperation {
    transitions: tcl_registry::StateTransitions,
    publication: Option<(String, Option<String>)>,
    result_class: Option<String>,
    teardown: Option<Vec<String>>,
}

impl InstanceOperation {
    fn apply(&self, state: &mut InstanceClassState) {
        if self
            .transitions
            .widens(tcl_registry::StateTransitionDomain::CommandBindings)
        {
            state.clear();
        }
        for transition in self.transitions.command_bindings() {
            match transition {
                tcl_registry::CommandBindingTransition::Move { from, to } => {
                    let (Some(old), Some(new)) = (from.literal(), to.literal()) else {
                        state.clear();
                        continue;
                    };
                    let class = state.remove(old);
                    // The destination replaces any previous candidate even if
                    // the moved source had no conditional class metadata.
                    state.remove(new);
                    if !new.is_empty()
                        && let Some(class) = class
                    {
                        state.insert(new.to_owned(), class);
                    }
                }
                tcl_registry::CommandBindingTransition::Delete { interpreter, name } => {
                    if interpreter
                        .as_ref()
                        .is_some_and(|realm| realm.literal() != Some(""))
                    {
                        state.clear();
                    } else if let Some(name) = name.literal() {
                        state.remove(name);
                    } else {
                        state.clear();
                    }
                }
                tcl_registry::CommandBindingTransition::Define { name, .. } => {
                    if let Some(name) = name.literal() {
                        state.remove(name);
                    } else {
                        state.clear();
                    }
                }
                tcl_registry::CommandBindingTransition::Alias {
                    source_interpreter,
                    alias,
                    ..
                } => {
                    if source_interpreter.literal() == Some("")
                        && let Some(name) = alias.literal()
                    {
                        state.remove(name);
                    } else {
                        state.clear();
                    }
                }
                tcl_registry::CommandBindingTransition::Unknown { .. } => state.clear(),
            }
        }
        if let Some(targets) = &self.teardown {
            for target in targets {
                for (name, classes) in state.iter_mut() {
                    if tcl_registry::tk_geometry::widget_path_is_within(name, target) {
                        classes.clear();
                    }
                }
                // No class at all: calling this name is an error.
                if target.starts_with('.') {
                    state.insert(target.clone(), HashSet::new());
                }
            }
        }
        if let Some((name, class)) = &self.publication {
            state.remove(name);
            if let Some(class) = class {
                state.insert(name.clone(), HashSet::from([class.clone()]));
            }
        }
    }
}

fn original_invocation(
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: &CommandTokens,
) -> Option<ResolvedStatementInvocation> {
    let context = source.metadata_context()?;
    let input = context.source_analysis_input()?;
    if source
        .module_owner()
        .is_some_and(|owner| !owner.owns_original_tokens(tokens))
    {
        return None;
    }
    let binding = tokens.source_binding()?;
    if binding
        .original_lexer_config_for_tokens(tokens)?
        .nested()
        .normalized()
        != source.lexer_config().nested().normalized()
        || source.lexer_config().nested().normalized() != input.lexer_config().nested().normalized()
    {
        return None;
    }
    tcl_binding::registry_invocation::original_callback_invocation_with_metadata_context(
        registry, context, tokens,
    )
}

fn source_schema<T>(
    registry: FactView<'_>,
    context: InvocationMetadataContext<'_>,
    tokens: &CommandTokens,
    invocation: &ResolvedStatementInvocation,
    apply: impl FnOnce(&tcl_registry::ResolvedInvocation<'_, '_>) -> Option<T>,
) -> Option<T> {
    let binding = tokens.source_binding()?;
    let realm = binding.invocation_realm().or_else(|| {
        binding
            .declaration_operand_layout_advice(tokens)
            .map(|advice| advice.realm())
    })?;
    invocation.with_metadata_schema(registry, context, realm, apply)
}

fn selected_operation(
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: &CommandTokens,
    invocation: &ResolvedStatementInvocation,
) -> Option<InstanceOperation> {
    if invocation.facts.arity_accepts_frozen_arguments() != Some(true) {
        return None;
    }
    source_schema(
        registry,
        source.metadata_context()?,
        tokens,
        invocation,
        |schema| {
            let descriptor = schema.authored_source_descriptors().command;
            let publication =
                schema
                    .authored_source_command_publication()
                    .and_then(|publication| {
                        let name = invocation.argument_literal(publication.argument)?;
                        if name.is_empty() {
                            return None;
                        }
                        let class = match publication.kind {
                            tcl_registry::AuthoredSourceCommandPublicationKind::Command => None,
                            tcl_registry::AuthoredSourceCommandPublicationKind::Instance {
                                ..
                            } => descriptor
                                .object_class
                                .map(|class| class.class_name.to_owned()),
                        };
                        Some((name, class))
                    });
            let result_class = schema
                .authored_source_callable_factory_class()
                .map(str::to_owned);
            let teardown = if schema
                .semantics
                .traits
                .contains(Traits::FIRE_AND_FORGET_TEARDOWN)
                && descriptor.required_package == Some("Tk")
            {
                Some(
                    (0..invocation.arguments.len())
                        .map(|index| invocation.argument_literal(index))
                        .collect::<Option<Vec<_>>>()?,
                )
            } else {
                None
            };
            Some(InstanceOperation {
                transitions: schema.state_transitions(),
                publication,
                result_class,
                teardown,
            })
        },
    )
}

fn bound_factory_value(
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: &CommandTokens,
    invocation: &ResolvedStatementInvocation,
) -> Option<(String, String)> {
    use tcl_registry::handle_binding::{HandleClassSource, HandleName};
    let binding = source_schema(
        registry,
        source.metadata_context()?,
        tokens,
        invocation,
        |schema| {
            schema
                .authored_source_descriptors()
                .command
                .binds_handle
                .copied()
        },
    )?;
    if let Some(keyword) = binding.keyword
        && invocation
            .argument_literal(usize::from(keyword.at))
            .as_deref()
            != Some(keyword.word)
    {
        return None;
    }
    let name = match binding.name_from {
        HandleName::Word(index) => invocation.argument_literal(usize::from(index))?,
        HandleName::Implicit(name) => name.to_owned(),
    };
    let HandleClassSource::ConstructionValue(value) = binding.class_from else {
        return None;
    };
    let index = invocation.effective.written_argument(usize::from(value))?;
    let word = tokens.words().get(index.checked_add(1)?)?;
    let mut nested =
        tcl_binding::word_subst::whole_word_command_tokens(word, source.lexer_config())?;
    nested.inherit_nested_bindings(tokens);
    let selected = original_invocation(registry, source, &nested)?;
    let class = selected_operation(registry, source, &nested, &selected)?.result_class?;
    tcl_syntax::naming::split_element_ref(&name)
        .is_none()
        .then_some((name, class))
}

/// Whether `tokens` defines a procedure, also where the commands can no longer
/// be resolved: `destroy` runs bindings that nothing shows. The body does not
/// run here.
fn defines_procedure(
    state: &mut InstanceClassState,
    registry: FactView<'_>,
    tokens: &CommandTokens,
) -> bool {
    let withdrawn = tokens
        .source_binding()
        .and_then(|binding| binding.withdrawn_world_head.as_deref());
    let [head, name, _, _] = tokens.argv_texts.as_slice() else {
        return false;
    };
    let is_definition = registry
        .get(withdrawn.unwrap_or(head))
        .is_some_and(|spec| spec.traits.contains(Traits::DEFINES_PROCEDURE));
    if is_definition {
        match literal_receiver(name) {
            Some(name) => drop(state.remove(name)),
            None => state.clear(),
        }
    }
    is_definition
}

/// What is left after a command that can no longer be resolved. It may be
/// anything, but `destroy .e` still leaves no `.e` to call.
fn apply_unresolved(
    state: &mut InstanceClassState,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: &CommandTokens,
) {
    state.clear();
    let Some((head, targets)) = tokens.argv_texts.split_first() else {
        return;
    };
    let tears_down = registry
        .get(head)
        .is_some_and(|spec| spec.teardown_argument_layout.is_some());
    if tears_down && !source.defines_command(head) {
        let targets = targets.iter().filter_map(|name| literal_receiver(name));
        for target in targets.filter(|name| name.starts_with('.')) {
            state.insert(target.to_owned(), HashSet::new());
        }
    }
}

// Each lexical child keeps its own original lookup horizon. Selected expression
// roles come from the same metadata owner; braced script operands remain data.
fn apply_original_substitutions(
    state: &mut InstanceClassState,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: &CommandTokens,
) {
    let Some(metadata) = source.metadata_context() else {
        state.clear();
        return;
    };
    let Some(calls) = tcl_binding::word_subst::checked_original_lifted_calls_with_metadata_context(
        tokens,
        source.lexer_config(),
        registry,
        metadata,
    ) else {
        state.clear();
        return;
    };
    for call in &calls {
        let conditional = std::iter::once(tokens)
            .chain(calls.iter().filter_map(|child| child.tokens.as_ref()))
            .flat_map(CommandTokens::words)
            .any(|word| {
                matches!(word, tcl_source::words::WordExpr::BracedLiteral { source, .. }
                    if source.span.start() < call.span.start()
                        && source.span.end() > call.span.end())
            });
        let Some(nested) = call.tokens.as_ref() else {
            state.clear();
            continue;
        };
        let Some(invocation) = original_invocation(registry, source, nested) else {
            state.clear();
            continue;
        };
        let Some(operation) = selected_operation(registry, source, nested, &invocation) else {
            state.clear();
            continue;
        };
        if conditional {
            let mut candidate = state.clone();
            operation.apply(&mut candidate);
            state.retain(|name, class| candidate.get(name) == Some(class));
        } else {
            operation.apply(state);
        }
    }
}

/// Apply the same retained source command horizon to an interprocedural map.
/// This excludes variable-handle assignments: procedure locals cannot borrow
/// top-level variable bindings merely because their written names coincide.
pub(crate) fn transfer_instance_command(
    state: &mut InstanceClassState,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: Option<&CommandTokens>,
) {
    let Some(tokens) = tokens else {
        state.clear();
        return;
    };
    if defines_procedure(state, registry, tokens) {
        return;
    }
    apply_original_substitutions(state, registry, source, tokens);
    let Some(invocation) = original_invocation(registry, source, tokens) else {
        apply_unresolved(state, registry, source, tokens);
        return;
    };
    let Some(operation) = selected_operation(registry, source, tokens, &invocation) else {
        state.clear();
        return;
    };
    operation.apply(state);
}

pub(super) fn transfer_instance_statement(
    state: &mut InstanceClassState,
    statement: &Statement,
    registry: FactView<'_>,
    source: TaintSourceContext<'_>,
    tokens: Option<&CommandTokens>,
) {
    if statement.has_opaque_native_accesses() {
        state.clear();
        return;
    }
    // The marker beside a call stands for that call's unseen frame effects.
    // The call's own retained invocation already applied its command-binding
    // transitions, and an unresolved one already cleared the map.
    if tcl_lowering::ssa::is_unseen_call_marker(statement) {
        return;
    }
    if source.allows_nominal_metadata() {
        standalone_transfer_instance_statement(state, statement, registry, source.config);
        return;
    }
    if source.metadata_context().is_none() {
        state.clear();
        return;
    }
    match statement {
        Statement::Call { .. } | Statement::AssignValue { .. } => {
            // A consumed setter still owns the exact original source vector;
            // no source operation is reconstructed from an IR node label.
            let Some(tokens) = tokens else {
                state.clear();
                return;
            };
            if defines_procedure(state, registry, tokens) {
                return;
            }
            apply_original_substitutions(state, registry, source, tokens);
            let Some(invocation) = original_invocation(registry, source, tokens) else {
                apply_unresolved(state, registry, source, tokens);
                return;
            };
            let Some(operation) = selected_operation(registry, source, tokens, &invocation) else {
                state.clear();
                return;
            };
            operation.apply(state);
            match statement {
                Statement::Call { defs, .. } => {
                    for name in defs {
                        let root = tcl_syntax::naming::split_element_ref(name)
                            .map_or(name.as_str(), |(root, _)| root);
                        state.remove(root);
                    }
                }
                Statement::AssignValue { .. } => {
                    invalidate_structural_instance_names(state, statement);
                }
                _ => unreachable!(),
            }
            if let Some((name, class)) = bound_factory_value(registry, source, tokens, &invocation)
            {
                state.insert(name, HashSet::from([class]));
            }
        }
        Statement::AssignConst { .. } | Statement::AssignExpr { .. } | Statement::Incr { .. } => {
            if let Some(tokens) = tokens {
                apply_original_substitutions(state, registry, source, tokens);
            } else if !matches!(statement, Statement::AssignConst { .. }) {
                state.clear();
            }
            invalidate_structural_instance_names(state, statement);
        }
        Statement::Barrier { .. } | Statement::NativeCall { .. } => state.clear(),
        _ => {}
    }
}

fn invalidate_structural_instance_names(
    state: &mut InstanceClassState,
    statement: &Statement,
) -> bool {
    let projection = tcl_binding::ir_helpers::structural_variable_write_projection(statement);
    if projection.opaque_variable_frame {
        state.clear();
        return false;
    }
    for name in projection.literal_names {
        let root =
            tcl_syntax::naming::split_element_ref(&name).map_or(name.as_str(), |(root, _)| root);
        state.remove(root);
    }
    true
}

fn standalone_factory_class<'a>(
    registry: FactView<'a>,
    head: &str,
    args: &[String],
) -> Option<&'a str> {
    if let Some(method) = args.first()
        && registry
            .exported_manufacturer_method(head, method)
            .is_some()
    {
        return registry.object_class(head).map(|class| class.class_name);
    }
    registry
        .get(head)
        .filter(|spec| spec.creates_instance_at.is_some())
        .and_then(|spec| spec.object_class)
        .map(|class| class.class_name)
}

fn literal_receiver(name: &str) -> Option<&str> {
    (!name.is_empty() && !name.starts_with(['$', '[', '{'])).then_some(name)
}

fn standalone_transfer_instance_statement(
    state: &mut InstanceClassState,
    statement: &Statement,
    registry: FactView<'_>,
    config: tcl_lexer::LexerConfig,
) {
    if statement.has_opaque_native_accesses() {
        state.clear();
        return;
    }
    match statement {
        Statement::Call {
            command,
            args,
            defs,
            ..
        } => {
            standalone_transfer_instance_lifecycle(state, command, args, registry);
            // A registry-known write to a handle variable invalidates the old
            // type unless this very statement installs a fresh factory fact.
            for name in defs {
                let root = tcl_syntax::naming::split_element_ref(name)
                    .map_or(name.as_str(), |(root, _)| root);
                state.remove(root);
            }
            if let Some(spec) = registry.get(command)
                && let Some(index) = spec.creates_instance_at
                && let Some(name) = args.get(usize::from(index))
                && let Some(name) = literal_receiver(name)
            {
                // Every naming factory replaces the command at this literal
                // receiver, even when its registry row does not expose an
                // object class. In that case the sound reaching fact is
                // "untyped", not the previous constructor's stale class.
                state.remove(name);
                if let Some(class) = spec.object_class {
                    state.insert(
                        name.to_owned(),
                        HashSet::from([class.class_name.to_owned()]),
                    );
                }
            }
        }
        Statement::AssignValue { name, value, .. } => {
            if !invalidate_structural_instance_names(state, statement)
                || tcl_syntax::naming::split_element_ref(name).is_some()
            {
                return;
            }
            if let Some((head, args)) =
                tcl_binding::word_subst::parse_command_substitution_with_config(
                    value.trim(),
                    config,
                )
                && let Some(class) = standalone_factory_class(registry, &head, &args)
            {
                state.insert(name.clone(), HashSet::from([class.to_owned()]));
            }
        }
        Statement::AssignConst { .. } | Statement::AssignExpr { .. } | Statement::Incr { .. } => {
            invalidate_structural_instance_names(state, statement);
        }
        _ => {}
    }
}

/// Apply registry-declared command/object lifecycle changes to the local
/// receiver-class map.  This is deliberately driven by the registry's
/// command-table and teardown descriptors rather than by command-name
/// switches: a rename moves the class fact, an alias/dynamic mutation clears
/// it, and a Tk teardown removes the target window and its descendants.
fn standalone_transfer_instance_lifecycle(
    state: &mut InstanceClassState,
    command: &str,
    args: &[String],
    registry: FactView<'_>,
) {
    let transitions = tcl_model::alias::command_table_transitions(registry, command, args);
    if transitions.touches_command_bindings() {
        for transition in transitions.command_bindings() {
            match transition {
                tcl_registry::CommandBindingTransition::Move { from, to } => {
                    let (Some(old), Some(new)) = (from.literal(), to.literal()) else {
                        state.clear();
                        return;
                    };
                    let Some(old) = literal_receiver(old) else {
                        state.clear();
                        return;
                    };
                    if new.starts_with(['$', '[', '{']) {
                        state.clear();
                        return;
                    }
                    let class = state.remove(old);
                    if !new.is_empty()
                        && let Some(class) = class
                    {
                        state.insert(new.to_owned(), class);
                    }
                }
                tcl_registry::CommandBindingTransition::Delete { name, .. } => {
                    // The moved-away half of `rename OLD {}`: the receiver
                    // identity at that name is gone.
                    let Some(old) = name.literal().and_then(literal_receiver) else {
                        state.clear();
                        return;
                    };
                    state.remove(old);
                }
                tcl_registry::CommandBindingTransition::Alias { .. }
                | tcl_registry::CommandBindingTransition::Unknown { .. } => {
                    // An alias may target or replace any command, including a
                    // registry-modelled instance command.  Without a precise
                    // target proof all receiver identities become unknown, and
                    // an unknown mutation proves nothing at all.
                    state.clear();
                    return;
                }
                // A definition binds a new name without disturbing an
                // existing receiver identity.
                tcl_registry::CommandBindingTransition::Define { .. } => {}
            }
        }
        return;
    }

    // Tk's `destroy` is a registry-declared fire-and-forget teardown.  Use the
    // package declaration to distinguish it from unrelated teardown commands
    // such as `unset` and `after cancel`, while keeping the consumer generic.
    let Some(spec) = registry.get(command) else {
        return;
    };
    if !spec.traits.contains(Traits::FIRE_AND_FORGET_TEARDOWN)
        || spec.required_package != Some("Tk")
    {
        return;
    }
    for target in args {
        let Some(target) = literal_receiver(target) else {
            state.clear();
            return;
        };
        state.retain(|name, _| !tcl_registry::tk_geometry::widget_path_is_within(name, target));
    }
}
