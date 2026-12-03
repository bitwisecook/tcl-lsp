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

//! Complete original DSL scripts and their fixed transformation phases.

use std::rc::Rc;

use tcl_compiler::command_binding::cfg::Function;
use tcl_compiler::command_binding::ir::SourceBpfModuleContext;
use tcl_compiler::command_binding::ir::{Module, Script, Statement};
use tcl_lexer::LexerConfig;
use tcl_lexer::Span;
use tcl_registry::{CommandRegistry, RegistrySnapshot};

use super::{OriginalBpfSource, discard_execution_proofs};
use crate::diag::{BpfDiag, BpfError};

/// A complete script issued from the actual module input. Command receipts
/// describe individual selections; this owner separately retains their census
/// and the source context through transformations.
#[derive(Debug, Clone)]
pub(crate) struct BpfSourceScript {
    script: Script,
    source: OriginalBpfSource,
    context: Rc<SourceBpfModuleContext>,
    registry: RegistrySnapshot,
    environment: Rc<BpfEnvironment>,
}

#[derive(Debug, Clone)]
struct BpfEnvironment {
    profile: Option<crate::profile::BpfProfileSpec>,
    templates: Vec<crate::template::TemplateDef>,
    policy: crate::capability::CapabilityPolicy,
}

/// Actual CFG output of the fixed, fully expanded DSL pipeline.
pub(crate) struct BpfPreparedFunction {
    function: Function,
    registry: RegistrySnapshot,
    config: LexerConfig,
    _context: Rc<SourceBpfModuleContext>,
    _effects: tcl_compiler::command_binding::ir::SourceBpfClosedEffects,
}

impl BpfPreparedFunction {
    pub(crate) fn function(&self, registry: &CommandRegistry) -> Result<&Function, BpfError> {
        if self.registry.semantic_key() != registry.snapshot().semantic_key() {
            return Err(unavailable(Span::empty(0)));
        }
        Ok(&self.function)
    }

    pub(crate) fn config(&self) -> LexerConfig {
        self.config
    }
}

impl BpfSourceScript {
    pub(crate) fn from_module(
        module: &Module,
        registry: &CommandRegistry,
    ) -> Result<Self, BpfError> {
        let source = OriginalBpfSource::from_module(module);
        let context = source
            .module_context
            .as_ref()
            .filter(|context| context.matches_module(module, registry.facts()))
            .ok_or_else(|| unavailable(Span::empty(0)))?;
        let mut supplied = module.top_level.clone();
        discard_execution_proofs(&mut supplied);
        let mut script = source.lower(registry).top_level;
        // Compare complete syntax, including conditions, children and retained
        // naming context. Only the independent Native advice is discarded.
        if supplied != script {
            return Err(unavailable(Span::empty(0)));
        }
        source.validate_script(&script, registry, BpfDiag::OutOfSubset)?;
        bind_original(&mut script, &source, registry)?;
        let environment = BpfEnvironment {
            profile: crate::profile::collect_profile(&script, registry, &source)?,
            templates: crate::template::collect_templates(&script, registry, &source)?,
            policy: crate::capability::collect_policy(&script, registry, &source)?,
        };
        Ok(Self {
            script,
            source: source.clone(),
            context: Rc::new(context.clone()),
            registry: registry.snapshot(),
            environment: Rc::new(environment),
        })
    }

    pub(crate) fn script(&self) -> &Script {
        &self.script
    }

    pub(crate) fn matches_module(&self, module: &Module, registry: &CommandRegistry) -> bool {
        self.registry.semantic_key() == registry.snapshot().semantic_key()
            && self.context.matches_module(module, registry.facts())
    }
    pub(crate) fn original_source(&self) -> &OriginalBpfSource {
        &self.source
    }

