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

//! Conditional procedure completion under one genuine Logical source Module.
//!
//! The walk shares original declaration/allocation, effective argument and child
//! invocation owners with the deletion consumer. It models straight-line local
//! scalar stores, returns and selected calls whose argument counts and normal
//! source completion are proved. It preserves every original child horizon and
//! the independently selected formal grammar. Missing, foreign or Native-only
//! carriers provide no conditional completion. Runtime entry, traces, activation,
//! no-error and edit permission remain independent prerequisites.

use std::collections::{HashMap, HashSet};

use tcl_registry::CommandRegistry;
use tcl_registry::completion::{CompletionCode, CompletionCodeDomain};

use crate::ir::CommandTokens;
use crate::ir::Module;
use crate::ir::Script;
use crate::ir::Statement;
use tcl_source::words::WordExpr;
use tcl_source::words::WordPart;

/// Conditional no-error source walk under one genuine Logical Module.
/// Every child retains its original point/vector; source syntax does not supply
/// Native normal completion, entered frames or executable erasure permission.
pub(crate) struct CompletionWalk<'w> {
    module: &'w Module,
    registry: &'w CommandRegistry,
    registry_commands: bool,
    pub(crate) calls: Vec<(crate::ir::ProcedureId, usize)>,
    pub(crate) reads: Vec<String>,
}

impl<'w> CompletionWalk<'w> {
    pub(crate) fn for_module(
        module: &'w Module,
        registry: &'w CommandRegistry,
        registry_commands: bool,
    ) -> Option<Self> {
        if !module
            .retained_source_bindings
            .as_ref()?
            .matches_module(module, registry)
            || module.original_invocation_source_purpose(
                registry,
                crate::registry_invocation::InvocationMetadataContext::for_module(
                    registry, module,
                )?,
            ) != Some(crate::command_binding::OriginalInvocationSourcePurpose::Logical)
        {
            return None;
        }
        Some(Self {
            module,
            registry,
            registry_commands,
            calls: Vec::new(),
            reads: Vec::new(),
        })
    }

    /// One authentic written operand, evaluated in its original parent horizon.
    pub(crate) fn word_in(&mut self, parent: &CommandTokens, word: &WordExpr) -> bool {
        if !parent.words().contains(word) || !self.word(word) {
            return false;
        }
        self.substitutions(parent, Some(word.source().span))
    }

    fn command(&mut self, tokens: &CommandTokens) -> bool {
        self.select(tokens)
            && tokens.words().iter().all(|word| self.word(word))
            && self.substitutions(tokens, None)
    }

    /// Lexical variable-read obligations only. The shared child inventory
    /// separately authenticates every command substitution's geometry and lookup.
    fn word(&mut self, word: &WordExpr) -> bool {
        match word {
            WordExpr::Literal { .. }
            | WordExpr::BracedLiteral { .. }
            | WordExpr::CommandSubstitution { .. } => true,
            WordExpr::Variable { spelling, .. } => self.read(spelling),
            WordExpr::Template {
                rejected: Some(_), ..
            }
            | WordExpr::Expand { .. }
            | WordExpr::Opaque { .. } => false,
            WordExpr::Template { parts, .. } => parts.iter().all(|part| match part {
                WordPart::Text { .. } | WordPart::CommandSubstitution { .. } => true,
                WordPart::Variable { spelling, .. } => self.read(spelling),
                WordPart::Opaque { .. } => false,
            }),
        }
    }

    fn read(&mut self, spelling: &str) -> bool {
        let config = self.module.native_lexer_config().nested();
        let Ok(Some(reference)) = tcl_lexer::word_parts::whole_var_ref(spelling.as_bytes(), config)
        else {
            return false;
        };
        if reference.index.is_some()
            || tcl_syntax::naming::split_element_ref_bytes(reference.name).is_some()
        {
            return false;
        }
        let Ok(Some(name)) =
            tcl_syntax::naming::variable_reference_root_bytes(spelling.as_bytes(), config)
        else {
            return false;
        };
        if name.is_empty() {
            return false;
        }
        let Ok(name) = std::str::from_utf8(name) else {
            return false;
        };
        self.reads.push(name.to_owned());
        true
    }

