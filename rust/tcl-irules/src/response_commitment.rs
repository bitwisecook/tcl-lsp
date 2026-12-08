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

//! Path summaries for measured effects within one HTTP request.

use std::collections::BTreeMap;

use tcl_compiler::ir::{CommandTokens, IfClause, Script, Statement, WordExpr, WordPart};
use tcl_compiler::lowering::lower_to_ir_with_dialect;
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_lexer::{Span, TokenType};
use tcl_registry::irules_response::{RequestResponseEffect, request_response_effect};
use tcl_registry::side_effects::SideEffectTarget;
use tcl_registry::{CommandRegistry, Traits};
use tcl_syntax::expr::ast::{BinOp, ExprNode};

mod collection;

pub use collection::{CollectionConflict, find_collection_conflicts};

/// An HTTP request handler with a statically resolved effective priority.
#[derive(Debug)]
pub struct ResponseHandler {
    pub priority: u16,
    body: Vec<Step>,
}

/// Response-commitment evidence at an HTTP read that can fail after commitment.
#[derive(Debug, PartialEq, Eq)]
pub struct ResponseReadFinding {
    /// Attachment indices into the supplied rule list.
    pub consumer: usize,
    pub origin: usize,
    /// Command ranges relative to each original rule.
    pub read: Span,
    pub response: Span,
    /// All modelled paths reaching the read have a committed response.
    pub certain: bool,
}

#[derive(Debug)]
enum Step {
    Commit(Span),
    ReadRequest(Span),
    Collect(collection::Collect),
    Stop,
    Unknown,
    Choice(Vec<(Condition, Vec<Step>)>, Vec<Step>),
}

#[derive(Debug)]
enum Condition {
    Constant(bool),
    Responded(bool),
    PathEquals {
        path: String,
        read: Span,
        positive: bool,
    },
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Response {
    Clear,
    Committed { rule: usize, span: Span },
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    response: Response,
    collection: collection::Pending,
    known_path: Option<String>,
    excluded_paths: Vec<String>,
}

impl State {
    fn initial(response: Response) -> Self {
        Self {
            response,
            collection: if response == Response::Clear {
                collection::Pending::Clear
            } else {
                collection::Pending::Unknown
            },
            known_path: None,
            excluded_paths: Vec::new(),
        }
    }