    /// Project a reached handler body from this phase's genuine selected call.
    pub(crate) fn handler_body(
        &self,
        selected: &crate::frontend::SelectedWhenDeclaration<'_>,
        registry: &CommandRegistry,
    ) -> Result<Self, BpfError> {
        let (phase, statement, source) = selected.original_body();
        if !std::ptr::eq(self, phase)
            || !self
                .script
                .statements
                .iter()
                .any(|held| std::ptr::eq(held, statement))
        {
            return Err(unavailable(statement.span()));
        }
        let spec = super::selected_command(statement, registry)?;
        if spec.and_then(|spec| spec.bpf_op).map(|op| op.kind)
            != Some(tcl_registry::bpf_op::BpfOpKind::Framework(
                tcl_registry::bpf_op::BpfDeclKind::When,
            ))
        {
            return Err(unavailable(statement.span()));
        }
        let source = source.clone();
        let script =
            prepared_body(&source, registry).map_err(|error| error.offset(source.base()))?;
        Ok(Self {
            script,
            source,
            context: Rc::clone(&self.context),
            registry: self.registry.clone(),
            environment: Rc::clone(&self.environment),
        })
    }

    /// Remove only actual metadata declarations from the complete root phase.
    pub(crate) fn without_declarations(
        mut self,
        registry: &CommandRegistry,
    ) -> Result<Self, BpfError> {
        let mut kept = Vec::with_capacity(self.script.statements.len());
        for statement in self.script.statements {
            let declaration = if matches!(
                statement,
                Statement::Call { .. } | Statement::Barrier { .. }
            ) {
                super::selected_command(&statement, registry)?
                    .and_then(|spec| spec.bpf_op)
                    .map(|op| op.kind)
            } else {
                None
            };
            if !matches!(
                declaration,
                Some(tcl_registry::bpf_op::BpfOpKind::Framework(
                    tcl_registry::bpf_op::BpfDeclKind::Profile
                        | tcl_registry::bpf_op::BpfDeclKind::Template
                        | tcl_registry::bpf_op::BpfDeclKind::Allow
                        | tcl_registry::bpf_op::BpfDeclKind::Deny
                        | tcl_registry::bpf_op::BpfDeclKind::Attach
                ))
            ) {
                kept.push(statement);
            }
        }
        self.script = Script::from_statements(kept);
        Ok(self)
    }

    /// The fixed pipeline alone issues a prepared function. Its selected
    /// templates, profile and policy come from the original complete module.
    pub(crate) fn prepare_function(
        self,
        module: &Module,
        name: &str,
        prog_type: crate::ir::ProgType,
        registry: &CommandRegistry,
    ) -> Result<BpfPreparedFunction, BpfError> {
        if !self.matches_module(module, registry) {
            return Err(unavailable(Span::empty(0)));
        }
        let used =
            crate::template::expand_uses(&self.script, &self.environment.templates, registry)?;
        let unrolled = crate::unroll::unroll_loops(&used, registry, &self.source)?;
        let expanded = match self.environment.profile.as_ref() {
            Some(profile) => crate::profile::expand_fields(&unrolled, profile, registry)?,
            None => unrolled,
        };
        crate::capability::check_policy(&expanded, &self.environment.policy, registry)?;
        let Some(effects) = self.context.closed_effects_for(
            module,
            registry.facts(),
            &expanded,
            self.source.config,
        ) else {
            return Err(diagnose_unclosed(
                name,
                &expanded,
                prog_type,
                registry,
                self.source.config,
            ));
        };
        let function = tcl_compiler::cfg_builder::build_cfg_function_in_bpf_selected_scope(
            name,
            &expanded,
            module,
            registry.facts(),
            self.source.config,
            &effects,
        )
        .ok_or_else(|| unavailable(Span::empty(0)))?;
        Ok(BpfPreparedFunction {
            function,
            registry: self.registry,
            config: self.source.config,
            _context: self.context,
            _effects: effects,
        })
    }
}

pub(super) fn prepared_body(
    source: &OriginalBpfSource,
    registry: &CommandRegistry,
) -> Result<Script, BpfError> {
    let mut script = source.lower(registry).top_level;
    source.validate_script(&script, registry, BpfDiag::OutOfSubset)?;
    bind_original(&mut script, source, registry)?;
    Ok(script)
}