    fn substitutions(&mut self, parent: &CommandTokens, within: Option<tcl_lexer::Span>) -> bool {
        let Some(binding) = parent.source_binding.as_ref() else {
            return false;
        };
        let Some(metadata) =
            binding.original_invocation_metadata_for_module(parent, self.module, self.registry)
        else {
            return false;
        };
        let Some(children) = crate::word_subst::checked_original_lifted_calls_with_metadata_context(
            parent,
            self.module.native_lexer_config(),
            self.registry,
            metadata,
        ) else {
            return false;
        };
        children
            .into_iter()
            .filter(|child| {
                within.is_none_or(|span| {
                    span.start() <= child.span.start() && child.span.end() <= span.end()
                })
            })
            .all(|child| {
                child.tokens.as_ref().is_some_and(|tokens| {
                    self.select(tokens) && tokens.words().iter().all(|word| self.word(word))
                })
            })
    }

    fn select(&mut self, tokens: &CommandTokens) -> bool {
        if let Some(calls) = crate::registry_invocation::original_logical_procedure_calls_for_module(
            tokens,
            self.module,
            self.registry,
        ) {
            if calls.iter().any(|call| !call.accepts_arguments()) {
                return false;
            }
            for call in calls {
                let Some(count) = call.argument_count() else {
                    return false;
                };
                self.calls.push((call.id(), count));
            }
            return true;
        }
        self.registry_commands
            && self.invocation(tokens).is_some_and(|invocation| {
                invocation.facts.arity_accepts_frozen_arguments() == Some(true)
                    && matches!(invocation.facts.completion.codes,
                    CompletionCodeDomain::Exact(codes) if codes == [CompletionCode::Ok])
            })
    }

    fn invocation(
        &self,
        tokens: &CommandTokens,
    ) -> Option<crate::registry_invocation::ResolvedStatementInvocation> {
        let metadata = tokens
            .source_binding
            .as_ref()?
            .original_invocation_metadata_for_module(tokens, self.module, self.registry)?;
        crate::registry_invocation::original_logical_operation_invocation_with_metadata_context(
            self.registry,
            metadata,
            tokens,
        )
    }
}

/// Conditional normal-completion model for the Module's original Logical
/// procedure bodies. The complete source owner, selected formal grammar and
/// original point/child receipts are mandatory. Missing or Native-only owners
/// state no completion; physical Native entry consumes its independent proofs.
pub(super) fn procedures_complete(
    module: &Module,
    registry: &CommandRegistry,
    defined: &dyn Fn(&crate::ir::ProcedureId, &crate::ir::ProcedureId) -> bool,
) -> HashMap<crate::ir::ProcedureId, bool> {
    let calls: HashMap<crate::ir::ProcedureId, Vec<(crate::ir::ProcedureId, usize)>> = module
        .procedures
        .iter()
        .filter_map(|(id, procedure)| {
            let bound = crate::registry_invocation::original_procedure_scalar_bindings(
                module, procedure, registry,
            )?;
            if !module.traced_commands.is_empty()
                || module.has_dynamic_trace
                || !module.traced_variables.is_empty()
            {
                return None;
            }
            let mut scan = BodyScan {
                walk: CompletionWalk::for_module(module, registry, true)?,
                bound,
            };
            scan.script(&procedure.body)
                .then_some((*id, scan.walk.calls))
        })
        .collect();
    let mut completes: HashSet<crate::ir::ProcedureId> = HashSet::new();
    loop {
        let before = completes.len();
        for (&qname, callees) in &calls {
            if completes.contains(&qname) {
                continue;
            }
            if callees.iter().all(|(callee, count)| {
                completes.contains(callee)
                    && !module.procedures.get(callee).is_none_or(|procedure| {
                        module
                            .redefined_procedures
                            .contains(&procedure.qualified_name)
                    })
                    && defined(callee, &qname)
                    && module
                        .procedures
                        .get(callee)
                        .and_then(|procedure| {
                            crate::registry_invocation::original_procedure_formal_count_shape(
                                module, procedure, registry,
                            )
                        })
                        .is_some_and(|shape| shape.accepts(*count))
            }) {
                completes.insert(qname);
            }
        }
        if completes.len() == before {
            break;
        }
    }
    module
        .procedures
        .keys()
        .map(|id| (*id, completes.contains(id)))
        .collect()
}

/// Straight-line local scalar bindings, independent of any Native activation.
struct BodyScan<'w> {
    walk: CompletionWalk<'w>,
    bound: HashSet<String>,
}

