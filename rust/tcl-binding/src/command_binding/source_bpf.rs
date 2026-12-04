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

//! The closed BPF DSL phase owner: the module input a phase authenticates
//! against, and the witness that a phase performs no Tcl command dispatch.

use std::sync::Arc;

use tcl_lexer::{LexerConfig, SourceImage};
use tcl_registry::RegistrySnapshot;
use tcl_registry::facts::FactView;

use super::ir::{Module, Script, Statement};

/// Actual retained Module source/context before closed-DSL phase construction.
/// This authenticates the original input, independently of mutable IR fields,
/// command inventory, transformation authority and Native execution.
#[derive(Debug, Clone)]
pub struct SourceBpfModuleContext {
    source: SourceImage,
    config: LexerConfig,
    registry: RegistrySnapshot,
    retained: Arc<super::RetainedSourceModuleBindings>,
}

impl SourceBpfModuleContext {
    /// Check the actual retained Module owner, including source channel, whole
    /// configuration, entry and namespace context. Script correspondence and
    /// complete phase coverage remain separate obligations.
    #[must_use]
    pub fn matches_module(&self, module: &Module, registry: FactView<'_>) -> bool {
        module
            .facts
            .retained_source_bindings
            .as_ref()
            .is_some_and(|retained| Arc::ptr_eq(retained, &self.retained))
            && self.source == module.source
            && self.config == module.native_lexer_config()
            && self.registry.semantic_key() == registry.snapshot().semantic_key()
            && self
                .retained
                .positioned_for_module(module, registry)
                .is_some()
    }
}

/// Proof that one exact, fully expanded closed BPF script performs no Tcl
/// command dispatch. This does not prove original-script census, transformation
/// correctness, target-program admission, or Native execution/effects.
#[derive(Debug, Clone)]
pub struct SourceBpfClosedEffects {
    context: SourceBpfModuleContext,
    script: Script,
    phase_config: LexerConfig,
}

impl SourceBpfModuleContext {
    /// Certify every node of the supplied final phase against actual BPF
    /// selections. The phase owner still proves its original source census and
    /// transformations; this witness only separates closed operations from Tcl.
    #[must_use]
    pub fn closed_effects_for(
        &self,
        module: &Module,
        registry: FactView<'_>,
        script: &Script,
        phase_config: LexerConfig,
    ) -> Option<SourceBpfClosedEffects> {
        self.matches_module(module, registry).then_some(())?;
        let mut bodies = vec![(script, 1)];
        while let Some((body, depth)) = bodies.pop() {
            // Refuse rather than certify a phase the unchanged builder truncates.
            if tcl_source::limits::MAX_SOURCE_NEST_DEPTH.exceeded(depth) {
                return None;
            }
            // Closed phases cannot borrow independent Native advice.
            if body.executed_source.is_some()
                || !body.facts.implicit_math_invocations.is_empty()
                || !body.facts.expression_preparations.is_empty()
                || body.command_binding_sites.iter().next().is_some()
                || body.procedure_binding_requirements.iter().next().is_some()
                || body.facts.native_compilation_failure.is_some()
                || body.facts.native_compilation_admission.is_some()
            {
                return None;
            }
            for statement in &body.statements {
                match statement {
                    Statement::Call {
                        args,
                        tokens: Some(tokens),
                        foreach_groups: None,
                        ..
                    } => {
                        let facts = &tokens.facts;
                        if facts.source_binding.is_some()
                            || !facts.nested_bindings.is_empty()
                            || !facts.variable_accesses.is_empty()
                            || facts.evaluated_body.is_some()
                        {
                            return None;
                        }
                        let selected = tokens.source_bpf_command.as_ref()?;
                        selected.closed_operation(
                            tokens,
                            args,
                            &self.source,
                            self.config,
                            registry,
                        )?;
                    }
                    Statement::If {
                        clauses, else_body, ..
                    } => {
                        for clause in clauses {
                            pure_bpf_condition(&clause.condition, phase_config).then_some(())?;
                            bodies.push((&clause.body, depth + 1));
                        }
                        if let Some(body) = else_body {
                            bodies.push((body, depth + 1));
                        }
                    }
                    _ => return None,
                }
            }
        }
        Some(SourceBpfClosedEffects {
            context: self.clone(),
            script: script.clone(),
            phase_config,
        })
    }
}

impl SourceBpfClosedEffects {
    #[must_use]
    pub fn matches(
        &self,
        module: &Module,
        registry: FactView<'_>,
        script: &Script,
        config: LexerConfig,
    ) -> bool {
        self.context.matches_module(module, registry)
            && self.phase_config == config
            && self.script == *script
    }
}

// Operator/program support remains the BPF lowerer's independent obligation.
// Literal operator trees contain no Tcl command execution. A plain identifier
// variable is a DSL register read: every statement of the phase is separately
// certified as a closed BPF operation, so nothing in it can install a trace,
// and the program runs as eBPF, never under a Tcl interpreter. Indexed,
// qualified or otherwise non-identifier names still refuse.
fn pure_bpf_condition(condition: &tcl_expr::ast::ExprNode, config: LexerConfig) -> bool {
    use tcl_expr::ast::ExprNode;
    let mut pending = vec![(condition, 1)];
    while let Some((node, depth)) = pending.pop() {
        if tcl_source::limits::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
            return false;
        }
        match node {
            ExprNode::Literal { .. } => {}
            ExprNode::Var { name, .. }
                if is_register_name(name)
                    && node.variable_reference(config).is_ok_and(|reference| {
                        reference.is_some_and(|reference| {
                            reference.index.is_none() && reference.name == name.as_bytes()
                        })
                    }) => {}
            ExprNode::Binary { left, right, .. } => {
                pending.push((left, depth + 1));
                pending.push((right, depth + 1));
            }
            ExprNode::Unary { operand, .. } => pending.push((operand, depth + 1)),
            _ => return false,
        }
    }
    true
}

fn is_register_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// The closed-DSL phase owner a module retains.
pub trait SourceBpfModuleBinding {
    /// The module's closed-DSL phase context, when binding retained one that
    /// still positions against this module under `registry`.
    fn source_bpf_module_context(&self, registry: FactView<'_>) -> Option<SourceBpfModuleContext>;
}

impl SourceBpfModuleBinding for super::ir::Module {
    fn source_bpf_module_context(&self, registry: FactView<'_>) -> Option<SourceBpfModuleContext> {
        let retained = self.facts.retained_source_bindings.as_ref()?;
        retained.positioned_for_module(self, registry)?;
        Some(SourceBpfModuleContext {
            source: self.source.clone(),
            config: self.native_lexer_config(),
            registry: self.registry_snapshot.clone()?,
            retained: Arc::clone(retained),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_bpf_effects_refuse_over_budget_scalar_tree() {
        use tcl_expr::ast::{ExprNode, UnaryOp};
        use tcl_expr::expr::parser::parse_expr;
        let mut condition = parse_expr("1", None);
        let config = LexerConfig::default();
        assert!(pure_bpf_condition(&condition, config));
        assert!(pure_bpf_condition(
            &parse_expr("$value", None),
            config
        ));
        for source in ["$arr([step])", "$arr(index)", "$::value"] {
            assert!(
                !pure_bpf_condition(&parse_expr(source, None), config),
                "{source}"
            );
        }
        for _ in 0..tcl_source::limits::MAX_EXPR_NODE_DEPTH.0 {
            condition = ExprNode::Unary {
                op: UnaryOp::Pos,
                operand: Box::new(condition),
            };
        }
        assert!(!pure_bpf_condition(&condition, config));
    }
}