/// A phase the closed-effects witness refuses still owes the author the
/// subset diagnostic its first offending statement earns (an unbounded loop,
/// an unknown command, a coroutine). The graph built here is diagnostic only:
/// it never reaches executable lowering.
fn diagnose_unclosed(
    name: &str,
    script: &Script,
    prog_type: crate::ir::ProgType,
    registry: &CommandRegistry,
    config: LexerConfig,
) -> BpfError {
    let function = tcl_compiler::cfg_builder::build_cfg_function_in_runtime_selected_scope(
        name,
        script,
        false,
        registry.facts(),
        false,
        config,
    );
    match crate::lower::diagnose_function(&function, prog_type, registry, config) {
        Err(error) => error,
        Ok(()) => unavailable(Span::empty(0)),
    }
}

fn unavailable(span: Span) -> BpfError {
    BpfError::new(
        BpfDiag::OutOfSubset,
        span,
        "DSL phase requires its complete original source and naming context",
    )
}

/// This only receives independently lowered, fully compared original syntax.
/// A child owner is projected from the selected original body word, never from
/// the child's report span or the text of a possible command name.
fn bind_original(
    script: &mut Script,
    source: &OriginalBpfSource,
    registry: &CommandRegistry,
) -> Result<(), BpfError> {
    let plan = tcl_lexer::native_script_words_in_with_purpose(
        source.image.clone(),
        source.region,
        source.config,
        source.purpose,
    )
    .map_err(|_| unavailable(Span::empty(0)))?;
    if plan.fatal_tail.is_some() || plan.commands.len() != script.statements.len() {
        return Err(unavailable(Span::empty(0)));
    }
    for (statement, command) in script.statements.iter_mut().zip(plan.commands) {
        let span = statement.span();
        match statement {
            Statement::Call { args, tokens, .. } | Statement::Barrier { args, tokens, .. } => {
                let tokens = tokens.as_mut().ok_or_else(|| unavailable(span))?;
                if !tokens.install_source_bpf_command(
                    source.image.clone(),
                    source.region,
                    source.config,
                    source.purpose,
                    args,
                    registry.facts(),
                ) {
                    return Err(unavailable(span));
                }
            }
            Statement::If {
                clauses, else_body, ..
            } => {
                let values = command
                    .words
                    .iter()
                    .map(|word| {
                        tcl_syntax::word_rules::original_static_word_unicode_value(word)
                            .and_then(|bytes| String::from_utf8(bytes).ok())
                            .ok_or_else(|| unavailable(span))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let (head, args) = values.split_first().ok_or_else(|| unavailable(span))?;
                let refs = args.iter().map(String::as_str).collect::<Vec<_>>();
                let operands = registry
                    .bpf_conditional_operands(head, &refs)
                    .ok_or_else(|| unavailable(span))?;
                let mut clauses = clauses.iter_mut();
                let mut else_body = else_body.as_mut();
                for (condition, index) in operands {
                    let word = command
                        .words
                        .get(index + 1)
                        .ok_or_else(|| unavailable(span))?;
                    let child = OriginalBpfSource::from_body(
                        word,
                        source.registry.clone(),
                        source.module_context.clone(),
                    )
                    .ok_or_else(|| unavailable(span))?;
                    let body = if condition.is_some() {
                        &mut clauses.next().ok_or_else(|| unavailable(span))?.body
                    } else {
                        else_body.take().ok_or_else(|| unavailable(span))?
                    };
                    let delta = i64::from(
                        child
                            .base()
                            .checked_sub(source.base())
                            .ok_or_else(|| unavailable(span))?,
                    );
                    tcl_ir::rebase::rebase_script(body, -delta);
                    let expected = child.lower(registry).top_level;
                    if *body != expected {
                        return Err(unavailable(span));
                    }
                    child.validate_script(body, registry, BpfDiag::OutOfSubset)?;
                    bind_original(body, &child, registry)?;
                    tcl_ir::rebase::rebase_script(body, delta);
                }
                if clauses.next().is_some() || else_body.is_some() {
                    return Err(unavailable(span));
                }
            }
            // Exact syntax survives for the subset diagnostic. It cannot gain
            // a command receipt by being represented as a structured IR node.
            _ => {}
        }
    }
    Ok(())
}
