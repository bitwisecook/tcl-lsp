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

//! What object a receiver holds when only the document's own text says so
//! (#2609): `[[C make] m]`, `[[$o next] m]`, `set b [oo::copy $a]; $b m`.
//!
//! Every assignment of a variable in its frame must name an object. A
//! method call's result is typed from the method's own
//! `return`s when every one makes an instance of the same known class. A
//! call on a known receiver whose result stays unknown is still not a
//! computed command name, so W307 does not apply to it.

use super::W307FunctionRange;
use super::computed_command_names::w307_function_at;
use super::declared_receiver::DeclaredClasses;
use super::factory_objects::{
    original_source_facts, original_source_return_operand, statement_assignments,
};
use crate::analyser::class_hierarchy::ClassHierarchy;
use crate::analyser::state::{Analyser, CmdCommandSite, DispatchReceiver, VarCommandSite};
use tcl_binding::command_binding::cfg::Terminator;
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::registry_invocation::advisory_return_values_in_context;
use tcl_ir::MethodKind;
use tcl_model::class_members::MemberSide;
use tcl_registry::{MethodDispatchKind, ObjectDispatchTransition, StateTransition, Traits};
use tcl_source::words::WordExpr;
use tcl_unit::api::CompilationUnit;

/// A value known to be an object, with its class when that is known too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DeclaredObject {
    Of(String),
    Unclassed,
}

impl DeclaredObject {
    pub(super) fn class(&self) -> Option<&str> {
        match self {
            Self::Of(class) => Some(class),
            Self::Unclassed => None,
        }
    }
}

/// The document a receiver is followed through.
#[derive(Clone, Copy)]
pub(super) struct DeclaredFlow<'a> {
    pub(super) cu: &'a CompilationUnit,
    pub(super) functions: &'a [W307FunctionRange<'a>],
    pub(super) hierarchy: Option<&'a ClassHierarchy>,
    pub(super) classes: &'a DeclaredClasses,
}

/// Assignments and calls followed before giving up, which also ends a
/// variable copied from itself.
const MAX_STEPS: u8 = 8;

impl Analyser {
    /// The object a `$var method` receiver holds at its call.
    pub(super) fn declared_receiver(
        &self,
        site: &VarCommandSite,
        flow: DeclaredFlow<'_>,
    ) -> Option<DeclaredObject> {
        if site.receiver != DispatchReceiver::Variable {
            return None;
        }
        self.declared_variable(&site.var_name, site.cmd_span.start(), flow, MAX_STEPS)
    }

    /// The object a `[cmd …] method` receiver returns.
    pub(super) fn declared_call_result(
        &self,
        tokens: &CommandTokens,
        flow: DeclaredFlow<'_>,
    ) -> Option<DeclaredObject> {
        self.declared_call(tokens, 0, flow, MAX_STEPS)
    }

    /// Whether the site's head is `{*}[cmd …]` and `cmd` builds or wraps a
    /// command prefix, so the spliced words call a known target.
    pub(super) fn expanded_head_builds_prefix(
        &self,
        site: &CmdCommandSite,
        head: &str,
        args: &[&str],
    ) -> bool {
        site.head_expanded
            && self.registry.as_deref().is_some_and(|registry| {
                registry.call_traits(head, args).intersects(
                    Traits::BUILDS_COMMAND_PREFIX
                        | Traits::BUILDS_SELF_METHOD_PREFIX
                        | Traits::WRAPS_COMMAND_PREFIX,
                )
            })
    }