impl BodyScan<'_> {
    fn script(&mut self, script: &Script) -> bool {
        script.statements.iter().all(|statement| {
            script
                .retained_source_tokens_for_statement(statement)
                .is_some_and(|tokens| self.statement(statement, tokens))
        })
    }

    fn statement(&mut self, statement: &Statement, tokens: &CommandTokens) -> bool {
        if statement.synthetic_marker().is_some() {
            return false;
        }
        match statement {
            Statement::AssignConst { name, .. } => self.assign(name, tokens, None),
            Statement::AssignValue { name, .. } => {
                let [_, _, value] = tokens.words() else {
                    return false;
                };
                self.assign(name, tokens, Some(value))
            }
            Statement::Call {
                foreach_groups: None,
                ..
            } => self.reading(|walk| walk.command(tokens)),
            Statement::Return {
                expr: None,
                value_word,
                value,
                ..
            } => {
                let Some(invocation) = self.walk.invocation(tokens) else {
                    return false;
                };
                if invocation.facts.operation
                    != tcl_registry::SemanticOperationId::StructuredLowering(
                        tcl_registry::hooks::LoweringHookId::Return,
                    )
                    || invocation.facts.arity_accepts_frozen_arguments() != Some(true)
                    || invocation.effective.words.len() != 1 + usize::from(value.is_some())
                {
                    return false;
                }
                match value_word {
                    Some(word) => self.reading(|walk| walk.word_in(tokens, word)),
                    None => value.is_none() && self.walk.substitutions(tokens, None),
                }
            }
            _ => false,
        }
    }

    fn assign(&mut self, name: &str, tokens: &CommandTokens, value: Option<&WordExpr>) -> bool {
        let Some(invocation) = self.walk.invocation(tokens) else {
            return false;
        };
        if invocation.facts.operation
            != tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Set,
            )
            || invocation.facts.arity_accepts_frozen_arguments() != Some(true)
            || invocation.effective.words.len() != 3
            || invocation.argument_literal(0).as_deref() != Some(name)
            || tcl_syntax::naming::split_element_ref_bytes(name.as_bytes()).is_some()
            || tcl_syntax::naming::is_qualified(name.as_bytes())
            || name.is_empty()
            || value.is_some_and(|value| !self.reading(|walk| walk.word_in(tokens, value)))
            || (value.is_none() && !self.walk.substitutions(tokens, None))
        {
            return false;
        }
        self.bound.insert(name.to_owned());
        true
    }

    fn reading(&mut self, evaluate: impl FnOnce(&mut CompletionWalk<'_>) -> bool) -> bool {
        let first = self.walk.reads.len();
        evaluate(&mut self.walk)
            && self.walk.reads[first..]
                .iter()
                .all(|name| self.bound.contains(name))
    }
}

#[cfg(test)]
pub(super) mod tests {
    //! The logical-source fixture other modules' unit tests build on; its
    //! own tests moved to `tcl-compiler-it` (item 264a).

    use crate::compilation_unit::{CompilationUnit, UnitBuildOptions};

    pub(crate) fn logical_unit(
        source: &str,
        dialect: &str,
    ) -> (
        std::sync::Arc<tcl_registry::model::ContextRegistry>,
        CompilationUnit,
    ) {
        // Explicit conditional source model; this fixture grants no native
        // worker, actual entry, normal completion or executable replacement.
        let environment = tcl_registry::model::ingress::resolve_environment(dialect);
        let selected = environment.analyser_profile();
        let mut profile = tcl_dialect::DialectProfile::projected_from_point(
            "logical-procedure-completion-control",
            &[],
            "Logical procedure completion control",
            tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_79),
        );
        profile.runtime_base = selected.runtime_base;
        profile.grammar = selected.grammar;
        let profile = profile.intern();
        let context = environment.default_context_registry();
        let registry = context.commands();
        let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
        let input = crate::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::clone(&context),
            config,
        );
        assert!(input.has_logical_source_name_context());
        let declared = crate::analyser::utils::document_declared_surface(source, None, dialect);
        let entry = crate::command_binding::SourceAnalysisEntry {
            logical_source_input: Some(input.clone()),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..Default::default()
        };
        let unit = CompilationUnit::build_with_source_entry(
            source,
            UnitBuildOptions {
                registry,
                defer_top_level: false,
                config,
                dialect: Some(profile),
                external_call_sites: None,
                declared_commands: Some(&declared),
            },
            &entry,
        );
        (context, unit)
    }
}