    fn assume_path(mut self, path: &str, equals: bool) -> Option<Self> {
        if let Some(known) = &self.known_path {
            return ((known == path) == equals).then_some(self);
        }
        if self.excluded_paths.iter().any(|excluded| excluded == path) {
            return (!equals).then_some(self);
        }
        if equals {
            self.known_path = Some(path.to_owned());
            self.excluded_paths.clear();
        } else {
            self.excluded_paths.push(path.to_owned());
            self.excluded_paths.sort_unstable();
        }
        Some(self)
    }
}

#[derive(Default)]
struct ReadEvidence {
    origin: Option<(usize, Span)>,
    other_path: bool,
}

/// Extract request handlers with a known event, body and priority, preserving
/// source order. An unresolvable registration leaves the rule unknown.
#[must_use]
pub fn response_handlers(source: &str, registry: &CommandRegistry) -> Option<Vec<ResponseHandler>> {
    let configuration = crate::irules_lexer_config();
    let top = segment_commands_with_offset_and_config(source, 0, configuration);
    for cmd in top {
        if cmd.is_partial || literal_word(&cmd, 0) != Some(cmd.name()) {
            return None;
        }
        let spec = registry.get(cmd.name())?;
        if spec.event_handler_priority.is_some() {
            literal_word(&cmd, 1)?;
        } else if !spec.traits.contains(Traits::SETS_EVENT_PRIORITY) {
            return None;
        }
    }
    let priorities: Vec<_> = crate::extract_irules_event_handlers(source, registry)
        .into_iter()
        .filter(|handler| handler.event == "HTTP_REQUEST")
        .collect();
    let mut known_priorities = std::collections::HashSet::new();
    if priorities
        .iter()
        .any(|handler| !known_priorities.insert(handler.priority))
    {
        return None;
    }
    let dialect = tcl_registry::model::ingress::resolve_environment("f5-irules").analyser_profile();
    let module = lower_to_ir_with_dialect(source, registry, configuration, Some(dialect));
    let mut procedures: Vec<_> = module
        .procedures
        .values()
        .filter(|proc| proc.name == "HTTP_REQUEST" && proc.qualified_name.starts_with("::when::"))
        .collect();
    procedures.sort_unstable_by_key(|proc| proc.span.start());
    if procedures.len() != priorities.len() {
        return None;
    }
    let analysis = BodyAnalysis { source, registry };
    Some(
        procedures
            .into_iter()
            .zip(priorities)
            .map(|(proc, handler)| ResponseHandler {
                priority: handler.priority,
                body: analysis.script(&proc.body),
            })
            .collect(),
    )
}

/// Compose request handlers for one transaction. Each call begins with
/// a clear response flag. A terminating read stops that transaction's path.
#[must_use]
pub fn find_response_reads(attached: &[&[ResponseHandler]]) -> Vec<ResponseReadFinding> {
    let mut states = vec![State::initial(Response::Clear)];
    let mut findings = Vec::new();
    for (rule, handler) in ordered_handlers(attached) {
        let mut flow = HandlerFlow::default();
        let mut next = flow.run(&handler.body, states);
        for ((start, end), evidence) in flow.reads {
            if let Some((origin, response)) = evidence.origin
                && origin != LOCAL_RULE
            {
                findings.push(ResponseReadFinding {
                    consumer: rule,
                    origin,
                    read: Span::new(start, end),
                    response,
                    certain: !evidence.other_path,
                });
            }
        }
        next.append(&mut flow.returns);
        states = next
            .into_iter()
            .map(|mut state| {
                if let Response::Committed {
                    rule: LOCAL_RULE,
                    span,
                } = state.response
                {
                    state.response = Response::Committed { rule, span };
                }
                state
            })
            .collect();
    }
    findings
}

fn ordered_handlers<'a>(attached: &[&'a [ResponseHandler]]) -> Vec<(usize, &'a ResponseHandler)> {
    let mut order = Vec::new();
    for (rule, handlers) in attached.iter().enumerate() {
        order.extend(handlers.iter().map(|handler| (rule, handler)));
    }
    // This sort preserves the attachment order for equal priorities.
    order.sort_by_key(|(_, handler)| handler.priority);
    order
}

const LOCAL_RULE: usize = usize::MAX;

#[derive(Default)]
struct HandlerFlow {
    reads: BTreeMap<(u32, u32), ReadEvidence>,
    collector: Option<collection::Flow>,
    returns: Vec<State>,
}

fn push_state(states: &mut Vec<State>, state: State) {
    const MAX_STATES: usize = 64;
    if states.len() == MAX_STATES {
        states.push(State::initial(Response::Unknown));
    } else if states.len() < MAX_STATES && !states.contains(&state) {
        states.push(state);
    }
}

impl HandlerFlow {
    fn run(&mut self, body: &[Step], mut states: Vec<State>) -> Vec<State> {
        for step in body {
            let mut next = Vec::new();
            for state in states {
                for output in self.apply(step, state) {
                    push_state(&mut next, output);
                }
            }
            states = next;
        }
        states
    }

    fn apply(&mut self, step: &Step, mut state: State) -> Vec<State> {
        match step {
            Step::Commit(_) if self.collector.is_some() => {
                vec![State::initial(Response::Unknown)]
            }
            Step::Commit(span) => match state.response {
                Response::Clear => {
                    state.response = Response::Committed {
                        rule: LOCAL_RULE,
                        span: *span,
                    };
                    vec![state]
                }
                Response::Unknown => vec![state],
                // A second response is outside the measured command trace.
                Response::Committed { .. } => vec![State::initial(Response::Unknown)],
            },
            Step::ReadRequest(span) => {
                let evidence = self.reads.entry((span.start(), span.end())).or_default();
                if let Response::Committed { rule, span } = state.response {
                    // Retain cross-handler evidence when a local commit also
                    // reaches this site. The order of path visits is irrelevant.
                    if evidence
                        .origin
                        .is_none_or(|(origin, _)| origin == LOCAL_RULE)
                    {
                        evidence.origin = Some((rule, span));
                    }
                    Vec::new()
                } else {
                    evidence.other_path = true;
                    vec![state]
                }
            }
            Step::Collect(collect) => {
                if let Some(flow) = &mut self.collector {
                    flow.apply(*collect, state).into_iter().collect()
                } else {
                    vec![State::initial(Response::Unknown)]
                }
            }
            Step::Stop => {
                push_state(&mut self.returns, state);
                Vec::new()
            }
            Step::Unknown => vec![State::initial(Response::Unknown)],
            Step::Choice(clauses, otherwise) => self.choice(clauses, otherwise, state),
        }
    }

