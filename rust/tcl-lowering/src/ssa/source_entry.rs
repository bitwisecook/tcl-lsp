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

//! The variable frame an SSA build enters a function in, from its CFG.

use tcl_binding::command_binding::cfg;

/// Explicit unknown-frame fallback for an original conditional child.
/// Genuine child source points still select their own original context.
pub fn conditional_function_source_entry(
    cfg: &cfg::Function,
    input: Option<&tcl_model::input::ResolvedAnalysisInput>,
) -> tcl_binding::var_resolve::ResolveContext {
    let mut entry = tcl_binding::var_resolve::ResolveContext::for_frame(
        tcl_binding::var_resolve::VariableFrameKind::Unknown,
        tcl_binding::var_resolve::BindingIdentity::Bound,
        input.map(tcl_binding::command_binding::source_input_dialect),
    );
    entry.source_read_configuration = input.map_or(
        tcl_binding::var_resolve::SourceReadConfiguration::Unavailable,
        |input| tcl_binding::var_resolve::SourceReadConfiguration::Selected(input.lexer_config()),
    );
    entry.namespace_known = false;
    if let Some(namespace) = cfg.namespace_context.as_deref() {
        entry = entry.with_namespace_identity(namespace.clone());
    }
    entry
}

/// Preserve the actual retained activation before applying a method overlay.
#[must_use]
pub fn function_source_entry(
    cfg: &cfg::Function,
    entry_context: Option<&tcl_binding::var_resolve::ResolveContext>,
) -> tcl_binding::var_resolve::ResolveContext {
    let source_entry = cfg
        .command_binding_sites
        .iter()
        .filter_map(|site| {
            site.variable_context
                .as_ref()
                .map(|context| (site.span.start(), context))
        })
        .min_by_key(|(offset, _)| *offset)
        .map(|(_, context)| context.as_ref());
    let entry = if let Some(entered) =
        entry_context.filter(|entry| entry.execution_name_policy.is_some())
    {
        entered.clone()
    } else if let Some(source) = source_entry {
        let mut entry = source.clone();
        if let Some(overlay) = entry_context
            && entry.execution_name_policy.is_none()
        {
            entry
                .instance_vars
                .extend(overlay.instance_vars.iter().cloned());
            if !overlay.instance_owner.is_empty() {
                entry.instance_owner.clone_from(&overlay.instance_owner);
            }
            if entry.execution.is_none() {
                entry.execution = overlay.execution;
            }
            if entry.interpreter.is_none() {
                entry.interpreter.clone_from(&overlay.interpreter);
            }
        }
        entry
    } else if let Some(entry) = entry_context {
        entry.clone()
    } else if !cfg.facts.metadata_context.is_standalone()
        || cfg.namespace_context.is_some()
        || cfg.executed_source.is_some()
        || !cfg.command_binding_sites.is_empty()
        || cfg.blocks.values().any(|block| {
            block.statements.iter().any(|statement| {
                statement
                    .tokens()
                    .is_some_and(|tokens| !tokens.words().is_empty())
            })
        })
    {
        conditional_function_source_entry(cfg, cfg.facts.metadata_context.source_analysis_input())
    } else {
        // Explicit source-absent Standalone model data keeps its own frame API.
        tcl_binding::var_resolve::ResolveContext::for_function(&cfg.name)
    };
    cfg.namespace_context.as_deref().map_or_else(
        || entry.clone(),
        |key| entry.clone().with_namespace_identity(key.clone()),
    )
}