    fn declared_variable(
        &self,
        name: &str,
        off: u32,
        flow: DeclaredFlow<'_>,
        steps: u8,
    ) -> Option<DeclaredObject> {
        let unit = w307_function_at(flow.functions, off)?;
        let steps = steps.checked_sub(1)?;
        let context = self.analysis_context();
        let facts = context.commands().facts();
        let module = &flow.cu.ir_module;
        let mut known: Option<DeclaredObject> = None;
        for statement in unit.cfg.blocks.values().flat_map(|block| &block.statements) {
            let assigned: Vec<_> =
                statement_assignments((module, &context), statement, self.lexer_config())
                    .into_iter()
                    .filter(|assignment| assignment.name == name)
                    .collect();
            if assigned.is_empty() {
                if tcl_lowering::ssa::defs_of_with_registry(statement, Some(facts))
                    .iter()
                    .any(|written| written == name)
                {
                    return None;
                }
                continue;
            }
            let span = statement.span();
            let base = unit.abs_span(span).start() - span.start();
            for assignment in assigned {
                let object =
                    self.declared_word(&assignment.value, statement.tokens(), base, flow, steps)?;
                known = Some(match known {
                    Some(previous) if previous != object => DeclaredObject::Unclassed,
                    _ => object,
                });
            }
        }
        // Per-object methods and mixins are not in the class's method table.
        known.map(|object| {
            if self.objdefined_vars.contains(name) {
                DeclaredObject::Unclassed
            } else {
                object
            }
        })
    }

    fn declared_word(
        &self,
        word: &WordExpr,
        parent: Option<&CommandTokens>,
        base: u32,
        flow: DeclaredFlow<'_>,
        steps: u8,
    ) -> Option<DeclaredObject> {
        let commands = tcl_analysis::value_shapes::command_substitution_tokens(
            word,
            parent,
            self.lexer_config(),
        )?;
        let [tokens] = commands.as_slice() else {
            return None;
        };
        self.declared_call(tokens, base, flow, steps)
    }

    /// The object `tokens` returns. `base` turns its spans into document
    /// offsets.
    fn declared_call(
        &self,
        tokens: &CommandTokens,
        base: u32,
        flow: DeclaredFlow<'_>,
        steps: u8,
    ) -> Option<DeclaredObject> {
        let steps = steps.checked_sub(1)?;
        let words = tokens.words();
        if words
            .iter()
            .take(2)
            .any(|word| matches!(word, WordExpr::Expand { .. }))
        {
            return None;
        }
        let (head, selector) = (words.first()?, words.get(1)?);
        let off = head.source().span.start() + base;
        let context = self.analysis_context();
        let facts = context.commands().facts();
        if copies_first_argument(flow.cu, facts, tokens) {
            let source = scalar_reference(selector, self.lexer_config())?;
            return self.declared_variable(&source, off, flow, steps);
        }
        let method = selector.legacy_text();
        if let Some(receiver) = scalar_reference(head, self.lexer_config()) {
            let object = self.declared_variable(&receiver, off, flow, steps)?;
            return Some(self.declared_method_result(
                (object.class(), &method),
                MemberSide::Instance,
                off,
                flow,
            ));
        }
        let class_q = self.declared_class_called_at(off, flow)?;
        if self.class_command_constructs_with(class_q, &method) {
            return Some(DeclaredObject::Of(class_q.to_owned()));
        }
        Some(self.declared_method_result(
            (Some(class_q), &method),
            MemberSide::ClassObject,
            off,
            flow,
        ))
    }

    /// The declared class the command written at `off` names.
    fn declared_class_called_at(&self, off: u32, flow: DeclaredFlow<'_>) -> Option<&str> {
        self.declared_class_at(flow.classes, flow.classes.called_at(off)?, off)
    }

    fn declared_method_result(
        &self,
        (class_q, method): (Option<&str>, &str),
        side: MemberSide,
        off: u32,
        flow: DeclaredFlow<'_>,
    ) -> DeclaredObject {
        class_q
            .and_then(|class_q| {
                let (provider, _) = flow
                    .hierarchy?
                    .dispatch_provider(class_q, method, true, side)?;
                self.returned_class((class_q, provider, method), side, off, flow)
            })
            .map_or(DeclaredObject::Unclassed, DeclaredObject::Of)
    }

