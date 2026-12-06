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

//! Variable-name predicates and original invocation inventories for escape transfer.

use tcl_binding::command_binding::ir::{CommandTokens, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::variable_bindings::FunctionSourceTokens;
use tcl_registry::facts::FactView;

/// Explicit standalone catalogue for raw fixture adapters.
#[cfg(test)]
pub(crate) fn default_registry() -> FactView<'static> {
    tcl_registry::model::ingress::static_context_for("tcl8.6")
        .commands()
        .facts()
}

/// Reborrow one actual store shared by the complete retained source inventory.
fn registry_from_original_sources<'a>(
    sources: impl IntoIterator<Item = Option<&'a CommandTokens>>,
) -> Option<FactView<'a>> {
    let mut selected: Option<FactView<'_>> = None;
    for source in sources {
        let tokens = source?;
        let registry = tokens
            .source_binding()?
            .retained_registry_for_tokens(tokens)?;
        if selected.is_some_and(|owner| {
            owner.snapshot().semantic_key() != registry.snapshot().semantic_key()
        }) {
            return None;
        }
        selected = Some(registry);
    }
    selected
}

pub(crate) fn retained_registry_for_script(
    body: &tcl_binding::command_binding::ir::Script,
) -> Option<FactView<'_>> {
    fn sources<'a>(
        body: &'a tcl_binding::command_binding::ir::Script,
        result: &mut Vec<Option<&'a CommandTokens>>,
    ) {
        for statement in &body.statements {
            if statement.is_executable_invocation() && statement.synthetic_marker().is_none() {
                result.push(body.retained_source_tokens_for_statement(statement));
            }
            for child in statement.child_scripts() {
                sources(child, result);
            }
        }
    }
    let mut inventory = Vec::new();
    sources(body, &mut inventory);
    registry_from_original_sources(inventory)
}

pub(crate) fn retained_registry_for_cfg(
    cfg: &tcl_binding::command_binding::cfg::Function,
) -> Option<FactView<'_>> {
    let statements = cfg.blocks.iter().flat_map(|(block, data)| {
        data.statements
            .iter()
            .enumerate()
            .filter(|(_, statement)| {
                statement.is_executable_invocation() && statement.synthetic_marker().is_none()
            })
            .map(move |(index, _)| cfg.source_tokens_at(*block, index))
    });
    let conditions = cfg
        .condition_binding_sites
        .values()
        .map(|site| site.source_tokens.as_deref());
    registry_from_original_sources(statements.chain(conditions))
}

/// Caller-frame property of this actual independently proved normal handler.
pub(crate) fn normal_handler_is_frameless(statement: &Statement, registry: FactView<'_>) -> bool {
    let Some(tokens) = statement.tokens() else {
        return false;
    };
    let Some(binding) = tokens.source_binding() else {
        return false;
    };
    let Ok(metadata) = binding.original_source_metadata_for_advice(tokens, registry) else {
        return false;
    };
    tcl_binding::registry_invocation::normal_statement_representation_with_metadata_context(
        registry, metadata, statement,
    )
    .is_some_and(|invocation| invocation.is_frameless_runtime())
}

/// True if *arg* is a plain identifier, not a substituted ref.
/// Applies the same "starts with `$` or `[`" filter used throughout
/// the memory-SSA alias detectors.
#[must_use]
#[cfg(test)]
pub fn is_literal_name(arg: &str) -> bool {
    if arg.is_empty() {
        return false;
    }
    !arg.starts_with('$') && !arg.starts_with('[')
}

/// Conservative marker scan of an unattributed source presentation.
/// Original words retain their own kind and selected source owner.
#[must_use]
pub fn is_dynamic_token(arg: &str) -> bool {
    tcl_syntax::naming::is_dynamic_word(arg)
}

/// Dynamic-level presentation policy for independent compatibility fixtures.
/// Actual invocations use the selected alias and frame-level owners.
#[must_use]
#[cfg(test)]
pub fn is_dynamic_upvar_level(head: &str) -> bool {
    head.starts_with('$')
        || head.starts_with('[')
        || (head.starts_with('"') && (head.contains('$') || head.contains('[')))
        || (head.starts_with('#') && (head.contains('$') || head.contains('[')))
}

/// An unattributed name presentation that cannot close a scalar target.
/// Literal empty and sigil names require their independent operand owner.
#[must_use]
pub fn is_dynamic_name(name: &str) -> bool {
    if name.is_empty() {
        return true;
    }
    is_dynamic_token(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_name_rejects_substituted_tokens() {
        assert!(is_literal_name("foo"));
        assert!(is_literal_name("foo_bar"));
        assert!(!is_literal_name("$foo"));
        assert!(!is_literal_name("[cmd]"));
        assert!(!is_literal_name(""));
    }

    #[test]
    fn dynamic_token_detects_dollar_or_bracket() {
        assert!(is_dynamic_token("$x"));
        assert!(is_dynamic_token("[expr 1+1]"));
        assert!(is_dynamic_token("foo$bar"));
        assert!(is_dynamic_token("foo[cmd]"));
        assert!(!is_dynamic_token("foo"));
        assert!(!is_dynamic_token(""));
    }

    #[test]
    fn dynamic_upvar_level_recognises_all_substitution_shapes() {
        // ``$var`` and ``${var}``.
        assert!(is_dynamic_upvar_level("$lvl"));
        assert!(is_dynamic_upvar_level("${lvl}"));
        assert!(is_dynamic_upvar_level("$::ns::level"));
        // ``[cmd subst]``.
        assert!(is_dynamic_upvar_level("[expr {$n}]"));
        assert!(is_dynamic_upvar_level("[foo]"));
        // Double-quoted strings carrying ``$`` / ``[``.
        assert!(is_dynamic_upvar_level("\"#${n}\""));
        assert!(is_dynamic_upvar_level("\"[expr {$n}]\""));
        // ``#``-absolute forms with embedded substitution.
        assert!(is_dynamic_upvar_level("#$n"));
        assert!(is_dynamic_upvar_level("#${n}"));
        assert!(is_dynamic_upvar_level("#[foo]"));
        // Non-substituted shapes — not flagged here. Callers gate
        // literal integers / ``#N`` separately via
        // ``is_level_literal``.
        assert!(!is_dynamic_upvar_level("1"));
        assert!(!is_dynamic_upvar_level("#0"));
        assert!(!is_dynamic_upvar_level("\"plain\""));
        assert!(!is_dynamic_upvar_level(""));
    }

    #[test]
    fn dynamic_name_includes_empty() {
        assert!(is_dynamic_name(""));
        assert!(is_dynamic_name("$x"));
        assert!(!is_dynamic_name("plain_name"));
    }
}
