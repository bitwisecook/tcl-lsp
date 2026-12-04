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

//! Compatibility CFG projection of shared evaluated-body completion plans.

use super::CfgBuilder;
use tcl_binding::command_binding::cfg::Terminator;
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir::Script;
use tcl_binding::command_binding::ir::Statement;
use tcl_binding::command_binding::ir::SyntheticMarker;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::execution_region::{
    EvaluatedBodyRegion, RegionRepetition, RegionSelection, RegionTarget,
};
use tcl_source::words::SourceSite;
use tcl_source::words::WordExpr;

#[derive(Clone, Copy)]
struct DictionaryPhase<'a> {
    statement: &'a Statement,
    region: &'a EvaluatedBodyRegion,
    exit: &'a str,
    write_error: &'a str,
}

impl CfgBuilder<'_> {
    pub(super) fn evaluated_body_region(statement: &Statement) -> Option<&EvaluatedBodyRegion> {
        match statement {
            Statement::Call {
                tokens: Some(tokens),
                ..
            }
            | Statement::Barrier {
                tokens: Some(tokens),
                ..
            } => tokens.evaluated_body(),
            _ => None,
        }
    }

    pub(super) fn lower_evaluated_body(
        &mut self,
        statement: &Statement,
        region: &EvaluatedBodyRegion,
        current: &str,
    ) -> String {
        if region.scope.is_some() {
            return self.lower_dictionary_scope(statement, region, current);
        }
        if region.possible_bodies.is_some() {
            return self.lower_possible_bodies(statement, region, current);
        }
        // Substitution happens once, before selection. The residual wrapper
        // boundary has separate effects and does not evaluate these words again.
        self.push_plain_statement(
            current,
            &Self::region_boundary(statement, SyntheticMarker::EvaluatedArguments),
        );
        let exit = self.new_block("evaluated_body_end");
        if region.selection == RegionSelection::Never {
            self.ensure_goto(current, &exit, Some(region.source.span));
            self.push_plain_statement(
                &exit,
                &Self::region_boundary(statement, SyntheticMarker::EvaluatedWrapper),
            );
            return exit;
        }
        let entries: Vec<String> = region
            .phases
            .iter()
            .map(|_| self.new_block("evaluated_body_phase"))
            .collect();
        self.ensure_goto(current, &entries[0], Some(region.source.span));
        if region.selection == RegionSelection::MaySkip {
            self.analysis_edges.push((current.to_owned(), exit.clone()));
        }
        for (index, phase) in region.phases.iter().enumerate() {
            let normal = Self::region_target(phase.normal, &entries, &exit);
            let abrupt = Self::region_target(phase.abrupt, &entries, &exit);
            self.lower_region_phase(&phase.script, &entries[index], normal, abrupt);
        }
        self.push_plain_statement(
            &exit,
            &Self::region_boundary(statement, SyntheticMarker::EvaluatedWrapper),
        );
        if region.repetition == RegionRepetition::MayRepeat {
            self.analysis_edges.push((exit.clone(), entries[0].clone()));
        }
        exit
    }

    fn lower_possible_bodies(
        &mut self,
        statement: &Statement,
        region: &EvaluatedBodyRegion,
        current: &str,
    ) -> String {
        use tcl_registry::native_compilation::PossibleBodyTopology;
        let selected = region
            .possible_bodies
            .as_ref()
            .expect("selected possible body region");
        self.push_plain_statement(
            current,
            &Self::region_boundary(statement, SyntheticMarker::EvaluatedArguments),
        );
        let exit = self.new_block("possible_body_end");
        let entries: Vec<_> = region
            .phases
            .iter()
            .map(|_| self.new_block("possible_body_entry"))
            .collect();
        // The converged handler may decline body entry, and selection may fail
        // before any body effect. Neither path fabricates an entered script.
        self.analysis_edges.push((current.to_owned(), exit.clone()));
        match &selected.topology {
            PossibleBodyTopology::Captured(_) => {
                self.ensure_goto(current, &entries[0], Some(region.source.span));
                self.lower_region_phase(
                    &region.phases[0].script,
                    &entries[0],
                    Some(&exit),
                    Some(&exit),
                );
            }
            PossibleBodyTopology::Sequence(arguments) => {
                self.lower_possible_sequence(region, arguments, &entries, current, &exit);
            }
            PossibleBodyTopology::Alternatives(arguments) => {
                for argument in arguments {
                    if let Some(index) = selected
                        .arguments
                        .iter()
                        .position(|candidate| candidate == argument)
                    {
                        self.analysis_edges
                            .push((current.to_owned(), entries[index].clone()));
                        self.lower_region_phase(
                            &region.phases[index].script,
                            &entries[index],
                            Some(&exit),
                            None,
                        );
                    }
                }
                self.ensure_goto(current, &exit, Some(region.source.span));
            }
            PossibleBodyTopology::Conditional(branches) => {
                self.lower_possible_conditional(
                    statement, region, branches, &entries, current, &exit,
                );
            }
            PossibleBodyTopology::CaseAlternatives(operands) => {
                for (index, entry) in entries.iter().enumerate().take(operands.len()) {
                    self.analysis_edges
                        .push((current.to_owned(), entry.clone()));
                    self.lower_region_phase(&region.phases[index].script, entry, Some(&exit), None);
                }
                self.ensure_goto(current, &exit, Some(region.source.span));
            }
            PossibleBodyTopology::Loop {
                initial,
                repeated,
                continued,
            } => {
                let header = self.new_block("possible_body_loop");
                self.lower_possible_sequence(region, initial, &entries, current, &header);
                self.analysis_edges.push((header.clone(), exit.clone()));
                let continuation = continued
                    .first()
                    .and_then(|argument| {
                        selected
                            .arguments
                            .iter()
                            .position(|candidate| candidate == argument)
                    })
                    .map_or(&header, |index| &entries[index]);
                self.loop_stack
                    .push((exit.clone(), Some(continuation.clone())));
                self.lower_possible_sequence(region, repeated, &entries, &header, &header);
                self.loop_stack.pop();
            }
        }
        self.push_plain_statement(
            &exit,
            &Self::region_boundary(statement, SyntheticMarker::EvaluatedWrapper),
        );
        exit
    }

    fn lower_possible_conditional(
        &mut self,
        statement: &Statement,
        region: &EvaluatedBodyRegion,
        branches: &[(Option<usize>, usize)],
        entries: &[String],
        entry: &str,
        exit: &str,
    ) {
        let selected = region
            .possible_bodies
            .as_ref()
            .expect("possible conditional");
        let mut dispatch = entry.to_owned();
        let site = statement.tokens().and_then(|tokens| {
            let source = tokens.source_binding()?;
            let target = source.proved_handler_target()?;
            Some(tcl_binding::command_binding::ir::CommandBindingSite {
                span: statement.span(),
                binding: tcl_runtime_api::CommandBindingIdentity::in_rooted_namespace(
                    &source.lookup_namespace,
                    tokens.argv_texts.first()?.clone(),
                    target.command.clone(),
                ),
                known_namespaces: Some(source.known_namespaces.clone()),
                variable_frame: Some(source.variable_frame.clone()),
                variable_context: Some(std::sync::Arc::clone(&source.variable_context)),
                existing_namespace_cells: Some(source.existing_namespace_cells.clone()),
                source_tokens: Some(Box::new(tokens.clone())),
                shape: tokens_invocation_shape(self.registry, tokens),
            })
        });
        for &(condition, body) in branches {
            let Some(index) = selected
                .arguments
                .iter()
                .position(|argument| *argument == body)
            else {
                continue;
            };
            let body_entry = &entries[index];
            if let Some(argument) = condition {
                let next = self.new_block("possible_if_next");
                let expression = selected
                    .conditions
                    .iter()
                    .find(|condition| condition.argument == argument);
                if let Some(condition) = expression
                    && let Some(expression) = &condition.expression
                {
                    self.retain_condition_binding(site.as_ref(), &dispatch);
                    let true_target = self.bid(body_entry);
                    let false_target = self.bid(&next);
                    self.set_terminator(
                        &dispatch,
                        Terminator::Branch {
                            condition: expression.clone(),
                            true_target,
                            false_target,
                            span: Some(condition.source.span),
                            condition_base: condition.expression_base,
                        },
                    );
                } else {
                    // Dynamic expression values preserve both possible selections
                    // without attributing invented AST reads or constant branches.
                    self.analysis_edges
                        .push((dispatch.clone(), body_entry.clone()));
                    self.ensure_goto(&dispatch, &next, Some(region.source.span));
                }
                self.lower_region_phase(&region.phases[index].script, body_entry, Some(exit), None);
                dispatch = next;
            } else {
                self.ensure_goto(&dispatch, body_entry, Some(region.source.span));
                self.lower_region_phase(&region.phases[index].script, body_entry, Some(exit), None);
                return;
            }
        }
        self.ensure_goto(&dispatch, exit, Some(region.source.span));
    }

    fn lower_possible_sequence(
        &mut self,
        region: &EvaluatedBodyRegion,
        arguments: &[usize],
        entries: &[String],
        entry: &str,
        exit: &str,
    ) {
        let selected = region.possible_bodies.as_ref().expect("possible topology");
        let indices: Vec<_> = arguments
            .iter()
            .filter_map(|argument| {
                selected
                    .arguments
                    .iter()
                    .position(|candidate| candidate == argument)
            })
            .collect();
        self.ensure_goto(
            entry,
            indices.first().map_or(exit, |index| &entries[*index]),
            Some(region.source.span),
        );
        for (position, &index) in indices.iter().enumerate() {
            let next = indices
                .get(position + 1)
                .map_or(exit, |next| &entries[*next]);
            self.lower_region_phase(
                &region.phases[index].script,
                &entries[index],
                Some(next),
                None,
            );
        }
    }

    fn lower_dictionary_scope(
        &mut self,
        statement: &Statement,
        region: &EvaluatedBodyRegion,
        current: &str,
    ) -> String {
        use tcl_registry::completion::CompletionCode;
        use tcl_registry::completion_route::InvocationCompletionRoute as Route;
        self.push_plain_statement(
            current,
            &Self::region_boundary(statement, SyntheticMarker::EvaluatedArguments),
        );
        let entry = self.new_block("dictionary_scope_entry");
        let exit = self.new_block("dictionary_scope_end");
        let entry_error = self.new_block("dictionary_scope_entry_error");
        self.set_terminator(
            &entry_error,
            Terminator::Complete {
                route: Route::Tcl(CompletionCode::Error),
                span: Some(region.source.span),
            },
        );
        let write_error = self.new_block("dictionary_scope_write_error");
        let failure = region
            .scope
            .as_ref()
            .expect("scope")
            .plan
            .writeback_failure_route();
        if failure.normal_possible() {
            self.ensure_goto(&write_error, &exit, Some(region.source.span));
        } else {
            self.set_terminator(
                &write_error,
                Terminator::Complete {
                    route: failure,
                    span: Some(region.source.span),
                },
            );
        }
        let scope = DictionaryPhase {
            statement,
            region,
            exit: &exit,
            write_error: &write_error,
        };
        let normal = self.dictionary_completion_target(scope, Route::Tcl(CompletionCode::Ok));
        let abrupt = self.dictionary_completion_target(scope, Route::UnknownAbrupt);
        self.ensure_goto(current, &entry, Some(region.source.span));
        self.push_plain_statement(
            &entry,
            &Self::region_boundary(statement, SyntheticMarker::DictionaryScopeEntry),
        );
        self.exception_edges.push((entry.clone(), entry_error));
        self.lower_region_phase_with_scope(
            &region.phases[0].script,
            &entry,
            Some(&normal),
            Some(&abrupt),
            Some(scope),
        );
        exit
    }

    fn dictionary_completion_target(
        &mut self,
        scope: DictionaryPhase<'_>,
        route: tcl_registry::completion_route::InvocationCompletionRoute,
    ) -> String {
        use tcl_registry::completion_route::InvocationCompletionRoute as Route;
        let target = self.new_block("dictionary_scope_writeback");
        self.push_plain_statement(
            &target,
            &Self::region_boundary(
                scope.statement,
                SyntheticMarker::DictionaryScopeWriteback(route),
            ),
        );
        self.exception_edges
            .push((target.clone(), scope.write_error.to_owned()));
        let route = scope
            .region
            .scope
            .as_ref()
            .unwrap()
            .plan
            .completion_after_writeback(route);
        if route.normal_possible() {
            if route.abrupt_possible() {
                self.analysis_edges
                    .push((target.clone(), scope.exit.to_owned()));
                self.set_terminator(
                    &target,
                    Terminator::Complete {
                        route: Route::UnknownAbrupt,
                        span: Some(scope.region.source.span),
                    },
                );
            } else {
                self.ensure_goto(&target, scope.exit, Some(scope.region.source.span));
            }
        } else {
            self.set_terminator(
                &target,
                Terminator::Complete {
                    route,
                    span: Some(scope.region.source.span),
                },
            );
        }
        target
    }

    fn region_boundary(statement: &Statement, marker: SyntheticMarker) -> Statement {
        let mut boundary = statement.clone();
        match &mut boundary {
            Statement::Call {
                tokens: Some(tokens),
                defs,
                ..
            } => {
                tokens.synthetic = Some(marker);
                if marker == SyntheticMarker::EvaluatedArguments {
                    defs.clear();
                }
            }
            Statement::Barrier {
                tokens: Some(tokens),
                ..
            } => tokens.synthetic = Some(marker),
            _ => unreachable!("evaluated regions require original invocation tokens"),
        }
        boundary
    }

    fn region_target<'a>(
        target: RegionTarget,
        entries: &'a [String],
        exit: &'a str,
    ) -> Option<&'a str> {
        match target {
            RegionTarget::Phase(index) => entries.get(index).map(String::as_str),
            RegionTarget::Exit => Some(exit),
            RegionTarget::Propagate => None,
        }
    }

    fn captured_return_payload(
        terminator: &Terminator,
        fallback_span: tcl_lexer::Span,
    ) -> Option<Statement> {
        let Terminator::Return {
            span,
            value,
            value_word,
            braced,
            tokens: original_tokens,
            ..
        } = terminator
        else {
            return None;
        };
        let value = value.as_ref()?;
        let span = span.unwrap_or(fallback_span);
        let mut tokens = original_tokens
            .as_deref()
            .cloned()
            .unwrap_or_else(|| CommandTokens::marker(SyntheticMarker::EvaluatedArguments));
        tokens.synthetic = Some(SyntheticMarker::EvaluatedArguments);
        if original_tokens.is_none() {
            Self::fill_lossy_return_payload(&mut tokens, value, value_word.as_ref(), *braced, span);
        }
        Some(Statement::Call {
            span,
            command: "return".into(),
            canonical_command: None,
            args: vec![value.clone()],
            defs: Vec::new(),
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: Some(tokens),
            foreach_groups: None,
        })
    }

    fn fill_lossy_return_payload(
        tokens: &mut CommandTokens,
        value: &str,
        value_word: Option<&WordExpr>,
        braced: bool,
        span: tcl_lexer::Span,
    ) {
        tokens.argv_texts = vec!["return".into(), value.to_owned()];
        tokens.argv = vec![span, value_word.map_or(span, |word| word.source().span)];
        tokens.argv_kinds = vec![
            tcl_lexer::TokenType::Esc,
            if braced {
                tcl_lexer::TokenType::Str
            } else {
                tcl_lexer::TokenType::Esc
            },
        ];
        tokens.single_token_word = vec![true, braced];
        tokens.word_exprs = vec![
            WordExpr::Literal {
                text: "return".into(),
                source: SourceSite::opaque(span),
            },
            value_word.cloned().unwrap_or_else(|| WordExpr::Opaque {
                text: value.to_owned(),
                source: SourceSite::opaque(span),
                reason: tcl_source::words::WordOpacity::LossySnapshot,
            }),
        ];
    }

    fn region_process_exit_block(&self, name: &str) -> bool {
        self.blocks.get(name).is_some_and(|block| {
            matches!(
                block.terminator,
                Some(Terminator::Complete {
                    route: tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit,
                    ..
                })
            )
        })
    }

    // Conditional completion routing is confined to faithful analytical
    // regions. Original literal words and a closed declaration lookup can
    // describe terminal control flow without proving physical completion.
    fn region_statement_exits_process(&self, statement: &Statement) -> bool {
        if self
            .command_classes
            .exits_process(statement, &self.embedded_head_resolver())
        {
            return true;
        }
        if self.plain_command_dispatch || !self.faithful_exceptions {
            return false;
        }
        let Some(tokens) = statement.tokens() else {
            return false;
        };
        let config = tokens.native_lexer_config(self.config);
        let rules = tcl_syntax::word_rules::WordValueRules::from_config(&config);
        if tokens.words().iter().any(|word| {
            !matches!(
                tcl_binding::registry_invocation::effective_invocation_word(
                    word,
                    config.escapes,
                    rules
                ),
                tcl_binding::registry_invocation::EffectiveInvocationWord::Literal(_)
            )
        }) {
            return false;
        }
        self.command_classes
            .logical_structured_invocation(tokens)
            .is_some_and(|invocation| {
                matches!(
                    invocation.conditional_completion_route(self.registry),
                    tcl_registry::completion_route::InvocationCompletionRoute::ProcessExit
                )
            })
    }

    fn region_completion_blocks(&self, before: &str, before_blocks: usize) -> Vec<String> {
        let intercepted: std::collections::HashSet<String> = self
            .totally_intercepted(
                &|id| {
                    id == self.bid(before)
                        || usize::try_from(id.0).is_ok_and(|index| index >= before_blocks)
                },
                true,
            )
            .into_iter()
            .map(str::to_owned)
            .collect();
        let captured: Vec<String> = self
            .block_ids
            .iter()
            .filter_map(|(name, id)| {
                ((name == before
                    || usize::try_from(id.0).is_ok_and(|index| index >= before_blocks))
                    && !intercepted.contains(name.as_str())
                    && self.blocks.get(name.as_str()).is_some_and(|block| {
                        matches!(
                            block.terminator,
                            Some(Terminator::Return { .. } | Terminator::Complete { .. })
                        )
                    }))
                .then_some(name)
                .filter(|name| !self.region_process_exit_block(name))
                .cloned()
            })
            .collect();
        captured
    }

    fn capture_region_returns(
        &mut self,
        before: &str,
        before_blocks: usize,
        target: &str,
        span: tcl_lexer::Span,
        scope: Option<DictionaryPhase<'_>>,
    ) {
        let captured = self.region_completion_blocks(before, before_blocks);
        for name in captured {
            let selected_target = scope.map(|scope| {
                let route = match self.blocks[&name].terminator.as_ref().unwrap() {
                    Terminator::Complete { route, .. } => *route,
                    Terminator::Return { tokens, .. } => tokens.as_deref().and_then(|tokens| self.command_classes.resolved_tokens(tokens)).map_or(tcl_registry::completion_route::InvocationCompletionRoute::UnknownAbrupt, |invocation| invocation.completion_route(self.registry)),
                    _ => unreachable!("completion block selected by shared owner"),
                };
                self.dictionary_completion_target(scope, route)
            });
            let target_id = self.bid(selected_target.as_deref().unwrap_or(target));
            if let Some(payload) = self.blocks[&name]
                .terminator
                .as_ref()
                .and_then(|terminator| Self::captured_return_payload(terminator, span))
            {
                let previous = self
                    .terminator_sources
                    .get(&self.bid(&name))
                    .cloned()
                    .flatten();
                let source = std::mem::replace(&mut self.current_source, previous);
                self.push_statement(&name, payload);
                self.current_source = source;
            }
            self.set_terminator(
                &name,
                Terminator::Goto {
                    target: target_id,
                    span: Some(span),
                },
            );
        }
    }

    pub(super) fn lower_region_phase(
        &mut self,
        script: &Script,
        entry: &str,
        normal: Option<&str>,
        abrupt: Option<&str>,
    ) {
        self.lower_region_phase_with_scope(script, entry, normal, abrupt, None);
    }

    fn capture_phase_failure_edges(
        &mut self,
        before_blocks: usize,
        target: &str,
        tail: Option<&str>,
    ) {
        let failure_blocks: Vec<_> = self
            .block_ids
            .iter()
            .filter(|(name, id)| {
                usize::try_from(id.0).is_ok_and(|index| index >= before_blocks)
                    && !self.region_process_exit_block(name)
            })
            .map(|(name, _)| name.clone())
            .collect();
        self.exception_edges.extend(
            failure_blocks
                .into_iter()
                .map(|name| (name, target.to_owned())),
        );
        if let Some(tail) = tail {
            self.exception_edges
                .push((tail.to_owned(), target.to_owned()));
        }
    }

    fn lower_region_phase_with_scope(
        &mut self,
        script: &Script,
        entry: &str,
        normal: Option<&str>,
        abrupt: Option<&str>,
        scope: Option<DictionaryPhase<'_>>,
    ) {
        let previous_source =
            std::mem::replace(&mut self.current_source, script.executed_source.clone());
        if script.facts.native_compilation_failure.is_some() {
            self.lower_script(script, entry);
            if let Some(target) = abrupt {
                self.capture_region_returns(
                    entry,
                    self.block_ids.len(),
                    target,
                    script
                        .statements
                        .first()
                        .map_or(tcl_lexer::Span::new(0, 0), Statement::span),
                    scope,
                );
            }
            self.current_source = previous_source;
            return;
        }
        self.command_binding_sites
            .extend(script.command_binding_sites.iter().cloned());
        self.procedure_binding_requirements
            .extend(script.procedure_binding_requirements.iter().cloned());
        let outer_throws = self.throw_blocks.take();
        self.throw_blocks = Some(Vec::new());
        let outer_loops = abrupt.map(|_| std::mem::take(&mut self.loop_stack));
        let mut current = Some(entry.to_owned());
        for statement in &script.statements {
            let Some(before) = current.take() else { break };
            let process_exit = self.region_statement_exits_process(statement);
            // A failure can occur before an operation commits or after a trace
            // observes its writes. Keep both states instead of inventing defs.
            if let Some(target) = abrupt.filter(|_| !process_exit) {
                self.exception_edges
                    .push((before.clone(), target.to_owned()));
            }
            let before_blocks = self.block_ids.len();
            let mut one = Script::from_statements(vec![statement.clone()]);
            one.executed_source.clone_from(&script.executed_source);
            one.facts
                .implicit_math_invocations
                .clone_from(&script.facts.implicit_math_invocations);
            one.facts
                .expression_preparations
                .clone_from(&script.facts.expression_preparations);
            let tail = self.lower_script(&one, &before);
            let terminal = self.last_terminal_block.take();
            if let Some(target) = abrupt.filter(|_| !process_exit) {
                self.capture_phase_failure_edges(before_blocks, target, tail.as_deref());
                // A captured Tcl completion is not a procedure exit. Preserve
                // the value's uses as a statement, then route its completion to
                // the same handler as failures. A real process exit stays final.
                self.capture_region_returns(
                    &before,
                    before_blocks,
                    target,
                    statement.span(),
                    scope,
                );
            }
            if terminal.is_some() {
                current = None;
            } else if let Some(tail) = tail {
                let next = self.new_block("evaluated_body_step");
                self.ensure_goto(&tail, &next, Some(statement.span()));
                current = Some(next);
            }
        }
        if let (Some(tail), Some(target)) = (current, normal) {
            self.ensure_goto(&tail, target, None);
        }
        let throws = self.throw_blocks.take().unwrap_or_default();
        self.throw_blocks = outer_throws;
        if let Some(loops) = outer_loops {
            self.loop_stack = loops;
        }
        if abrupt.is_none()
            && let Some(outer) = &mut self.throw_blocks
        {
            outer.extend(throws.iter().cloned());
        }
        if let Some(target) = abrupt {
            self.total_interceptors.insert(target.to_owned());
            let throws: Vec<_> = throws
                .into_iter()
                .filter(|from| !self.region_process_exit_block(from))
                .collect();
            self.exception_edges
                .extend(throws.into_iter().map(|from| (from, target.to_owned())));
        }
        self.current_source = previous_source;
    }
}

/// The words after the command of `tokens`, as the registry's release reads
/// them when it compiles the invocation: a word is known only where it is one
/// literal token.
fn tokens_invocation_shape(
    registry: tcl_registry::facts::FactView<'_>,
    tokens: &CommandTokens,
) -> tcl_registry::release_compilation::InvocationShape {
    let release = registry
        .profile()
        .map_or(tcl_dialect::TclVersion::V9_0, |profile| {
            profile.vm_runtime_version
        });
    let args = tokens.argv_texts.get(1..).unwrap_or_default();
    tcl_registry::release_compilation::InvocationShape::of(release, args, |index| {
        tokens
            .single_token_word
            .get(index + 1)
            .copied()
            .unwrap_or(false)
            && tokens.argv_kinds.get(index + 1).is_some_and(|kind| {
                matches!(kind, tcl_lexer::TokenType::Str | tcl_lexer::TokenType::Esc)
            })
    })
}