    fn choice(
        &mut self,
        clauses: &[(Condition, Vec<Step>)],
        otherwise: &[Step],
        state: State,
    ) -> Vec<State> {
        let mut outputs = Vec::new();
        let mut unmatched = Some(state);
        for (condition, body) in clauses {
            let Some(state) = unmatched else {
                return outputs;
            };
            let state = if let Condition::PathEquals { read, .. } = condition {
                let Some(state) = self.apply(&Step::ReadRequest(*read), state).pop() else {
                    return outputs;
                };
                state
            } else {
                state
            };
            let (yes, no) = condition.split(state);
            if let Some(yes) = yes {
                for output in self.run(body, vec![yes]) {
                    push_state(&mut outputs, output);
                }
            }
            unmatched = no;
        }
        if let Some(state) = unmatched {
            for output in self.run(otherwise, vec![state]) {
                push_state(&mut outputs, output);
            }
        }
        outputs
    }
}

impl Condition {
    fn split(&self, state: State) -> (Option<State>, Option<State>) {
        let decision = match (self, state.response) {
            (Self::Constant(value), _) => *value,
            (Self::Responded(positive), Response::Clear) => !positive,
            (Self::Responded(positive), Response::Committed { .. }) => *positive,
            (Self::PathEquals { path, positive, .. }, _) => {
                return (
                    state.clone().assume_path(path, *positive),
                    state.assume_path(path, !positive),
                );
            }
            _ => {
                let unknown = State::initial(Response::Unknown);
                return (Some(unknown.clone()), Some(unknown));
            }
        };
        if decision {
            (Some(state), None)
        } else {
            (None, Some(state))
        }
    }
}

struct BodyAnalysis<'a> {
    source: &'a str,
    registry: &'a CommandRegistry,
}