    /// The one class every `return` of `provider`'s `method` makes an
    /// instance of: `[Cls new]`, or `[my new]` in a class-side method, where
    /// `my` is the receiving class. A redefined method answers nothing,
    /// because which body runs is not known.
    fn returned_class(
        &self,
        (receiver, provider, method): (&str, &str, &str),
        side: MemberSide,
        off: u32,
        flow: DeclaredFlow<'_>,
    ) -> Option<String> {
        let kind = match side {
            MemberSide::Instance => MethodKind::Method,
            MemberSide::ClassObject => MethodKind::ClassMethod,
        };
        let module = &flow.cu.ir_module;
        let mut bodies = module.methods.iter().filter(|(_, definition)| {
            definition.kind == kind
                && definition.method_name == method
                && tcl_syntax::naming::normalise_qualified_name(&definition.class_name) == provider
        });
        let (id, _) = bodies.next()?;
        if bodies.next().is_some() || module.redefined_methods.contains_key(id) {
            return None;
        }
        let unit = flow.cu.methods.get(id)?;
        let context = self.analysis_context();
        let facts = context.commands().facts();
        let mut returned: Option<String> = None;
        let mut operands: Vec<(WordExpr, Option<&CommandTokens>)> = Vec::new();
        for block in unit.cfg.blocks.values() {
            for tokens in block
                .statements
                .iter()
                .filter_map(|statement| statement.tokens())
            {
                operands.extend(
                    original_source_return_operand(module, facts, tokens)
                        .cloned()
                        .into_iter()
                        .chain(advisory_return_values_in_context(&context, tokens))
                        .map(|word| (word, Some(tokens))),
                );
            }
            if let Some(Terminator::Return {
                value_word, tokens, ..
            }) = &block.terminator
            {
                operands.push((value_word.clone()?, tokens.as_deref()));
            }
        }
        for (word, tokens) in &operands {
            let commands = tcl_analysis::value_shapes::command_substitution_tokens(
                word,
                *tokens,
                self.lexer_config(),
            )?;
            let [call] = commands.as_slice() else {
                return None;
            };
            let head = call.words().first()?;
            let selector = call.words().get(1)?.legacy_text();
            let class_q = if self.undisturbed_method_context_keyword(&head.legacy_text())
                == Some(MethodDispatchKind::SelfDispatch)
            {
                (side == MemberSide::ClassObject).then_some(receiver)?
            } else {
                let class_q =
                    self.declared_class_called_at(unit.abs_span(head.source().span).start(), flow)?;
                // The body runs at the call, so the class must exist by then.
                self.declared_class_at(flow.classes, class_q, off)?
            };
            if !self.class_command_constructs_with(class_q, &selector)
                || returned.as_deref().is_some_and(|known| known != class_q)
            {
                return None;
            }
            returned = Some(class_q.to_owned());
        }
        returned
    }
}

/// The variable a word consisting of one scalar reference names.
fn scalar_reference(word: &WordExpr, config: tcl_lexer::LexerConfig) -> Option<String> {
    let (reference, _) = word.sole_variable_substitution()?;
    tcl_syntax::naming::whole_scalar_variable_reference_name(reference, config).map(str::to_owned)
}

/// Whether the registry says this call returns a copy of its first argument's
/// object.
fn copies_first_argument(
    cu: &CompilationUnit,
    facts: tcl_registry::facts::FactView<'_>,
    tokens: &CommandTokens,
) -> bool {
    original_source_facts(&cu.ir_module, facts, tokens, |invocation| {
        invocation
            .state_transitions
            .declared()
            .is_some_and(|transitions| {
                transitions.facts().iter().any(|fact| {
                    matches!(
                        &fact.transition,
                        StateTransition::ObjectDispatch(ObjectDispatchTransition::Copy {
                            source,
                            ..
                        }) if source.argument_index() == Some(0)
                    )
                })
            })
    })
    .unwrap_or(false)
}
