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

//! Gather every Tcl-local name mentioned by a procedure body.
//!
//! These are the candidates for the "spill all" branch of alias
//! inference when a dynamic-name command can't be resolved to a
//! single known target.

use std::collections::HashSet;

use tcl_binding::command_binding::ir::{Script, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;

/// Collect every variable name written, read, declared, or
/// otherwise mentioned by *body*. The result seeds
/// [`super::state::EscapeState::known_names`] before the walker
/// runs.
#[must_use]
pub fn collect_known_names<I: IntoIterator<Item = String>>(
    params: I,
    body: &Script,
) -> HashSet<String> {
    collect_known_name_inventory(params, body).names
}

pub(crate) struct KnownNameInventory {
    pub(crate) names: HashSet<String>,
    pub(crate) unknown_residual: bool,
}

pub(crate) fn collect_known_name_inventory<I: IntoIterator<Item = String>>(
    params: I,
    body: &Script,
) -> KnownNameInventory {
    let mut inventory = KnownNameInventory {
        names: params.into_iter().collect(),
        unknown_residual: false,
    };
    visit(body, &mut inventory, None);
    inventory
}

pub(crate) fn collect_known_name_inventory_with_registry<I: IntoIterator<Item = String>>(
    params: I,
    body: &Script,
    registry: tcl_registry::facts::FactView<'_>,
) -> KnownNameInventory {
    let mut inventory = KnownNameInventory {
        names: params.into_iter().collect(),
        unknown_residual: false,
    };
    visit(body, &mut inventory, Some(registry));
    inventory
}

fn visit(
    body: &Script,
    inventory: &mut KnownNameInventory,
    registry: Option<tcl_registry::facts::FactView<'_>>,
) {
    for statement in &body.statements {
        if let Some(tokens) = body.retained_source_tokens_for_statement(statement)
            && let Some(registry) = registry.or_else(|| {
                tokens
                    .source_binding()
                    .and_then(|binding| binding.retained_registry_for_tokens(tokens))
            })
            && let Some(source) =
                tcl_binding::registry_invocation::original_source_name_roles(registry, tokens)
        {
            inventory.unknown_residual |= source.has_unknown_residual();
            for &(argument, role) in source.roles() {
                let relevant = matches!(
                    role,
                    tcl_registry::ArgRole::VarRead
                        | tcl_registry::ArgRole::VarWrite
                        | tcl_registry::ArgRole::LoopVarList
                        | tcl_registry::ArgRole::StaticVarList
                );
                let Some(value) = source.argument_literal(argument) else {
                    inventory.unknown_residual |= relevant;
                    continue;
                };
                match role {
                    tcl_registry::ArgRole::VarRead | tcl_registry::ArgRole::VarWrite => {
                        inventory.names.insert(value);
                    }
                    tcl_registry::ArgRole::LoopVarList | tcl_registry::ArgRole::StaticVarList => {
                        if let Ok(values) =
                            tcl_syntax::word_rules::WordValueRules::from_config(&source.config())
                                .split_list(&value)
                        {
                            inventory
                                .names
                                .extend(values.into_iter().map(std::borrow::Cow::into_owned));
                        } else {
                            inventory.unknown_residual = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(tokens) = body.retained_source_tokens_for_statement(statement)
            && let Some(registry) = registry.or_else(|| {
                tokens
                    .source_binding()
                    .and_then(|binding| binding.retained_registry_for_tokens(tokens))
            })
            && let Some(candidates) =
                tcl_binding::registry_invocation::original_authored_body_name_candidates(
                    tokens, registry,
                )
        {
            inventory.names.extend(candidates.names);
            inventory.unknown_residual |= candidates.unknown_residual;
        }
        visit_one(statement, inventory, registry);
    }
}

fn insert_name(names: &mut HashSet<String>, name: &str) {
    names.insert(name.to_owned());
}

fn visit_one(
    stmt: &Statement,
    inventory: &mut KnownNameInventory,
    registry: Option<tcl_registry::facts::FactView<'_>>,
) {
    let names = &mut inventory.names;
    match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::Incr { name, .. } => insert_name(names, name),
        Statement::Call { defs, reads, .. } => {
            for name in defs.iter().chain(reads.iter()) {
                insert_name(names, name);
            }
        }
        Statement::Catch {
            result_var,
            options_var,
            ..
        } => {
            for name in result_var.iter().chain(options_var.iter()) {
                insert_name(names, name);
            }
        }
        Statement::Try { handlers, .. } => {
            for handler in handlers {
                for name in handler.var_name.iter().chain(handler.options_var.iter()) {
                    insert_name(names, name);
                }
            }
        }
        Statement::Foreach { iterators, .. } => {
            for iterator in iterators {
                for name in &iterator.vars {
                    insert_name(names, name);
                }
            }
        }
        Statement::UpFrame {
            frame_shift,
            absolute,
            ..
        } if *absolute || *frame_shift != 0 => return,
        _ => {}
    }
    for child in stmt.child_scripts() {
        visit(child, inventory, registry);
    }
}