impl BodyAnalysis<'_> {
    fn script(&self, script: &Script) -> Vec<Step> {
        let mut steps = Vec::new();
        for statement in &script.statements {
            match statement {
                Statement::AssignConst { name, .. } if !name.contains([':', '(']) => {}
                Statement::AssignValue {
                    name,
                    tokens: Some(tokens),
                    ..
                } if !name.contains([':', '(']) => {
                    for word in tokens.words().iter().skip(1) {
                        self.substitutions(word, &mut steps);
                    }
                }
                Statement::Call {
                    tokens: Some(tokens),
                    ..
                }
                | Statement::Barrier {
                    tokens: Some(tokens),
                    ..
                }
                | Statement::AssignValue {
                    tokens: Some(tokens),
                    ..
                }
                | Statement::Catch {
                    tokens: Some(tokens),
                    ..
                } => {
                    self.command(tokens.words(), &mut steps);
                }
                Statement::Return {
                    value: None,
                    expr: None,
                    ..
                } => steps.push(Step::Stop),
                Statement::If {
                    clauses, else_body, ..
                } => steps.push(Step::Choice(
                    clauses
                        .iter()
                        .map(|clause| (self.condition(clause), self.script(&clause.body)))
                        .collect(),
                    else_body
                        .as_ref()
                        .map_or_else(Vec::new, |body| self.script(body)),
                )),
                _ => steps.push(Step::Unknown),
            }
        }
        steps
    }

    fn condition(&self, clause: &IfClause) -> Condition {
        let Some(base) = clause.condition_base else {
            return Condition::Unknown;
        };
        let mut condition = &clause.condition;
        let mut positive = true;
        while let ExprNode::Unary { op, operand, .. } = condition
            && op.yields_boolean()
        {
            condition = operand;
            positive = !positive;
        }
        match condition {
            ExprNode::Literal { text, .. } if matches!(text.as_str(), "0" | "false") => {
                Condition::Constant(!positive)
            }
            ExprNode::Literal { text, .. } if matches!(text.as_str(), "1" | "true") => {
                Condition::Constant(positive)
            }
            ExprNode::Command { text, .. }
                if self.no_argument_command(text).is_some_and(|spec| {
                    request_response_effect(spec, &[]) == Some(RequestResponseEffect::Observe)
                }) =>
            {
                Condition::Responded(positive)
            }
            ExprNode::Binary {
                op, left, right, ..
            } if matches!(op, BinOp::StrEq | BinOp::StrNe) => self
                .path_comparison(left, right, base)
                .or_else(|| self.path_comparison(right, left, base))
                .map_or(Condition::Unknown, |(path, read)| Condition::PathEquals {
                    path: path.to_owned(),
                    read,
                    positive: positive == (*op == BinOp::StrEq),
                }),
            _ => Condition::Unknown,
        }
    }

    fn path_comparison<'a>(
        &self,
        getter: &ExprNode,
        value: &'a ExprNode,
        base: u32,
    ) -> Option<(&'a str, Span)> {
        let ExprNode::Command { text, start, end } = getter else {
            return None;
        };
        if request_response_effect(self.no_argument_command(text)?, &[])
            != Some(RequestResponseEffect::ReadPath)
        {
            return None;
        }
        let mut steps = Vec::new();
        self.substitution(text, Span::new(base + start, base + end), &mut steps);
        let [Step::ReadRequest(read)] = steps.as_slice() else {
            return None;
        };
        let ExprNode::String { text, .. } = value else {
            return None;
        };
        let text = text.get(1..text.len().checked_sub(1)?)?;
        (text.starts_with('/')
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte)))
        .then_some((text, *read))
    }

    fn no_argument_command(&self, text: &str) -> Option<&tcl_registry::CommandSpec> {
        let (name, args) = tcl_compiler::value_shapes::parse_command_substitution_with_config(
            text,
            crate::irules_lexer_config(),
        )?;
        args.is_empty().then_some(())?;
        self.registry.get(&name)
    }

    fn command(&self, words: &[WordExpr], steps: &mut Vec<Step>) {
        let Some((head, args)) = words.split_first() else {
            steps.push(Step::Unknown);
            return;
        };
        let Some(spec) = fixed_word(head).and_then(|head| self.registry.get(head)) else {
            steps.push(Step::Unknown);
            return;
        };
        for word in args {
            self.substitutions(word, steps);
        }
        let values: Vec<_> = args.iter().map(fixed_word).collect();
        if args
            .iter()
            .any(|word| matches!(word, WordExpr::Expand { .. }))
        {
            steps.push(Step::Unknown);
            return;
        }
        if spec.data_collection == Some(tcl_registry::events::HTTP_COLLECT) {
            steps.push(
                collection::collect(&values, head.source().span)
                    .map_or(Step::Unknown, Step::Collect),
            );
            return;
        }
        if spec.analyser_hook == Some(tcl_registry::hooks::AnalyserHookId::Catch) {
            self.caught_command(args, steps);
            return;
        }
        let span = head.source().span;
        match request_response_effect(spec, &values) {
            Some(RequestResponseEffect::Commit) => steps.push(Step::Commit(span)),
            Some(RequestResponseEffect::ReadRequest | RequestResponseEffect::ReadPath) => {
                steps.push(Step::ReadRequest(span));
            }
            Some(RequestResponseEffect::Observe) => {}
            None if spec.traits.contains(Traits::PURE)
                && !spec.side_effects.iter().any(|effect| effect.writes)
                || spec
                    .side_effects
                    .iter()
                    .all(|effect| effect.target == SideEffectTarget::LogIo)
                    && !spec.side_effects.is_empty() => {}
            None => steps.push(Step::Unknown),
        }
    }

    fn caught_command(&self, args: &[WordExpr], steps: &mut Vec<Step>) {
        let Some(cmd) = single_caught_call(args) else {
            steps.push(Step::Unknown);
            return;
        };
        let Some(spec) = literal_word(&cmd, 0).and_then(|head| self.registry.get(head)) else {
            steps.push(Step::Unknown);
            return;
        };
        let values: Vec<_> = (1..cmd.argv.len())
            .map(|index| literal_word(&cmd, index))
            .collect();
        let span = cmd.argv[0].span;
        if spec.data_collection == Some(tcl_registry::events::HTTP_COLLECT) {
            steps.push(
                collection::collect(&values, span).map_or(Step::Unknown, |mut collect| {
                    collect.caught = true;
                    Step::Collect(collect)
                }),
            );
        } else {
            match request_response_effect(spec, &values) {
                Some(RequestResponseEffect::Commit) => steps.push(Step::Commit(span)),
                Some(_) => {}
                None => steps.push(Step::Unknown),
            }
        }
    }

    fn substitutions(&self, word: &WordExpr, steps: &mut Vec<Step>) {
        match word {
            WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. } => {}
            WordExpr::CommandSubstitution { spelling, source } => {
                self.substitution(spelling, source.span, steps);
            }
            WordExpr::Template {
                parts,
                rejected: None,
                ..
            } => {
                for part in parts {
                    match part {
                        WordPart::Text { .. } => {}
                        WordPart::CommandSubstitution { spelling, source } => {
                            self.substitution(spelling, source.span, steps);
                        }
                        _ => steps.push(Step::Unknown),
                    }
                }
            }
            _ => steps.push(Step::Unknown),
        }
    }

    fn substitution(&self, text: &str, span: Span, steps: &mut Vec<Step>) {
        let start = span.start() as usize;
        let Some(body) = self
            .source
            .get(start..start + text.len())
            .filter(|raw| *raw == text)
            .and_then(|raw| raw.strip_prefix('['))
            .and_then(|raw| raw.strip_suffix(']'))
        else {
            steps.push(Step::Unknown);
            return;
        };
        let configuration = crate::irules_lexer_config();
        let base = span.start() + 1;
        for cmd in segment_commands_with_offset_and_config(body, base, configuration) {
            if cmd.is_partial {
                steps.push(Step::Unknown);
                break;
            }
            let map = tcl_lexer::SourceMap::new(body).with_base(base, 0, 0);
            let tokens = CommandTokens::from_segmented(&map, configuration, &cmd);
            self.command(tokens.words(), steps);
        }
    }
}

