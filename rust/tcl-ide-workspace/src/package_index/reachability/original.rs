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

//! Conditional package-index paths from genuine original source schemas.

use super::{AfterIf, Condition, Conditions, Guard, OriginalScript, Reached};
use tcl_binding::registry_invocation::source_structure::{
    OriginalPackageIndexAdvertisement, OriginalPackageIndexControl,
    OriginalPackageIndexSourceSurvey, OriginalRegistrySource, OriginalRegistryWords,
};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_registry::facts::FactView;
use tcl_registry::{ArgRole, Traits};

pub(super) fn scan(
    source: &str,
    analysis: &AnalysisResult,
    registry: FactView<'_>,
    config: LexerConfig,
    visit: &mut dyn FnMut(Reached<'_>),
) -> Option<()> {
    scan_disposition(source, analysis, registry, config, visit).map(|_| ())
}

pub(super) fn scan_disposition(
    source: &str,
    analysis: &AnalysisResult,
    registry: FactView<'_>,
    config: LexerConfig,
    visit: &mut dyn FnMut(Reached<'_>),
) -> Option<super::OriginalSourceSurveyDisposition> {
    // naming.package.original-reachability-source-controls
    // docs/design/analysis/name-resolution-proofs/original-package-reachability-source-controls.md
    let image = SourceImage::document(source);
    if analysis.body_lexer_config != Some(config)
        || !analysis.matches_original_source_image(&image, config)
        || analysis.resolved_registry()?.snapshot().semantic_key()
            != registry.snapshot().semantic_key()
    {
        return None;
    }
    let context = analysis.resolved_input.as_ref()?.context_registry();
    let end = u32::try_from(source.len()).ok()?;
    let mut walker = Walker {
        source,
        analysis: Some(analysis),
        survey: None,
        image: image.clone(),
        registry,
        context: &context,
        config,
        visit,
        complete: true,
        syntax_only: false,
    };
    let after = walker.script(Span::new(0, end), &Conditions::default(), 0);
    Some(match (walker.complete, after) {
        (true, Some(conditions)) => super::OriginalSourceSurveyDisposition::Complete(conditions),
        (true, None) => super::OriginalSourceSurveyDisposition::Stopped,
        (false, after) => super::OriginalSourceSurveyDisposition::Incomplete(
            after.unwrap_or_default().with(Condition::Undecidable),
        ),
    })
}

pub(super) fn scan_survey(
    source: &str,
    registry: FactView<'_>,
    config: LexerConfig,
    visit: &mut dyn FnMut(Reached<'_>),
) -> Option<super::OriginalSourceSurveyDisposition> {
    let survey = tcl_diagnostics::analyser::registry_context::capture_package_index_survey(
        source, registry, config,
    );
    let context = survey.editing_input().context_registry();
    let end = u32::try_from(source.len()).ok()?;
    let mut walker = Walker {
        source,
        analysis: None,
        survey: Some(&survey),
        image: survey.source_image().clone(),
        registry,
        context: &context,
        config,
        visit,
        complete: true,
        syntax_only: false,
    };
    let after = walker.script(Span::new(0, end), &Conditions::default(), 0);
    Some(match (walker.complete, after) {
        (true, Some(conditions)) => super::OriginalSourceSurveyDisposition::Complete(conditions),
        (true, None) => super::OriginalSourceSurveyDisposition::Stopped,
        (false, after) => super::OriginalSourceSurveyDisposition::Incomplete(
            after.unwrap_or_default().with(Condition::Undecidable),
        ),
    })
}

struct ControlAdmission {
    lookup_closed: bool,
    roles_complete: bool,
}

struct Control {
    words: OriginalRegistryWords,
    traits: Traits,
    chain: bool,
    registration: bool,
    stops: bool,
    admission: ControlAdmission,
    original: tcl_lexer::NativeScriptCommandWords,
    package_index: Option<OriginalPackageIndexControl>,
    source_clauses: Option<Vec<(Option<usize>, usize)>>,
    advertisement: Option<std::sync::Arc<OriginalPackageIndexAdvertisement>>,
}
impl Control {
    fn path_admitted(&self) -> bool {
        self.admission.lookup_closed || self.package_index.is_some()
    }
}

struct Walker<'a, 'v> {
    source: &'a str,
    analysis: Option<&'a AnalysisResult>,
    survey: Option<&'a OriginalPackageIndexSourceSurvey>,
    image: SourceImage,
    registry: FactView<'a>,
    context: &'a tcl_registry::model::ContextRegistry,
    config: LexerConfig,
    visit: &'v mut dyn FnMut(Reached<'_>),
    // Coverage is sticky and independent of continuation/guard conditions.
    complete: bool,
    syntax_only: bool,
}

impl Walker<'_, '_> {
    fn control(
        &self,
        segment: &tcl_source::segment::SegmentedCommand,
        original: &tcl_lexer::NativeScriptCommandWords,
    ) -> Option<Control> {
        let words = if let Some(survey) = self.survey {
            survey.words(segment)?
        } else {
            tcl_binding::registry_invocation::source_structure::source_registry_words(
                self.source,
                self.analysis?,
                segment,
            )?
        };
        let source_control = (!self.syntax_only)
            .then_some(self.survey)
            .flatten()
            .and_then(|survey| survey.control(original));
        let advertisement = self
            .survey
            .and_then(|survey| survey.advertisement(original))
            .map(std::sync::Arc::new);
        let closed = matches!(words.source(), OriginalRegistrySource::Selected)
            && words.operands_preserve_source_lookup();
        let (traits, chain, registration, stops, source_clauses, roles_complete) = words.with_source_schema(self.context, |schema| {
            let traits = schema.semantics.traits;
            let source_clauses = if self.survey.is_some() && traits.contains(Traits::HAS_BOOLEAN_COND)
                && schema.semantics.clause_grammar.is_some_and(|grammar| grammar.selection == tcl_registry::ClauseSelection::FirstMatch) {
                schema.clause_plan().filter(|plan| plan.defect.is_none()).and_then(|plan| {
                    plan.clauses.iter().map(|clause| {
                        if clause.falls_through_to.is_some() { return None; }
                        let bodies = clause.operands.iter().filter(|(_, slot)| slot.role == ArgRole::Body).map(|(argument, _)| *argument).collect::<Vec<_>>();
                        let expressions = clause.operands.iter().filter(|(_, slot)| slot.role == ArgRole::Expr).map(|(argument, _)| *argument).collect::<Vec<_>>();
                        let [body] = bodies.as_slice() else { return None; };
                        match expressions.as_slice() { [] if clause.is_default => Some((None,*body)), [expr] => Some((Some(*expr),*body)), _ => None }
                    }).collect::<Option<Vec<_>>>()
                })
            } else { None };
            let chain = if self.survey.is_some() { source_clauses.is_some() } else {
                traits.contains(Traits::HAS_BOOLEAN_COND)
                    && (schema.semantics.arg_role_resolver.is_some() || schema.semantics.arg_role_layout_resolver.is_some())
            };
            let roles_complete = schema.authored_source_argument_roles().1;
            let registration = schema.semantics.analyser_hook
                == Some(tcl_registry::hooks::AnalyserHookId::PackageIfneeded)
                && schema.words.arguments().exact_argv_len().is_some_and(|count|
                    count == schema.semantics.argument_offset.saturating_add(3))
                && words.origins().iter().skip(1).enumerate().all(|(argument, origin)| {
                    matches!(origin, tcl_binding::registry_invocation::InvocationWordOrigin::Written(written)
                        if *written == argument + 1)
                });
            let stops = if self.survey.is_some() {
                source_control.as_ref().is_some_and(|control| traits.contains(Traits::TERMINATES_BLOCK)
                    && matches!(control.completion(), tcl_registry::registry::InvocationCompletion::ReturnsResult(_) | tcl_registry::registry::InvocationCompletion::Terminates))
            } else { closed && traits.contains(Traits::TERMINATES_BLOCK)
                && self.registry.invocation_completion_route(
                    schema.canonical_command,
                    schema.words.arguments(),
                    Some(self.context.context().authoring_query()),
                ).is_some_and(|route| !route.normal_possible()) };
            (traits, chain, registration, stops, source_clauses, roles_complete)
        })?;
        Some(Control {
            words,
            traits,
            chain,
            registration,
            stops,
            admission: ControlAdmission {
                lookup_closed: closed,
                roles_complete,
            },
            original: original.clone(),
            package_index: source_control,
            source_clauses,
            advertisement,
        })
    }

    fn script(&mut self, region: Span, reached: &Conditions, depth: u32) -> Option<Conditions> {
        if super::MAX_GUARD_NESTING_DEPTH.exceeded(depth) {
            self.complete = false;
            return Some(reached.with(Condition::Undecidable));
        }
        let Some(text) = self.source.get(region.as_range()) else {
            self.complete = false;
            return Some(reached.with(Condition::Undecidable));
        };
        let original = OriginalScript {
            image: self.image.clone(),
            span: region,
        };
        let Ok(plan) =
            tcl_lexer::native_script_words_in(original.image.clone(), region, self.config)
        else {
            self.complete = false;
            return Some(reached.with(Condition::Undecidable));
        };
        if plan.fatal_tail.is_some() {
            self.complete = false;
            return Some(reached.with(Condition::Undecidable));
        }
        let segments = tcl_source::segment::segment_commands_with_offset_and_config(
            text,
            region.start(),
            self.config.at_depth(depth),
        );
        let commands = super::walk_command_words_with_config(text, self.config.at_depth(depth));
        self.record_script_coverage(&original, &plan, &commands);
        let mut reached = reached.clone();
        for words in &commands {
            let Some(native) = original.words(words, &plan) else {
                self.complete = false;
                reached = reached.with(Condition::Undecidable);
                continue;
            };
            let Some(head) = native.first() else {
                continue;
            };
            let Some(control) = segments
                .iter()
                .find(|segment| segment.span.start() == head.span().start())
                .and_then(|segment| {
                    let command = plan
                        .commands
                        .iter()
                        .find(|command| command.words == native)?;
                    self.control(segment, command)
                })
            else {
                self.complete = false;
                reached = reached.with(Condition::Undecidable);
                continue;
            };
            self.record_operand_execution_coverage(&native);
            let (bodies, bodies_complete) = self.bodies(&control.words);
            self.record_control_coverage(&control, bodies_complete);
            if control.registration {
                let conditions = if control.path_admitted() || control.advertisement.is_some() {
                    reached.clone()
                } else {
                    reached.with(Condition::Undecidable)
                };
                let conditions = control.advertisement.as_ref().map_or_else(
                    || conditions.clone(),
                    |receipt| conditions.with_advertisement(std::sync::Arc::clone(receipt)),
                );
                (self.visit)(Reached {
                    text,
                    words,
                    conditions,
                    original_words: Some(native),
                });
                continue;
            }
            if control.stops {
                return None;
            }
            if control.chain {
                match self.chain(&control, &reached, depth) {
                    AfterIf::Stops => return None,
                    AfterIf::Continues(after) => {
                        reached = after;
                        continue;
                    }
                    AfterIf::NotAChain => {}
                }
            }
            let might_stop = self.bodies_might_stop(&control, bodies, &reached, depth);
            if !control.path_admitted()
                || (control.traits.contains(Traits::CONTROL_FLOW) && might_stop)
            {
                reached = reached.with(Condition::Undecidable);
            }
        }
        Some(reached)
    }

    fn record_script_coverage(
        &mut self,
        original: &OriginalScript,
        plan: &tcl_lexer::NativeScriptWordsPlan,
        commands: &[Vec<Vec<tcl_lexer::Token>>],
    ) {
        // Coverage needs the whole original vector inventory, not merely a
        // successful join for the subset the compatibility walker reports.
        if commands.len() != plan.commands.len()
            || commands
                .iter()
                .zip(&plan.commands)
                .any(|(words, expected)| {
                    original.words(words, plan).as_deref() != Some(expected.words.as_slice())
                })
        {
            self.complete = false;
        }
    }

    fn record_operand_execution_coverage(&mut self, native: &[tcl_lexer::NativeWord]) {
        // The existing walker does not traverse operand substitutions. The
        // shared full-depth arena includes commands inside variable indexes.
        // Record omitted script/Expr/error phases BEFORE callbacks or stops.
        if native.iter().any(|word| {
            word.executable_parts().all_parts().any(|part| {
                matches!(
                    part.part,
                    tcl_lexer::ExecutablePart::Command { .. }
                        | tcl_lexer::ExecutablePart::Expression { .. }
                        | tcl_lexer::ExecutablePart::ParseError(_)
                )
            })
        }) {
            self.complete = false;
        }
    }

    fn record_control_coverage(&mut self, control: &Control, bodies_complete: bool) {
        if !control.path_admitted()
            || !bodies_complete
            || (self.survey.is_some() && !control.admission.roles_complete)
        {
            self.complete = false;
        }
        match control.words.roles() {
            Some(roles) => {
                for &(argument, role) in roles {
                    if role == ArgRole::Expr
                        && !matches!(self.guard(control, argument), Guard::Constant(_))
                    {
                        self.complete = false;
                    }
                }
            }
            None => self.complete = false,
        }
    }

    fn bodies_might_stop(
        &mut self,
        control: &Control,
        bodies: Vec<Span>,
        reached: &Conditions,
        depth: u32,
    ) -> bool {
        let mut might_stop = false;
        for body in bodies {
            let body_reached = reached.with(Condition::Undecidable);
            let after = self.walk_body(control, body, &body_reached, depth + 1);
            might_stop |= after.is_none()
                || (self.survey.is_some()
                    && after
                        .as_ref()
                        .is_some_and(|after| additional_unknown(after, &body_reached)));
        }
        might_stop
    }

    fn walk_body(
        &mut self,
        control: &Control,
        region: Span,
        reached: &Conditions,
        depth: u32,
    ) -> Option<Conditions> {
        if let Some(survey) = self.survey {
            let argument = control.words.roles().and_then(|roles| {
                roles.iter().find_map(|(argument, role)| {
                    (*role == ArgRole::Body && self.body(&control.words, *argument) == Some(region))
                        .then_some(*argument)
                })
            });
            let body =
                argument.and_then(|argument| survey.retained_body(&control.original, argument));
            let Some(body) = body else {
                // Source Body catalogue, not an entered script. It retains the
                // original parent graph and records uncertainty. Only unchanged
                // braced geometry can be visited here; no control/model grant.
                let source_literal = control
                    .words
                    .source_script_bodies(self.context)
                    .into_iter()
                    .chain(control.words.original_lambda_body_geometry(self.context))
                    .any(|body| {
                        body.matches_source(&self.image, self.config)
                            && body.content_span() == region
                    });
                self.complete = false;
                if !source_literal {
                    return Some(reached.with(Condition::Undecidable));
                }
                let previous = self.syntax_only;
                self.syntax_only = true;
                let after = self.script(region, reached, depth);
                self.syntax_only = previous;
                return after;
            };
            let child = body.survey();
            let Some(source) = child.source_image().try_text().ok() else {
                self.complete = false;
                return Some(reached.with(Condition::Undecidable));
            };
            let start = body.script().base();
            let Some(end) = u32::try_from(body.script().text.len())
                .ok()
                .and_then(|len| start.checked_add(len))
            else {
                self.complete = false;
                return Some(reached.with(Condition::Undecidable));
            };
            let mut walker = Walker {
                source,
                analysis: None,
                survey: Some(child),
                image: child.source_image().clone(),
                registry: self.registry,
                context: self.context,
                config: self.config,
                visit: self.visit,
                complete: true,
                syntax_only: self.syntax_only,
            };
            let after = walker.script(Span::new(start, end), reached, depth);
            self.complete &= walker.complete;
            after
        } else {
            self.script(region, reached, depth)
        }
    }

    fn body(&self, words: &OriginalRegistryWords, argument: usize) -> Option<Span> {
        let operand = words.operands().get(argument)?.as_ref()?;
        let word = operand.word()?;
        let content = word.content_span().ok()?;
        if self.survey.is_some() {
            return (word.image() == &self.image
                && word.config() == self.config
                && !word.group().expand
                && tcl_syntax::word_rules::original_static_word_unicode_value(word).is_some())
            .then_some(content);
        }
        (word.image() == &self.image
            && word.config() == self.config
            && operand.input()?.bytes() == self.source.get(content.as_range())?.as_bytes())
        .then_some(content)
    }

    fn bodies(&self, words: &OriginalRegistryWords) -> (Vec<Span>, bool) {
        let mut bodies = Vec::new();
        let Some(roles) = words.roles() else {
            return (bodies, false);
        };
        let mut complete = true;
        for &(argument, role) in roles {
            if role == ArgRole::Body {
                match self.body(words, argument) {
                    Some(body) => bodies.push(body),
                    None => complete = false,
                }
            } else if role == ArgRole::LambdaLiteral {
                if self.survey.is_some() {
                    match words.original_lambda_body_geometry(self.context) {
                        Some(body) if body.matches_source(&self.image, self.config) => {
                            bodies.push(body.content_span());
                        }
                        _ => complete = false,
                    }
                    continue;
                }
                let body = words
                    .operands()
                    .get(argument)
                    .and_then(Option::as_ref)
                    .and_then(|operand| operand.word())
                    .and_then(|word| {
                        (word.image() == &self.image && word.config() == self.config)
                            .then_some(word)
                    })
                    .and_then(tcl_binding::lambda_literal::split_original_lambda_literal)
                    .and_then(|elements| elements.braced_body());
                match body {
                    Some(body) => bodies.push(body),
                    None => complete = false,
                }
            }
        }
        (bodies, complete)
    }

    fn chain(&mut self, control: &Control, reached: &Conditions, depth: u32) -> AfterIf {
        let Some(roles) = control.words.roles() else {
            self.complete = false;
            return AfterIf::NotAChain;
        };
        let bodies: Vec<_> = if let Some(clauses) = &control.source_clauses {
            clauses.iter().map(|(_, body)| *body).collect()
        } else {
            roles
                .iter()
                .filter(|(_, role)| *role == ArgRole::Body)
                .map(|(argument, _)| *argument)
                .collect()
        };
        if bodies.is_empty() {
            self.complete = false;
            return AfterIf::NotAChain;
        }
        let body_count = bodies.len();
        let mut earlier_false = Conditions::default();
        let mut terminating = Vec::new();
        let mut definitely_stopped = 0usize;
        let mut has_else = false;
        let mut definitely_taken_terminates = false;
        let mut previous = None;
        let mut missing_body = false;
        for body in bodies {
            let expression = Self::branch_expression(control, roles, body, previous);
            previous = Some(body);
            let mut branch = earlier_false.clone();
            if let Some(expression) = expression {
                let guard = if control.path_admitted() {
                    self.guard(control, expression)
                } else {
                    Guard::Unknown
                };
                if matches!(guard, Guard::Unknown) {
                    self.complete = false;
                }
                if let Some(condition) = guard.condition(true) {
                    branch = branch.with(condition);
                }
                if let Some(condition) = guard.condition(false) {
                    earlier_false = earlier_false.with(condition);
                }
            } else {
                has_else = true;
                if !control.path_admitted() {
                    branch = branch.with(Condition::Undecidable);
                }
            }
            let mut branch_reached = reached.clone();
            for condition in &branch.0 {
                branch_reached = branch_reached.with(condition.clone());
            }
            let Some(region) = self.body(&control.words, body) else {
                self.complete = false;
                missing_body = true;
                // One missing branch must not suppress discoveries in known siblings.
                continue;
            };
            let after = self.walk_body(control, region, &branch_reached, depth + 1);
            if after.is_none() {
                definitely_stopped += 1;
                definitely_taken_terminates |= control.path_admitted() && branch.is_unconditional();
                terminating.push(match branch.0.as_slice() {
                    [only] => Some(only.clone()),
                    _ => None,
                });
            } else if self.survey.is_some()
                && !branch
                    .0
                    .iter()
                    .any(|condition| matches!(condition, Condition::Impossible))
                && after
                    .as_ref()
                    .is_some_and(|after| additional_unknown(after, &branch_reached))
            {
                terminating.push(Some(Condition::Undecidable));
            }
        }
        if missing_body {
            return AfterIf::Continues(reached.with(Condition::Undecidable));
        }
        if control.path_admitted()
            && (definitely_taken_terminates || (has_else && definitely_stopped == body_count))
        {
            return AfterIf::Stops;
        }
        AfterIf::Continues(match terminating.as_slice() {
            [] => reached.clone(),
            [Some(condition)] if control.path_admitted() => condition
                .negated()
                .map_or_else(|| reached.clone(), |condition| reached.with(condition)),
            _ => reached.with(Condition::Undecidable),
        })
    }

    fn branch_expression(
        control: &Control,
        roles: &[(usize, ArgRole)],
        body: usize,
        previous: Option<usize>,
    ) -> Option<usize> {
        if let Some(clauses) = &control.source_clauses {
            clauses
                .iter()
                .find(|(_, selected_body)| *selected_body == body)
                .and_then(|(expression, _)| *expression)
        } else {
            roles
                .iter()
                .filter(|(argument, role)| {
                    *role == ArgRole::Expr
                        && *argument < body
                        && previous.is_none_or(|previous| *argument > previous)
                })
                .map(|(argument, _)| *argument)
                .max()
        }
    }

    fn guard(&self, control: &Control, argument: usize) -> Guard {
        let words = &control.words;
        if let Some(survey) = self.survey.filter(|_| !self.syntax_only)
            && let Some(receipt) = survey.target_guard(&control.original, argument)
        {
            return Guard::SourceTarget(super::SourceTargetCondition {
                receipt: std::sync::Arc::new(receipt),
                expect: true,
            });
        }
        let Some(body) = self.body(words, argument) else {
            return Guard::Unknown;
        };
        let Some(text) = self.source.get(body.as_range()) else {
            return Guard::Unknown;
        };
        match super::constant_guard(text, self.config) {
            guard @ Guard::Constant(_) => guard,
            // Selected package-query syntax alone cannot establish that the
            // current Tcl package provision still equals the running release.
            Guard::SourceTarget(_) | Guard::Unknown => Guard::Unknown,
        }
    }
}

fn additional_unknown(after: &Conditions, before: &Conditions) -> bool {
    let count = |conditions: &Conditions| {
        conditions
            .0
            .iter()
            .filter(|condition| matches!(condition, Condition::Undecidable))
            .count()
    };
    count(after) > count(before)
}