fn single_caught_call(args: &[WordExpr]) -> Option<SegmentedCommand> {
    let [WordExpr::BracedLiteral { text, source }, variables @ ..] = args else {
        return None;
    };
    if variables.len() > 2
        || !variables.iter().all(|word| {
            fixed_word(word).is_some_and(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            })
        })
    {
        return None;
    }
    let base = source.span.start() + 1;
    let config = crate::irules_lexer_config();
    let [cmd]: [SegmentedCommand; 1] = segment_commands_with_offset_and_config(text, base, config)
        .try_into()
        .ok()?;
    (!cmd.is_partial).then_some(cmd)
}

fn fixed_word(word: &WordExpr) -> Option<&str> {
    let text = match word {
        WordExpr::Literal { text, .. } | WordExpr::BracedLiteral { text, .. } => text,
        WordExpr::Template {
            parts,
            rejected: None,
            ..
        } => {
            let [WordPart::Text { text, .. }] = parts.as_slice() else {
                return None;
            };
            text
        }
        _ => return None,
    };
    (!text.contains('\\')).then_some(text)
}

fn literal_word(cmd: &SegmentedCommand, index: usize) -> Option<&str> {
    let token = cmd.argv.get(index)?;
    (cmd.single_token_word.get(index) == Some(&true)
        && matches!(token.kind, TokenType::Esc | TokenType::Str)
        && cmd
            .expand_word
            .as_ref()
            .is_none_or(|flags| flags.get(index) == Some(&false)))
    .then_some(cmd.texts.get(index)?.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handlers(source: &str) -> Vec<ResponseHandler> {
        let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
        response_handlers(source, registry).expect("resolved handlers")
    }

    const COMMIT: &str = r#"when HTTP_REQUEST priority 100 {
    log local0. [list before [HTTP::has_responded]]
    HTTP::respond 200 content "lab probe"
    log local0. [list after [HTTP::has_responded]]
    return
}"#;
    const READ: &str = "when HTTP_REQUEST priority 900 { set value [HTTP::header X-Probe] }";

    #[test]
    fn return_exports_commitment_and_header_has_an_exact_range() {
        let a = handlers(COMMIT);
        let b = handlers(READ);
        let findings = find_response_reads(&[&b, &a]);
        let [finding] = findings.as_slice() else {
            panic!("expected one matching header read: {findings:?}");
        };
        assert!(finding.certain);
        assert_eq!((finding.origin, finding.consumer), (1, 0));
        assert_eq!(
            &READ[finding.read.start() as usize..finding.read.end() as usize],
            "HTTP::header"
        );
        assert_eq!(
            &COMMIT[finding.response.start() as usize..finding.response.end() as usize],
            "HTTP::respond"
        );
        assert!(
            find_response_reads(&[&b]).is_empty(),
            "next request starts clear"
        );
    }

    #[test]
    fn equal_priority_uses_attachment_order_and_unsafe_read_ends_the_path() {
        let a = handlers(&COMMIT.replace("priority 100", "priority 500"));
        let b = handlers(&READ.replace("priority 900", "priority 500"));
        let later = handlers(READ);
        let findings = find_response_reads(&[&a, &b, &later]);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].consumer, 1);
        assert!(find_response_reads(&[&b, &a]).is_empty());
    }

    #[test]
    fn path_comparison_checks_the_read_before_branching() {
        let a = handlers(
            r#"when HTTP_REQUEST priority 100 {
    if {[HTTP::path] ne "/marked"} { return }
    HTTP::respond 200 content ok
}"#,
        );
        let read = handlers(READ);
        let conditional = find_response_reads(&[&a, &read]);
        assert_eq!(conditional.len(), 1);
        assert!(!conditional[0].certain);
        let unrelated = handlers(
            r#"when HTTP_REQUEST priority 900 {
    if {[HTTP::path] eq "/ordinary"} { HTTP::header X-Probe }
}"#,
        );
        let findings = find_response_reads(&[&a, &unrelated]);
        assert_eq!(findings.len(), 1);
        assert!(!findings[0].certain);
        let guard = handlers(
            r"when HTTP_REQUEST priority 900 {
    if {[HTTP::has_responded]} { return }
    HTTP::header X-Probe
}",
        );
        assert!(find_response_reads(&[&a, &guard]).is_empty());
        let marked_source = r#"when HTTP_REQUEST priority 900 {
    if {[HTTP::path] eq "/marked"} { HTTP::header X-Probe }
}"#;
        let marked = handlers(marked_source);
        let [finding] = find_response_reads(&[&a, &marked])
            .try_into()
            .expect("the path getter fails before reaching the header");
        assert!(!finding.certain);
        assert_eq!(
            &marked_source[finding.read.start() as usize..finding.read.end() as usize],
            "HTTP::path"
        );
    }

    #[test]
    fn caught_redirect_commits_and_caught_getters_preserve_that_state() {
        let redirect = handlers(
            "when HTTP_REQUEST priority 100 { set rc [catch {HTTP::redirect http://lab.example.test/redir} r]; return }",
        );
        let prefix = "when HTTP_REQUEST priority 900 { catch {HTTP::header value X-Probe} value;";
        for (call, name) in [
            ("HTTP::header value X-Probe", "HTTP::header"),
            ("HTTP::path", "HTTP::path"),
            ("HTTP::uri", "HTTP::uri"),
        ] {
            let source = format!("{prefix} set value [{call}] }}");
            let reader = handlers(&source);
            let [finding] = find_response_reads(&[&redirect, &reader])
                .try_into()
                .unwrap_or_else(|items| panic!("{call}: {items:?}"));
            assert!(finding.certain);
            assert_eq!(
                &source[finding.read.start() as usize..finding.read.end() as usize],
                name
            );
        }
    }

    #[test]
    fn opaque_lifetimes_wrong_argument_order_and_other_events_do_not_spill() {
        let b = handlers(READ);
        for source in [
            "when HTTP_REQUEST priority 100 { HTTP::respond -version 1.1 200 content body }",
            "when HTTP_REQUEST priority 100 { HTTP::respond 200 content body; HTTP::retry }",
            "when HTTP_REQUEST priority 100 { HTTP::respond 200 content body; event disable all }",
            "when HTTP_RESPONSE priority 100 { HTTP::respond 200 content body }",
        ] {
            assert!(
                find_response_reads(&[&handlers(source), &b]).is_empty(),
                "{source}"
            );
        }
    }
}
